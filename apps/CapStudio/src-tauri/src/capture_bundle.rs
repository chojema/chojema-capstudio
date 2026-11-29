use crate::{error, inspect_media, recording, render};
use capstudio_core::manifest::{FORMAT_VERSION, MANIFEST_FILE, Manifest, Media as Format, Track};
use serde::Deserialize;
use std::{
    fs,
    io::{BufWriter, Write},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
    time::Duration,
};
use tauri::AppHandle;

const SYSTEM: &str = "system-audio.wav";
const MIC: &str = "microphone.wav";
const CURSOR: &str = "cursor.jsonl";
const IMAGES: &str = "cursor-images";
const SCREEN: &str = "screen.mp4";
const CURSOR_HEADER: &str = r#"{"version":1,"units":"normalized","image":"arrow.png","hotspot":[2,1],"buttonBits":["left","right","middle"]}"#;
pub const MAX_SEGMENTS: usize = 64;

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Options {
    pub system_audio: bool,
    pub microphone: bool,
    pub cursor: bool,
}

#[derive(Clone, Copy, Default)]
#[repr(C)]
pub struct Bounds {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Clone)]
pub enum Area {
    Rectangle(Bounds),
    Window(u64),
}

#[repr(C)]
#[derive(Default)]
struct Sample {
    x: f64,
    y: f64,
    buttons: u32,
    visible: bool,
}

use crate::render::CursorEvent;

struct CursorRecording {
    stop: Arc<AtomicBool>,
    task: Option<JoinHandle<Result<u64, String>>>,
}

impl CursorRecording {
    fn start(folder: &Path, target: Area) -> Result<Self, String> {
        let images = folder.join(IMAGES);
        fs::create_dir(&images).map_err(error)?;
        // shortcut: normalizes the pointer graphic to an arrow; add OS cursor-image
        // capture when the editor supports switching cursor shapes during playback.
        fs::write(images.join("arrow.png"), include_bytes!("cursor-arrow.png")).map_err(error)?;
        let mut output = BufWriter::new(fs::File::create(folder.join(CURSOR)).map_err(error)?);
        writeln!(output, "{CURSOR_HEADER}").map_err(error)?;
        let stop = Arc::new(AtomicBool::new(false));
        let signal = stop.clone();
        let task = thread::Builder::new()
            .name("capstudio-cursor".into())
            .spawn(move || {
                let start = clock_ns();
                let mut last = None;
                while !signal.load(Ordering::Acquire) {
                    let sample = platform::cursor();
                    let bounds = match target {
                        Area::Rectangle(rect) => Some(rect),
                        Area::Window(id) => platform::window_bounds(id),
                    };
                    if let (Some(pointer), Some(rect)) = (sample, bounds) {
                        let x = (pointer.x - rect.x) / rect.width;
                        let y = (pointer.y - rect.y) / rect.height;
                        let visible =
                            pointer.visible && (0.0..1.0).contains(&x) && (0.0..1.0).contains(&y);
                        let x = (x.clamp(0.0, 1.0) * 32768.0).round() / 32768.0;
                        let y = (y.clamp(0.0, 1.0) * 32768.0).round() / 32768.0;
                        let state = (x, y, visible, pointer.buttons);
                        if last != Some(state) {
                            let event = CursorEvent {
                                ns: clock_ns().saturating_sub(start),
                                x,
                                y,
                                visible,
                                buttons: pointer.buttons,
                            };
                            serde_json::to_writer(&mut output, &event).map_err(error)?;
                            output.write_all(b"\n").map_err(error)?;
                            last = Some(state);
                        }
                    } else if last.is_some_and(|(_, _, visible, _)| visible) {
                        let event = CursorEvent {
                            ns: clock_ns().saturating_sub(start),
                            x: 0.0,
                            y: 0.0,
                            visible: false,
                            buttons: 0,
                        };
                        serde_json::to_writer(&mut output, &event).map_err(error)?;
                        output.write_all(b"\n").map_err(error)?;
                        last = Some((0.0, 0.0, false, 0));
                    }
                    thread::sleep(Duration::from_millis(12));
                }
                output.flush().map_err(error)?;
                output.get_ref().sync_all().map_err(error)?;
                Ok(start)
            })
            .map_err(error)?;
        Ok(Self {
            stop,
            task: Some(task),
        })
    }

    fn finish(&mut self) -> Result<u64, String> {
        self.stop.store(true, Ordering::Release);
        self.task
            .take()
            .ok_or("Cursor capture has stopped.")?
            .join()
            .map_err(|_| "Cursor recording worker stopped unexpectedly.")?
    }
}

impl Drop for CursorRecording {
    fn drop(&mut self) {
        if self.task.is_some() {
            let _ = self.finish();
        }
    }
}

pub fn clock_ns() -> u64 {
    platform::clock_ns()
}

pub struct Bundle {
    folder: PathBuf,
    video: Option<recording::Recording>,
    audio: Option<platform::Audio>,
    cursor: Option<CursorRecording>,
    binary: PathBuf,
    probe: PathBuf,
    options: Options,
    origin: u64,
}

pub struct Completed {
    pub folder: PathBuf,
    /// Manifest and track files, relative to `folder`.
    pub files: Vec<String>,
    pub warnings: Vec<String>,
}

fn offset(time: u64, origin: u64) -> i64 {
    time.saturating_sub(origin).min(i64::MAX as u64) as i64
}

fn save_manifest(folder: &Path, tracks: Vec<Track>) -> Result<Manifest, String> {
    let manifest = Manifest {
        format_version: FORMAT_VERSION,
        app_version: env!("CARGO_PKG_VERSION").into(),
        tracks,
    };
    manifest.validate().map_err(error)?;
    let mut output = tempfile::NamedTempFile::new_in(folder).map_err(error)?;
    output
        .write_all(manifest.to_json().as_bytes())
        .map_err(error)?;
    output.as_file().sync_all().map_err(error)?;
    output.persist(folder.join(MANIFEST_FILE)).map_err(error)?;
    Ok(manifest)
}

impl Bundle {
    pub fn start(
        app: &AppHandle,
        binary: &Path,
        probe: &Path,
        parent: &Path,
        target: recording::Target,
        options: Options,
    ) -> Result<Self, String> {
        recording::check_permission()?;
        let area = options
            .cursor
            .then(|| recording::cursor_area(app, &target))
            .transpose()?;
        let temporary = tempfile::Builder::new()
            .prefix("Recording-")
            .suffix(".capstudio")
            .tempdir_in(parent)
            .map_err(error)?;
        let origin = clock_ns();
        let audio = if options.system_audio || options.microphone {
            Some(platform::Audio::start(temporary.path(), options)?)
        } else {
            None
        };
        let cursor = area
            .map(|area| CursorRecording::start(temporary.path(), area))
            .transpose()?;
        let video = recording::Recording::start(app, binary, temporary.path(), target)?;
        Ok(Self {
            folder: temporary.keep(),
            video: Some(video),
            audio,
            cursor,
            binary: binary.to_path_buf(),
            probe: probe.to_path_buf(),
            options,
            origin,
        })
    }

    fn finalize(&mut self) -> Result<(Manifest, Vec<String>), String> {
        let mut warnings = Vec::new();
        let video = self.video.take().ok_or("Screen recording has stopped.")?;
        let start = video.started_ns();
        let mut audio = self.audio.take();
        let mut cursor = self.cursor.take();
        let (video, times, audio_report, cursor) = thread::scope(|scope| {
            let audio_completion = scope.spawn(move || {
                let mut times = [0; 2];
                let report = audio.as_mut().and_then(|audio| audio.finish(&mut times));
                (times, report)
            });
            let cursor_completion =
                scope.spawn(move || cursor.as_mut().map(CursorRecording::finish));
            let video = video.finish();
            let (times, report) = audio_completion
                .join()
                .unwrap_or(([0; 2], Some("Audio finalization failed.".into())));
            let cursor = cursor_completion
                .join()
                .unwrap_or(Some(Err("Cursor finalization failed.".into())));
            (video, times, report, cursor)
        });
        let mut times = times;
        if let Some(warning) = audio_report {
            warnings.push(warning);
        }
        let video = video?;
        let destination = self.folder.join(SCREEN);
        fs::rename(&video, &destination).map_err(error)?;
        let info = render::probe(&self.probe, &destination, "screen".into())?;
        let mut tracks = vec![Track {
            file: SCREEN.into(),
            start_offset_ns: offset(start, self.origin),
            media: Format::Screen {
                width: info.width,
                height: info.height,
                fps: render::FPS,
            },
        }];
        for (index, (enabled, name)) in [
            (self.options.system_audio, SYSTEM),
            (self.options.microphone, MIC),
        ]
        .into_iter()
        .enumerate()
        {
            if !enabled {
                continue;
            }
            let path = self.folder.join(name);
            // The audio API may deliver no packets during a completely silent session.
            if times[index] == 0 && !path.exists() && warnings.is_empty() {
                let seconds = format!("{:.6}", f64::from(info.frames) / f64::from(render::FPS));
                let result = render::checked(
                    render::command(&self.binary)
                        .args([
                            "-v",
                            "error",
                            "-nostdin",
                            "-f",
                            "lavfi",
                            "-i",
                            "anullsrc=r=48000:cl=stereo",
                            "-t",
                            &seconds,
                            "-c:a",
                            "pcm_s16le",
                        ])
                        .arg(&path)
                        .output(),
                );
                match result {
                    Ok(_) => {
                        times[index] = start;
                    }
                    Err(reason) => {
                        warnings.push(format!("{name}: {reason}"));
                    }
                }
            }
            match audio_format(&self.probe, &path) {
                Ok((sample_rate, channels)) => {
                    let media = if index == 0 {
                        Format::SystemAudio {
                            sample_rate,
                            channels,
                        }
                    } else {
                        Format::Microphone {
                            sample_rate,
                            channels,
                        }
                    };
                    tracks.push(Track {
                        file: name.into(),
                        start_offset_ns: offset(times[index], self.origin),
                        media,
                    });
                }
                Err(reason) => warnings.push(format!("{name}: {reason}")),
            }
        }
        match cursor {
            Some(Ok(start)) => tracks.push(Track {
                file: CURSOR.into(),
                start_offset_ns: offset(start, self.origin),
                media: Format::Cursor {
                    images_dir: IMAGES.into(),
                },
            }),
            Some(Err(reason)) => warnings.push(reason),
            None => {}
        }
        Ok((save_manifest(&self.folder, tracks)?, warnings))
    }

    pub fn finish(mut self) -> Result<Completed, String> {
        let (manifest, warnings) = self.finalize().map_err(|reason| {
            format!(
                "Recording could not be finalized: {reason}\n{}",
                self.folder.display()
            )
        })?;
        let mut files = vec![MANIFEST_FILE.to_string()];
        for track in manifest.tracks {
            if let Format::Cursor { images_dir } = &track.media
                && self.folder.join(images_dir).is_dir()
            {
                files.push(images_dir.clone());
            }
            files.push(track.file);
        }
        Ok(Completed {
            folder: self.folder.clone(),
            files,
            warnings,
        })
    }
}

impl Drop for Bundle {
    fn drop(&mut self) {
        if self.video.is_some() {
            let _ = self.finalize();
        }
    }
}

fn audio_format(probe: &Path, path: &Path) -> Result<(u32, u16), String> {
    let output = render::checked(
        render::command(probe)
            .args([
                "-v",
                "error",
                "-select_streams",
                "a:0",
                "-show_entries",
                "stream=sample_rate,channels",
                "-of",
                "json",
            ])
            .arg(path)
            .output(),
    )?;
    let data: serde_json::Value = serde_json::from_slice(&output.stdout).map_err(error)?;
    let stream = &data["streams"][0];
    let rate = stream["sample_rate"]
        .as_str()
        .and_then(|n| n.parse().ok())
        .filter(|n| *n > 0)
        .ok_or("Audio sample rate unavailable.")?;
    let channels = stream["channels"]
        .as_u64()
        .and_then(|n| u16::try_from(n).ok())
        .filter(|n| *n > 0)
        .ok_or("Audio channel count unavailable.")?;
    Ok((rate, channels))
}

fn read_manifest(folder: &Path) -> Result<(PathBuf, Manifest), String> {
    let root = crate::local_path(folder)?;
    let manifest = root.join(MANIFEST_FILE);
    if fs::metadata(&manifest).map_err(error)?.len() > 65_536 {
        return Err("Recording manifest is too large.".into());
    }
    let manifest =
        Manifest::from_json(&fs::read_to_string(manifest).map_err(error)?).map_err(error)?;
    Ok((root, manifest))
}

struct Segment {
    folder: PathBuf,
    manifest: Manifest,
    start: u64,
    frames: u32,
    screen_ns: i64,
    size: (u32, u32),
}

impl Segment {
    fn track(&self, name: &str) -> Option<&Track> {
        self.manifest.tracks.iter().find(|track| track.file == name)
    }

    fn input(&self, name: &str) -> PathBuf {
        Path::new(self.folder.file_name().expect("recording segment folder")).join(name)
    }
}

fn frame_ns(frames: u64) -> u64 {
    frames * 1_000_000_000 / u64::from(render::FPS)
}

pub fn stitch(binary: &Path, probe: &Path, recordings: &[Completed]) -> Result<Completed, String> {
    let parent = recordings.first().and_then(|recording| recording.folder.parent()).ok_or("Invalid recording folder.")?;
    let temporary = tempfile::Builder::new().prefix("Joined-").suffix(".capstudio").tempdir_in(parent).map_err(error)?;
    let folder = temporary.path();
    let mut segments = Vec::new();
    let mut frames = 0;
    let mut size = None;
    for recording in recordings {
        let (_, manifest) = read_manifest(&recording.folder)?;
        let screen = manifest.tracks.iter().find(|track| track.file == SCREEN).ok_or("Recording has no screen track.")?;
        let info = render::probe(probe, &recording.folder.join(SCREEN), "screen".into())?;
        size.get_or_insert((info.width, info.height));
        let screen_ns = screen.start_offset_ns;
        segments.push(Segment { folder: recording.folder.clone(), manifest, start: frames, frames: info.frames,
            screen_ns, size: (info.width, info.height) });
        frames += u64::from(info.frames);
    }
    let (width, height) = size.ok_or("There are no recording segments.")?;
    if frames > u64::from(render::MAX_FRAMES) {
        return Err("The joined recording exceeds the timeline limit.".into());
    }
    let mut process = render::command(binary);
    process.current_dir(parent).args(["-v", "error", "-nostdin", "-y", "-filter_complex_threads", "2"]);
    let mut inputs = 0;
    let mut filters = Vec::new();
    let mut add_input = |path: PathBuf| {
        process.args(["-protocol_whitelist", "file,pipe", "-i"]).arg(path);
        inputs += 1;
        inputs - 1
    };
    let mut video = String::new();
    for (index, segment) in segments.iter().enumerate() {
        let input = add_input(segment.input(SCREEN));
        let output = format!("[video{index}]");
        filters.push(format!(
            "[{input}:v]scale={width}:{height}:force_original_aspect_ratio=decrease,pad={width}:{height}:(ow-iw)/2:(oh-ih)/2,setsar=1,fps={},trim=end_frame={},setpts=PTS-STARTPTS{output}",
            render::FPS, segment.frames
        ));
        video.push_str(&output);
    }
    filters.push(format!("{video}concat=n={}:v=1:a=0[screen]", segments.len()));
    let mut tracks = vec![Track { file: SCREEN.into(), start_offset_ns: 0,
        media: Format::Screen { width, height, fps: render::FPS } }];
    let mut warnings: Vec<_> = recordings.iter().flat_map(|recording| recording.warnings.iter().cloned()).collect();
    let mut audio_outputs = Vec::new();
    for (name, format, label) in [
        (SYSTEM, Format::SystemAudio { sample_rate: 48_000, channels: 2 }, "system"),
        (MIC, Format::Microphone { sample_rate: 48_000, channels: 2 }, "microphone"),
    ] {
        if segments.iter().all(|segment| segment.track(name).is_none()) { continue; }
        let mut parts = String::new();
        for (index, segment) in segments.iter().enumerate() {
            let samples = u64::from(segment.frames) * 48_000 / u64::from(render::FPS);
            let output = format!("[{label}{index}]");
            let source = if let Some(track) = segment.track(name) {
                let input = add_input(segment.input(name));
                let delta = track.start_offset_ns - segment.screen_ns;
                let trim = delta.saturating_neg().max(0) as f64 / 1e9;
                let delay = (delta.max(0) as f64 * 48_000.0 / 1e9).round() as u64;
                format!("[{input}:a]aformat=sample_rates=48000:channel_layouts=stereo,atrim=start={trim:.9},asetpts=PTS-STARTPTS,adelay={delay}S:all=1,apad")
            } else {
                warnings.push(format!("{name}: recording segment {} has no audio; silence was inserted.", index + 1));
                "anullsrc=r=48000:cl=stereo".into()
            };
            filters.push(format!("{source},atrim=end_sample={samples},asetpts=N/SR/TB{output}"));
            parts.push_str(&output);
        }
        filters.push(format!("{parts}concat=n={}:v=0:a=1[{label}]", segments.len()));
        tracks.push(Track { file: name.into(), start_offset_ns: 0, media: format });
        audio_outputs.push((name, format!("[{label}]")));
    }
    let mut script = tempfile::NamedTempFile::new_in(folder).map_err(error)?;
    script.write_all(filters.join(";\n").as_bytes()).map_err(error)?;
    script.flush().map_err(error)?;
    process.arg(render::filter_script_option(binary)).arg(script.path())
        .args(["-map", "[screen]", "-c:v", "libx264", "-preset", "ultrafast", "-crf", "20",
            "-pix_fmt", "yuv420p", "-movflags", "+faststart"]).arg(folder.join(SCREEN));
    for (name, output) in audio_outputs {
        process.args(["-map", &output, "-c:a", "pcm_s16le"]).arg(folder.join(name));
    }
    render::checked(process.output())?;

    if segments.iter().any(|segment| segment.track(CURSOR).is_some()) {
        fs::create_dir(folder.join(IMAGES)).map_err(error)?;
        fs::write(folder.join(IMAGES).join("arrow.png"), include_bytes!("cursor-arrow.png")).map_err(error)?;
        let mut output = BufWriter::new(fs::File::create(folder.join(CURSOR)).map_err(error)?);
        writeln!(output, "{CURSOR_HEADER}").map_err(error)?;
        for segment in &segments {
            let start = frame_ns(segment.start);
            let end = frame_ns(segment.start + u64::from(segment.frames)) - start;
            let mut initial = CursorEvent { ns: start, x: 0.0, y: 0.0, visible: false, buttons: 0 };
            let mut cursor = Vec::new();
            if let Some(track) = segment.track(CURSOR) {
                let delta = track.start_offset_ns - segment.screen_ns;
                for mut event in render::read_cursor(&segment.folder.join(CURSOR))? {
                    let ns = (event.ns.min(i64::MAX as u64) as i64).saturating_add(delta);
                    if segment.size != (width, height) {
                        let (w, h) = (f64::from(segment.size.0), f64::from(segment.size.1));
                        let fit = (f64::from(width) / w).min(f64::from(height) / h);
                        event.x = 0.5 + (event.x - 0.5) * w * fit / f64::from(width);
                        event.y = 0.5 + (event.y - 0.5) * h * fit / f64::from(height);
                    }
                    if ns < 0 {
                        initial = CursorEvent { ns: start, buttons: 0, ..event };
                    } else if (ns as u64) < end {
                        event.ns = start + ns as u64;
                        cursor.push(event);
                    }
                }
            }
            for event in std::iter::once(initial).chain(cursor) {
                serde_json::to_writer(&mut output, &event).map_err(error)?;
                output.write_all(b"\n").map_err(error)?;
            }
        }
        output.flush().map_err(error)?;
        tracks.push(Track { file: CURSOR.into(), start_offset_ns: 0, media: Format::Cursor { images_dir: IMAGES.into() } });
    }
    save_manifest(folder, tracks.clone())?;
    let mut files = vec![MANIFEST_FILE.into()];
    for track in tracks {
        if let Format::Cursor { images_dir } = track.media { files.push(images_dir); }
        files.push(track.file);
    }
    Ok(Completed { folder: temporary.keep(), files, warnings })
}

pub fn open(app: &AppHandle, folder: &Path) -> Result<render::Project, String> {
    let (root, manifest) = read_manifest(folder)?;
    let video = manifest
        .tracks
        .iter()
        .find(|track| matches!(track.media, Format::Screen { .. }))
        .ok_or("Recording has no screen track.")?;
    let Format::Screen { width, height, .. } = video.media else {
        unreachable!()
    };
    let mut project = render::Project {
        version: 1,
        title: folder
            .file_stem()
            .and_then(|n| n.to_str())
            .unwrap_or("Recording")
            .into(),
        size: "1080".into(),
        canvas: Some([width & !1, height & !1]),
        muted: Vec::new(),
        track_modes: Vec::new(),
        track_names: Vec::new(),
        media: Vec::new(),
        clips: Vec::new(),
    };
    let screen_path = crate::local_path(&folder.join(&video.file))?;
    if !screen_path.starts_with(&root) {
        return Err("Screen track points outside the recording folder.".into());
    }
    let screen = render::probe(&crate::tool(app, "ffprobe"), &screen_path, "screen".into())?;
    let video_duration = u64::from(screen.frames) * 1_000_000_000 / u64::from(render::FPS);
    let end = video.start_offset_ns.max(0) as u64 + video_duration;
    let mut tracks = manifest.tracks;
    // Overlay the independently recorded cursor on the underlying screen track.
    tracks.sort_by_key(|track| !matches!(track.media, Format::Cursor { .. }));
    for track in tracks {
        let path = crate::local_path(&folder.join(&track.file))?;
        if !path.starts_with(&root) {
            return Err("A recording track points outside its folder.".into());
        }
        let media = if matches!(track.media, Format::Cursor { .. }) {
            if render::kind(&path) != Some(render::Kind::Cursor) {
                return Err("Invalid cursor track path.".into());
            }
            crate::asset(app, &path)?;
            let length = (end.saturating_sub(track.start_offset_ns.max(0) as u64)
                * u64::from(render::FPS)
                / 1_000_000_000)
                .clamp(1, u64::from(render::MAX_FRAMES)) as u32;
            let mut hasher = std::collections::hash_map::DefaultHasher::new();
            std::hash::Hash::hash(&path, &mut hasher);
            let mut media = render::Media {
                id: format!("cursor-{:016x}", std::hash::Hasher::finish(&hasher)),
                name: "Cursor".into(),
                path,
                kind: render::Kind::Cursor,
                frames: length,
                width: 32,
                height: 32,
                audio: false,
                missing: false,
                camtasia_stream: None,
                thumbnail: None,
                alpha: false,
                waveform: None,
                object_png: None,
                graphic: None,
                cursor_events: None,
                group: None,
            };
            render::load_cursor(&mut media)?;
            media
        } else {
            inspect_media(app, &path)?
        };
        let start =
            ((track.start_offset_ns.max(0) as f64) * f64::from(render::FPS) / 1e9).round() as u32;
        let length = media.frames.min(render::MAX_FRAMES.saturating_sub(start));
        project.clips.push(render::Clip {
            id: format!("recording-{}", project.clips.len()),
            media_id: media.id.clone(),
            track: project.muted.len() as u32,
            start,
            source_in: 0,
            length,
            volume: if media.audio { 50 } else { 100 },
            transform: None,
            transform_offset: 0.0,
            fade_in: 0,
            fade_out: 0,
            crop: None,
            rotation: 0.0,
            audio_effects: None,
            transition: None,
            transition_out: None,
            morph: None,
            stream: None,
            speed: None,
            cursor_fx: None,
            mask: None,
        });
        project.muted.push(false);
        project.media.push(media);
    }
    project.validate()?;
    Ok(project)
}

/// Opens an extracted recording archive as one group: every track keeps its sync offset and order.
pub fn open_group(app: &AppHandle, folder: &Path, archive: &Path) -> Result<Vec<render::Media>, String> {
    let project = open(app, folder)?;
    let id = folder.file_name().and_then(|n| n.to_str()).unwrap_or("recording").to_string();
    let name = archive.file_stem().and_then(|n| n.to_str()).unwrap_or("Recording").to_string();
    let mut media = project.media;
    for clip in &project.clips {
        if let Some(item) = media.iter_mut().find(|item| item.id == clip.media_id) {
            item.group = Some(render::MediaGroup {
                id: id.clone(),
                name: name.clone(),
                archive: archive.to_path_buf(),
                offset: clip.start,
                order: clip.track,
            });
        }
    }
    Ok(media)
}

#[cfg(target_os = "macos")]
mod platform {
    use super::*;
    use std::{
        ffi::{CStr, CString, c_char, c_void},
        os::unix::ffi::OsStrExt,
        ptr::{self, NonNull},
    };

    unsafe extern "C" {
        fn capstudio_clock_ns() -> u64;
        fn capstudio_window_bounds(id: u32, bounds: *mut Bounds) -> bool;
        fn capstudio_cursor_sample(sample: *mut Sample) -> bool;
        fn capstudio_start_audio(
            system_path: *const c_char,
            mic_path: *const c_char,
            system: bool,
            mic: bool,
            message: *mut *mut c_char,
        ) -> *mut c_void;
        fn capstudio_stop_audio(handle: *mut c_void, times: *mut u64) -> *mut c_char;
        fn free(ptr: *mut c_void);
    }

    pub(super) fn clock_ns() -> u64 {
        unsafe { capstudio_clock_ns() }
    }

    pub(super) fn window_bounds(id: u64) -> Option<Bounds> {
        let mut bounds = Bounds::default();
        unsafe { capstudio_window_bounds(u32::try_from(id).ok()?, &mut bounds) }.then_some(bounds)
    }

    pub(super) fn cursor() -> Option<Sample> {
        let mut sample = Sample::default();
        unsafe { capstudio_cursor_sample(&mut sample) }.then_some(sample)
    }

    fn owned_string(ptr: *mut c_char) -> Option<String> {
        let ptr = NonNull::new(ptr)?;
        unsafe {
            let text = CStr::from_ptr(ptr.as_ptr()).to_string_lossy().into_owned();
            free(ptr.as_ptr().cast());
            Some(text)
        }
    }

    pub(super) struct Audio(Option<NonNull<c_void>>);
    // The retained native session is stopped exactly once, after its serial audio queue drains.
    unsafe impl Send for Audio {}

    impl Audio {
        pub(super) fn start(folder: &Path, options: Options) -> Result<Self, String> {
            let system = CString::new(folder.join(SYSTEM).as_os_str().as_bytes()).map_err(error)?;
            let mic = CString::new(folder.join(MIC).as_os_str().as_bytes()).map_err(error)?;
            let mut message = ptr::null_mut();
            let session = unsafe {
                capstudio_start_audio(
                    system.as_ptr(),
                    mic.as_ptr(),
                    options.system_audio,
                    options.microphone,
                    &mut message,
                )
            };
            NonNull::new(session)
                .map(|session| Self(Some(session)))
                .ok_or_else(|| {
                    owned_string(message).unwrap_or_else(|| "Audio capture could not start.".into())
                })
        }

        pub(super) fn finish(&mut self, times: &mut [u64; 2]) -> Option<String> {
            let session = self.0.take()?;
            owned_string(unsafe { capstudio_stop_audio(session.as_ptr(), times.as_mut_ptr()) })
        }
    }

    impl Drop for Audio {
        fn drop(&mut self) {
            let _ = self.finish(&mut [0; 2]);
        }
    }
}

#[cfg(windows)]
mod platform {
    use super::*;
    use std::{
        io::{Seek, SeekFrom},
        mem, ptr,
        sync::OnceLock,
        sync::mpsc,
    };
    use windows::Win32::{
        Media::Audio::{
            AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK,
            IAudioCaptureClient, IAudioClient, IMMDeviceEnumerator, MMDeviceEnumerator, eCapture,
            eConsole, eRender,
        },
        System::{
            Com::{
                CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
                CoUninitialize,
            },
            Performance::{QueryPerformanceCounter, QueryPerformanceFrequency},
        },
    };
    use windows_sys::Win32::{
        Foundation::{HWND, POINT, RECT},
        Graphics::Gdi::ClientToScreen,
        UI::{
            Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_MBUTTON, VK_RBUTTON},
            WindowsAndMessaging::{CURSOR_SHOWING, CURSORINFO, GetClientRect, GetCursorInfo},
        },
    };

    pub(super) fn clock_ns() -> u64 {
        static FREQ: OnceLock<i64> = OnceLock::new();
        let frequency = FREQ.get_or_init(|| {
            let mut value = 1;
            let _ = unsafe { QueryPerformanceFrequency(&mut value) };
            value.max(1)
        });
        let mut ticks = 0;
        let _ = unsafe { QueryPerformanceCounter(&mut ticks) };
        ((ticks.max(0) as u128) * 1_000_000_000 / (*frequency as u128)) as u64
    }

    pub(super) fn window_bounds(id: u64) -> Option<Bounds> {
        let mut rect = RECT::default();
        let mut origin = POINT::default();
        let hwnd = id as usize as HWND;
        if unsafe { GetClientRect(hwnd, &mut rect) } == 0
            || unsafe { ClientToScreen(hwnd, &mut origin) } == 0
        {
            return None;
        }
        let width = rect.right - rect.left;
        let height = rect.bottom - rect.top;
        (width > 0 && height > 0).then_some(Bounds {
            x: f64::from(origin.x),
            y: f64::from(origin.y),
            width: f64::from(width),
            height: f64::from(height),
        })
    }

    pub(super) fn cursor() -> Option<Sample> {
        let mut info = CURSORINFO {
            cbSize: size_of::<CURSORINFO>() as u32,
            ..Default::default()
        };
        if unsafe { GetCursorInfo(&mut info) } == 0 {
            return None;
        }
        let mut buttons = 0;
        for (index, key) in [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON].into_iter().enumerate() {
            if unsafe { GetAsyncKeyState(i32::from(key)) } < 0 {
                buttons |= 1 << index;
            }
        }
        Some(Sample {
            x: f64::from(info.ptScreenPos.x),
            y: f64::from(info.ptScreenPos.y),
            buttons,
            visible: info.flags & CURSOR_SHOWING != 0,
        })
    }

    type Worker = JoinHandle<Result<u64, String>>;
    pub(super) struct Audio {
        stop: Arc<AtomicBool>,
        workers: [Option<Worker>; 2],
    }

    impl Audio {
        pub(super) fn start(folder: &Path, options: Options) -> Result<Self, String> {
            let mut capture = Self {
                stop: Arc::new(AtomicBool::new(false)),
                workers: [None, None],
            };
            for (index, (enabled, name)) in
                [(options.system_audio, SYSTEM), (options.microphone, MIC)]
                    .into_iter()
                    .enumerate()
            {
                if !enabled {
                    continue;
                }
                let path = folder.join(name);
                let signal = capture.stop.clone();
                let (send, ready) = mpsc::sync_channel(1);
                capture.workers[index] = Some(
                    thread::Builder::new()
                        .name(format!("capstudio-audio-{index}"))
                        .spawn(move || {
                            let result = capture_audio(&path, index == 0, &signal, &send);
                            if let Err(ref reason) = result {
                                let _ = send.try_send(Err(reason.clone()));
                            }
                            result
                        })
                        .map_err(error)?,
                );
                ready
                    .recv_timeout(Duration::from_secs(10))
                    .map_err(error)??;
            }
            Ok(capture)
        }

        pub(super) fn finish(&mut self, times: &mut [u64; 2]) -> Option<String> {
            self.stop.store(true, Ordering::Release);
            let mut warnings = Vec::new();
            for (worker, time) in self.workers.iter_mut().zip(times) {
                if let Some(worker) = worker.take() {
                    match worker.join() {
                        Ok(Ok(start)) => *time = start,
                        Ok(Err(reason)) => warnings.push(reason),
                        Err(_) => {
                            warnings.push("Audio recording worker stopped unexpectedly.".into())
                        }
                    }
                }
            }
            (!warnings.is_empty()).then(|| warnings.join("\n"))
        }
    }

    impl Drop for Audio {
        fn drop(&mut self) {
            let _ = self.finish(&mut [0; 2]);
        }
    }

    struct ComThread;
    impl Drop for ComThread {
        fn drop(&mut self) {
            unsafe { CoUninitialize() };
        }
    }

    struct WaveFile {
        file: BufWriter<fs::File>,
        data_offset: u64,
        bytes: u32,
    }
    impl WaveFile {
        fn new(path: &Path, format: &[u8]) -> Result<Self, String> {
            let mut file = BufWriter::new(fs::File::create(path).map_err(error)?);
            file.write_all(b"RIFF\0\0\0\0WAVEfmt ").map_err(error)?;
            file.write_all(&(format.len() as u32).to_le_bytes())
                .map_err(error)?;
            file.write_all(format).map_err(error)?;
            if format.len() % 2 != 0 {
                file.write_all(&[0]).map_err(error)?;
            }
            file.write_all(b"data\0\0\0\0").map_err(error)?;
            let data_offset = file.stream_position().map_err(error)?;
            Ok(Self {
                file,
                data_offset,
                bytes: 0,
            })
        }
        fn write(&mut self, bytes: &[u8]) -> Result<(), String> {
            self.bytes = self
                .bytes
                .checked_add(bytes.len() as u32)
                .filter(|count| *count < u32::MAX - 1024)
                .ok_or("Audio track reached the WAV file size limit.")?;
            self.file.write_all(bytes).map_err(error)
        }
        fn finish(&mut self) -> Result<(), String> {
            if self.bytes % 2 != 0 {
                self.file.write_all(&[0]).map_err(error)?;
            }
            let size = self.file.stream_position().map_err(error)? as u32;
            self.file.seek(SeekFrom::Start(4)).map_err(error)?;
            self.file
                .write_all(&(size - 8).to_le_bytes())
                .map_err(error)?;
            self.file
                .seek(SeekFrom::Start(self.data_offset - 4))
                .map_err(error)?;
            self.file
                .write_all(&self.bytes.to_le_bytes())
                .map_err(error)?;
            self.file.flush().map_err(error)?;
            self.file.get_ref().sync_all().map_err(error)
        }
    }

    fn capture_audio(
        path: &Path,
        loopback: bool,
        stop: &AtomicBool,
        ready: &mpsc::SyncSender<Result<(), String>>,
    ) -> Result<u64, String> {
        // WASAPI interfaces and buffers are kept on their initialized COM thread.
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED)
                .ok()
                .map_err(error)?;
            let _com = ComThread;
            let devices: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).map_err(error)?;
            let endpoint = devices
                .GetDefaultAudioEndpoint(if loopback { eRender } else { eCapture }, eConsole)
                .map_err(error)?;
            let client: IAudioClient = endpoint.Activate(CLSCTX_ALL, None).map_err(error)?;
            let format = client.GetMixFormat().map_err(error)?;
            let bytes_per_frame = (*format).nBlockAlign as usize;
            let extra = (*format).cbSize as usize;
            let bytes = mem::size_of::<windows::Win32::Media::Audio::WAVEFORMATEX>() + extra;
            let flags = if loopback {
                AUDCLNT_STREAMFLAGS_LOOPBACK
            } else {
                0
            };
            let initialized =
                client.Initialize(AUDCLNT_SHAREMODE_SHARED, flags, 1_000_000, 0, format, None);
            let stored = if initialized.is_ok() && bytes_per_frame > 0 && extra <= 256 {
                Ok(std::slice::from_raw_parts(format.cast::<u8>(), bytes).to_vec())
            } else {
                Err("Could not initialize the default audio device's sample format.")
            };
            CoTaskMemFree(Some(format.cast()));
            initialized.map_err(error)?;
            let stored = stored?;
            let capture: IAudioCaptureClient = client.GetService().map_err(error)?;
            client.Start().map_err(error)?;
            let _ = ready.send(Ok(()));
            let mut first = 0;
            let mut output = None;
            let result = (|| {
                while !stop.load(Ordering::Acquire) {
                    while capture.GetNextPacketSize().map_err(error)? > 0 {
                        let mut data = ptr::null_mut();
                        let mut count = 0;
                        let mut flags = 0;
                        let mut time = 0;
                        capture
                            .GetBuffer(&mut data, &mut count, &mut flags, None, Some(&mut time))
                            .map_err(error)?;
                        let result = (|| {
                            if count == 0 {
                                return Ok(());
                            }
                            let out = if let Some(ref mut file) = output {
                                file
                            } else {
                                first = if time > 0 {
                                    time.saturating_mul(100)
                                } else {
                                    clock_ns()
                                };
                                output.insert(WaveFile::new(path, &stored)?)
                            };
                            let total = count as usize * bytes_per_frame;
                            if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || data.is_null() {
                                out.write(&vec![0; total])
                            } else {
                                out.write(std::slice::from_raw_parts(data, total))
                            }
                        })();
                        capture.ReleaseBuffer(count).map_err(error)?;
                        result?;
                    }
                    thread::sleep(Duration::from_millis(8));
                }
                Ok::<(), String>(())
            })();
            let _ = client.Stop();
            if let Some(mut file) = output {
                file.finish()?;
            }
            result?;
            Ok(first)
        }
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
mod platform {
    use super::*;
    pub(super) fn clock_ns() -> u64 {
        0
    }
    pub(super) fn cursor() -> Option<Sample> {
        None
    }
    pub(super) fn window_bounds(_: u64) -> Option<Bounds> {
        None
    }
    pub(super) struct Audio;
    impl Audio {
        pub(super) fn start(_: &Path, _: Options) -> Result<Self, String> {
            Err("Audio recording requires macOS or Windows.".into())
        }
        pub(super) fn finish(&mut self, _: &mut [u64; 2]) -> Option<String> {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn joins_paused_segments_without_time_between_tracks() {
        let Some(engine) = std::env::var_os("CAPSTUDIO_TEST_FFMPEG_DIR").map(PathBuf::from) else { return; };
        let exe = |name: &str| engine.join(format!("{name}{}", std::env::consts::EXE_SUFFIX));
        let binary = exe("ffmpeg");
        let probe = exe("ffprobe");
        let parent = tempfile::tempdir().unwrap();
        let mut segments = Vec::new();
        for (index, color) in ["red", "blue"].into_iter().enumerate() {
            let folder = parent.path().join(format!("segment {index}"));
            fs::create_dir(&folder).unwrap();
            render::checked(render::command(&binary).args([
                "-v", "error", "-f", "lavfi", "-i", &format!("color={color}:s=96x64:r=30:d=0.5"),
                "-c:v", "libx264", "-pix_fmt", "yuv420p",
            ]).arg(folder.join(SCREEN)).output()).unwrap();
            render::checked(render::command(&binary).args([
                "-v", "error", "-f", "lavfi", "-i", "sine=frequency=500:sample_rate=48000:duration=0.4",
            ]).arg(folder.join(MIC)).output()).unwrap();
            fs::write(folder.join(CURSOR), format!("{CURSOR_HEADER}\n{{\"ns\":150000000,\"x\":0.{},\"y\":0.5,\"visible\":true,\"buttons\":0}}\n", index + 2)).unwrap();
            save_manifest(&folder, vec![
                Track { file: SCREEN.into(), start_offset_ns: 100_000_000, media: Format::Screen { width: 96, height: 64, fps: 30 } },
                Track { file: CURSOR.into(), start_offset_ns: 0, media: Format::Cursor { images_dir: IMAGES.into() } },
                Track { file: MIC.into(), start_offset_ns: 120_000_000, media: Format::Microphone { sample_rate: 48_000, channels: 1 } },
            ]).unwrap();
            segments.push(Completed { folder, files: Vec::new(), warnings: Vec::new() });
        }
        let result = stitch(&binary, &probe, &segments).unwrap();
        for track in [SCREEN, MIC] {
            assert_eq!(render::probe(&probe, &result.folder.join(track), "test".into()).unwrap().frames, 30);
        }
        let events = render::read_cursor(&result.folder.join(CURSOR)).unwrap();
        assert_eq!(events.iter().filter(|event| event.visible).map(|event| (event.ns, event.x)).collect::<Vec<_>>(),
            vec![(50_000_000, 0.2), (550_000_000, 0.3)]);
        assert!(events.iter().any(|event| event.ns == 500_000_000 && !event.visible));
        assert!(segments.iter().all(|segment| segment.folder.join(SCREEN).is_file()));
    }
    #[test]
    fn bundle_manifest_round_trips_four_separate_track_files() {
        let folder = tempfile::tempdir().unwrap();
        let tracks = vec![
            Track {
                file: SCREEN.into(),
                start_offset_ns: 10,
                media: Format::Screen {
                    width: 1920,
                    height: 1080,
                    fps: 30,
                },
            },
            Track {
                file: SYSTEM.into(),
                start_offset_ns: 0,
                media: Format::SystemAudio {
                    sample_rate: 48000,
                    channels: 2,
                },
            },
            Track {
                file: MIC.into(),
                start_offset_ns: 5,
                media: Format::Microphone {
                    sample_rate: 48000,
                    channels: 1,
                },
            },
            Track {
                file: CURSOR.into(),
                start_offset_ns: 7,
                media: Format::Cursor {
                    images_dir: IMAGES.into(),
                },
            },
        ];
        let recording = folder.path().join("recording");
        fs::create_dir(&recording).unwrap();
        fs::write(recording.join(SCREEN), b"").unwrap();
        let expected = save_manifest(&recording, tracks).unwrap();

        let original_path = recording.join("..").join("recording");
        let (root, opened) = read_manifest(&original_path).unwrap();
        let screen = crate::local_path(&original_path.join(SCREEN)).unwrap();
        assert!(screen.starts_with(&root));
        assert_eq!(opened, expected);
    }
}
