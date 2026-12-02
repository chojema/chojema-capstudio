//! Export settings: output size, frame rate, quality, audio bitrate, an optional size budget and the encoder.
use crate::render::{CANCELLED, FPS, Project, checked, command, render_with, run_with_progress};
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Clone, Copy, Default, Deserialize, PartialEq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Quality {
    #[default]
    High,
    Medium,
    Low,
}

impl Quality {
    fn crf(self) -> u8 {
        match self {
            Self::High => 19,
            Self::Medium => 23,
            Self::Low => 28,
        }
    }
    /// Bits per pixel per frame for bitrate-driven encoders at this quality.
    fn bits_per_pixel(self) -> f64 {
        match self {
            Self::High => 0.10,
            Self::Medium => 0.06,
            Self::Low => 0.035,
        }
    }
}

#[derive(Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Options {
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub fps: Option<u32>,
    pub quality: Quality,
    /// 0 exports without an audio stream.
    pub audio_kbps: Option<u32>,
    pub target_mb: Option<f64>,
    pub encoder: Option<String>,
}

pub const FRAME_RATES: [u32; 4] = [30, 25, 24, 15];
pub const AUDIO_RATES: [u32; 5] = [320, 256, 192, 128, 96];
/// Hardware encoders tried on this platform, in order of preference.
pub const HARDWARE: &[&str] = if cfg!(target_os = "macos") {
    &["h264_videotoolbox"]
} else if cfg!(windows) {
    &["h264_nvenc", "h264_qsv", "h264_amf"]
} else {
    &[]
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Rate {
    Crf(u8),
    Kbps(u32),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Encoding {
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub video: Rate,
    pub audio_kbps: u32,
    pub encoder: String,
}

impl Encoding {
    /// The editor's original export: canvas size, 30 fps, libx264 CRF 19, AAC 192 kbps.
    #[cfg(test)]
    pub fn standard(width: u32, height: u32) -> Self {
        Self { width, height, fps: FPS, video: Rate::Crf(19), audio_kbps: 192, encoder: "libx264".into() }
    }

    pub fn video_args(&self) -> Vec<String> {
        self.video_args_with_cap(false)
    }

    fn video_args_with_cap(&self, cap_peak: bool) -> Vec<String> {
        let mut args = vec!["-c:v".to_string(), self.encoder.clone()];
        let kbps = match self.video {
            Rate::Crf(crf) => {
                args.extend(["-preset", "veryfast", "-crf"].map(String::from));
                args.push(crf.to_string());
                args.extend(["-pix_fmt", "yuv420p"].map(String::from));
                return args;
            }
            Rate::Kbps(kbps) => kbps,
        };
        let rate = |value: u32| format!("{value}k");
        match self.encoder.as_str() {
            "libx264" => args.extend(["-preset".into(), "medium".into()]),
            "h264_nvenc" => args.extend(["-preset", "p5", "-rc", "vbr"].map(String::from)),
            "h264_amf" => args.extend(["-rc".into(), "vbr_peak".into()]),
            _ => {}
        }
        let (peak, buffer) = if cap_peak {
            (kbps, (f64::from(kbps) * RECOMPRESSION_BUFFER).ceil() as u32)
        } else {
            (kbps * 3 / 2, kbps * 2)
        };
        args.extend(["-b:v".into(), rate(kbps), "-maxrate".into(), rate(peak), "-bufsize".into(), rate(buffer)]);
        let format = if self.encoder == "h264_qsv" { "nv12" } else { "yuv420p" };
        args.extend(["-pix_fmt".into(), format.into()]);
        args
    }
}

/// Lowest bits per pixel per frame accepted before the frame rate is lowered to protect picture quality.
const MIN_BITS_PER_PIXEL: f64 = 0.045;
/// Share of the size budget given to audio and video streams; the rest covers MP4 overhead and rate overshoot.
const BUDGET_SHARE: f64 = 0.985;
const MAX_VIDEO_KBPS: u32 = 800_000;
/// Buffer duration in seconds for the capped bitrate used when recompressing.
const RECOMPRESSION_BUFFER: f64 = 0.5;

/// Turns user options into an encoding for a timeline of `seconds`, fitting a size budget when one is set.
pub fn plan(options: &Options, canvas: (u32, u32), seconds: f64) -> Result<Encoding, String> {
    let (width, height) = match (options.width, options.height) {
        (Some(w), Some(h)) if (64..=7680).contains(&w) && (64..=7680).contains(&h) && w % 2 == 0 && h % 2 == 0 => (w, h),
        (None, None) => canvas,
        _ => return Err("Unsupported export resolution.".into()),
    };
    let fps = options.fps.unwrap_or(FPS);
    let audio = options.audio_kbps.unwrap_or(192);
    if !FRAME_RATES.contains(&fps) || (audio != 0 && !AUDIO_RATES.contains(&audio)) {
        return Err("Unsupported export frame rate or audio quality.".into());
    }
    let encoder = options.encoder.clone().unwrap_or_else(|| "libx264".into());
    if encoder != "libx264" && !HARDWARE.contains(&encoder.as_str()) {
        return Err("Unsupported video encoder.".into());
    }
    let pixels = f64::from(width) * f64::from(height);
    let quality_kbps = |fps: u32| (pixels * f64::from(fps) * options.quality.bits_per_pixel() / 1000.0).round() as u32;
    let Some(target) = options.target_mb else {
        let video = if encoder == "libx264" { Rate::Crf(options.quality.crf()) } else { Rate::Kbps(quality_kbps(fps)) };
        return Ok(Encoding { width, height, fps, video, audio_kbps: audio, encoder });
    };
    if !(1.0..=100_000.0).contains(&target) || seconds <= 0.0 {
        return Err("Choose a target size between 1 MB and 100,000 MB.".into());
    }
    let budget = target * 8_000.0 * BUDGET_SHARE / seconds;
    // Keep the resolution; give audio less room first, then lower the frame rate until the picture holds up.
    let mut audio_kbps = audio;
    for lower in AUDIO_RATES.iter().copied().filter(|rate| *rate <= audio) {
        audio_kbps = lower;
        if budget - f64::from(lower) >= f64::from(lower) * 4.0 {
            break;
        }
    }
    let video_budget = budget - f64::from(audio_kbps);
    if video_budget < 150.0 {
        let minimum = (150.0 + f64::from(audio_kbps)) * seconds / (8_000.0 * BUDGET_SHARE);
        return Err(format!("The target size is too small for this video; allow at least {:.1} MB.", minimum.ceil()));
    }
    let candidates: Vec<u32> = FRAME_RATES.iter().copied().filter(|rate| *rate <= fps).collect();
    let chosen = candidates
        .iter()
        .copied()
        .find(|rate| video_budget * 1000.0 / (pixels * f64::from(*rate)) >= MIN_BITS_PER_PIXEL)
        .unwrap_or(*candidates.last().unwrap());
    let kbps = (video_budget as u32).min(MAX_VIDEO_KBPS);
    Ok(Encoding { width, height, fps: chosen, video: Rate::Kbps(kbps), audio_kbps, encoder })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Outcome {
    pub bytes: u64,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub video_kbps: Option<u32>,
    pub audio_kbps: u32,
    pub encoder: String,
    /// Encodes it took to fit the size budget.
    pub attempts: u32,
    /// The hardware encoder failed or exceeded the size budget, so libx264 produced the file.
    pub cpu_fallback: bool,
}

#[derive(Serialize)]
#[serde(tag = "phase", rename_all = "camelCase")]
pub enum Progress<'a> {
    Rendering { attempt: u32, percent: u8, encoder: &'a str, recompressing: bool },
    Checking { attempt: u32 },
    Saving,
}

enum EncodeSource<'a> {
    Timeline(&'a Project),
    Composed { path: &'a Path, frames: u32 },
}

fn encode(
    binary: &Path, source: EncodeSource<'_>, output: &Path, encoding: &Encoding,
    attempt: u32, notify: &mut impl FnMut(Progress<'_>),
) -> Result<u64, String> {
    let recompressing = matches!(&source, EncodeSource::Composed { .. });
    let mut report = |percent| notify(Progress::Rendering { attempt, percent, encoder: &encoding.encoder, recompressing });
    report(0);
    match source {
        EncodeSource::Timeline(project) => render_with(binary, project, output, encoding, &mut report)?,
        EncodeSource::Composed { path, frames } => {
            let mut process = command(binary);
            process.args(["-hide_banner", "-loglevel", "error", "-nostdin", "-y", "-i"]).arg(path)
                .args(["-map", "0:v:0", "-map", "0:a:0?", "-c:a", "copy", "-fps_mode", "passthrough"])
                .args(encoding.video_args_with_cap(true)).args(["-movflags", "+faststart", "-f", "mp4"]);
            run_with_progress(process.arg(output), frames, &mut report)?;
        }
    }
    notify(Progress::Checking { attempt });
    let bytes = std::fs::metadata(output).map_err(crate::error)?.len();
    if bytes == 0 { return Err("The encoder produced an empty file.".into()); }
    Ok(bytes)
}

fn outcome(encoding: &Encoding, bytes: u64, attempts: u32, cpu_fallback: bool) -> Outcome {
    Outcome {
        bytes, attempts, cpu_fallback, width: encoding.width, height: encoding.height, fps: encoding.fps,
        video_kbps: match encoding.video { Rate::Kbps(kbps) => Some(kbps), Rate::Crf(_) => None },
        audio_kbps: encoding.audio_kbps, encoder: encoding.encoder.clone(),
    }
}

pub fn export(
    binary: &Path, project: &Project, output: &mut tempfile::NamedTempFile, options: &Options,
    mut notify: impl FnMut(Progress<'_>),
) -> Result<Outcome, String> {
    let end = project.clips.iter().map(|clip| clip.start + clip.length).max().ok_or("The timeline is empty.")?;
    let seconds = f64::from(end) / f64::from(FPS);
    let canvas = project.dimensions().ok_or("Unknown export size.")?;
    let mut encoding = plan(options, canvas, seconds)?;
    let mut attempts = 1;
    let hardware = encoding.encoder != "libx264";
    let bytes = match encode(binary, EncodeSource::Timeline(project), output.path(), &encoding, attempts, &mut notify) {
        Err(reason) if hardware && options.target_mb.is_some() && reason != CANCELLED => {
            encoding.encoder = "libx264".into();
            attempts += 1;
            encode(binary, EncodeSource::Timeline(project), output.path(), &encoding, attempts, &mut notify)?
        }
        result => result?,
    };
    let initial = outcome(&encoding, bytes, attempts, hardware && encoding.encoder == "libx264");
    let Some(target) = options.target_mb else { return Ok(initial); };
    let limit = (target * 1_000_000.0) as u64;
    fit_size(binary, output, encoding, end, limit, initial, &mut notify)
}

fn fit_size(
    binary: &Path, output: &mut tempfile::NamedTempFile, mut encoding: Encoding, frames: u32,
    limit: u64, initial: Outcome, notify: &mut impl FnMut(Progress<'_>),
) -> Result<Outcome, String> {
    if initial.bytes <= limit { return Ok(initial); }
    let cpu_fallback = initial.cpu_fallback || encoding.encoder != "libx264";
    encoding.encoder = "libx264".into();
    let folder = output.path().parent().ok_or("Missing output folder.")?;
    let mut candidate = tempfile::Builder::new().suffix(".mp4").tempfile_in(folder).map_err(crate::error)?;
    let seconds = f64::from(frames) / f64::from(FPS);
    let audio_bytes = f64::from(encoding.audio_kbps) * 125.0 * seconds;
    let video_budget = (limit as f64 * 0.97 - audio_bytes).max(0.0);
    // A brief buffer allowance also keeps short clips from overshooting.
    let mut kbps = ((video_budget / (125.0 * (seconds + RECOMPRESSION_BUFFER))) as u32).clamp(100, MAX_VIDEO_KBPS);
    // Always recompress the first MP4, so an extra retry never adds another generation of loss.
    for attempt in (initial.attempts + 1)..=(initial.attempts + 2) {
        encoding.video = Rate::Kbps(kbps);
        let source = EncodeSource::Composed { path: output.path(), frames };
        let bytes = encode(binary, source, candidate.path(), &encoding, attempt, notify)?;
        if bytes <= limit {
            std::mem::swap(output, &mut candidate);
            return Ok(outcome(&encoding, bytes, attempt, cpu_fallback));
        }
        let measured = (bytes as f64 - audio_bytes).max(1.0);
        let reduced = ((f64::from(kbps) * (video_budget / measured).min(0.95)) as u32).max(100);
        if reduced >= kbps { break; }
        kbps = reduced;
    }
    Err("The export could not be kept within the target size.".into())
}

/// Hardware encoders that actually encode a short test clip on this machine.
pub fn hardware_encoders(binary: &Path) -> Vec<String> {
    HARDWARE
        .iter()
        .filter(|encoder| {
            checked(
                command(binary)
                    .args(["-hide_banner", "-loglevel", "error", "-f", "lavfi", "-i", "color=c=black:s=256x144:r=30:d=0.2", "-c:v"])
                    .arg(encoder)
                    .args(["-pix_fmt", if **encoder == "h264_qsv" { "nv12" } else { "yuv420p" }, "-f", "null", "-"])
                    .output(),
            )
            .is_ok()
        })
        .map(|encoder| encoder.to_string())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn options(target: Option<f64>) -> Options {
        Options { target_mb: target, ..Default::default() }
    }

    #[test]
    fn plans_quality_modes_and_validates() {
        let encoding = plan(&options(None), (1920, 1080), 60.0).unwrap();
        assert_eq!(encoding, Encoding::standard(1920, 1080));
        let low = Options { quality: Quality::Low, fps: Some(24), audio_kbps: Some(128), width: Some(1280), height: Some(720), ..Default::default() };
        let encoding = plan(&low, (1920, 1080), 60.0).unwrap();
        assert_eq!((encoding.width, encoding.fps, encoding.video, encoding.audio_kbps), (1280, 24, Rate::Crf(28), 128));
        assert!(plan(&Options { fps: Some(60), ..Default::default() }, (1920, 1080), 1.0).is_err());
        let mute = |target_mb| Options { audio_kbps: Some(0), target_mb, ..Default::default() };
        assert_eq!(plan(&mute(None), (1920, 1080), 60.0).unwrap().audio_kbps, 0);
        assert_eq!(plan(&mute(Some(100.0)), (1920, 1080), 60.0).unwrap().audio_kbps, 0);
        assert!(plan(&Options { audio_kbps: Some(1), ..Default::default() }, (1920, 1080), 1.0).is_err());
        assert!(plan(&Options { width: Some(1281), height: Some(720), ..Default::default() }, (1920, 1080), 1.0).is_err());
        assert!(plan(&Options { encoder: Some("libx265".into()), ..Default::default() }, (1920, 1080), 1.0).is_err());
    }

    #[test]
    fn size_budget_keeps_resolution_and_lowers_rates() {
        // 100 MB over 10 minutes at 1080p: about 1.24 Mbps in total.
        let encoding = plan(&options(Some(100.0)), (1920, 1080), 600.0).unwrap();
        assert_eq!((encoding.width, encoding.height), (1920, 1080));
        assert!(encoding.fps < 30, "{encoding:?}");
        let Rate::Kbps(video) = encoding.video else { panic!() };
        let total = f64::from(video + encoding.audio_kbps) * 600.0 / 8_000.0;
        assert!(total <= 100.0 * BUDGET_SHARE + 0.01, "{total}");
        // The target budget also applies when it is higher than the ordinary quality preset.
        let roomy = plan(&options(Some(100.0)), (1920, 1080), 35.0).unwrap();
        assert_eq!(roomy.fps, 30);
        assert_eq!(roomy.video, Rate::Kbps((100.0 * 8_000.0 * BUDGET_SHARE / 35.0 - 192.0) as u32));
        let error = plan(&options(Some(1.0)), (1920, 1080), 3600.0).unwrap_err();
        assert!(error.contains("at least"), "{error}");
    }

    #[test]
    fn ffmpeg_exports_with_options_and_size_budget() {
        let Some(engine) = std::env::var_os("CAPSTUDIO_TEST_FFMPEG_DIR").map(std::path::PathBuf::from) else {
            return;
        };
        let ffmpeg = engine.join(format!("ffmpeg{}", std::env::consts::EXE_SUFFIX));
        let ffprobe = engine.join(format!("ffprobe{}", std::env::consts::EXE_SUFFIX));
        let folder = tempfile::tempdir().unwrap();
        let source = folder.path().join("motion.mp4");
        // Busy moving content so the size budget actually constrains the encoder.
        checked(command(&ffmpeg).args(["-v", "error", "-f", "lavfi", "-i", "testsrc2=s=1280x720:r=30:d=8,noise=alls=30:allf=t",
            "-f", "lavfi", "-i", "sine=f=440:d=8:r=48000", "-shortest", "-pix_fmt", "yuv420p", "-c:v", "libx264", "-crf", "18"])
            .arg(&source).output()).unwrap();
        let project: Project = serde_json::from_value(serde_json::json!({
            "version": 1, "title": "Export", "size": "1080", "muted": [false],
            "media": [{"id": "m", "name": "m", "path": source, "kind": "video", "frames": 240, "audio": true, "width": 1280, "height": 720}],
            "clips": [{"id": "c", "mediaId": "m", "track": 0, "start": 0, "sourceIn": 0, "length": 240, "volume": 100}]
        })).unwrap();
        let probe = |path: &Path| -> serde_json::Value {
            serde_json::from_slice(&checked(command(&ffprobe).args(["-v", "error", "-select_streams", "v:0", "-show_entries",
                "stream=width,height,r_frame_rate,codec_name", "-of", "json"]).arg(path).output()).unwrap().stdout).unwrap()
        };
        let mut output = tempfile::NamedTempFile::new_in(folder.path()).unwrap();
        let mut progress = Vec::new();
        let outcome = export(&ffmpeg, &project, &mut output, &Options { target_mb: Some(1.0), ..Default::default() }, |event| {
            if let Progress::Rendering { percent, .. } = event { progress.push(percent); }
        }).unwrap();
        let stream = &probe(output.path())["streams"][0];
        assert!((1..=1_000_000).contains(&outcome.bytes), "{} bytes after {} encodes", outcome.bytes, outcome.attempts);
        assert!(progress.iter().any(|&percent| percent > 0), "{progress:?}");
        assert_eq!((stream["width"].as_u64(), stream["height"].as_u64()), (Some(1920), Some(1080)));
        assert!(outcome.fps < 30, "{}", outcome.fps);
        assert_eq!(stream["r_frame_rate"].as_str().unwrap(), format!("{}/1", outcome.fps));
        let mut scaled = tempfile::NamedTempFile::new_in(folder.path()).unwrap();
        let options = Options { width: Some(1280), height: Some(720), fps: Some(24), quality: Quality::Medium, audio_kbps: Some(128), ..Default::default() };
        export(&ffmpeg, &project, &mut scaled, &options, |_| {}).unwrap();
        let stream = &probe(scaled.path())["streams"][0];
        assert_eq!((stream["width"].as_u64(), stream["height"].as_u64(), stream["r_frame_rate"].as_str()), (Some(1280), Some(720), Some("24/1")));
        let mut silent = tempfile::NamedTempFile::new_in(folder.path()).unwrap();
        export(&ffmpeg, &project, &mut silent, &Options { audio_kbps: Some(0), ..Default::default() }, |_| {}).unwrap();
        let audio = checked(command(&ffprobe).args(["-v", "error", "-select_streams", "a", "-show_entries", "stream=index", "-of", "csv=p=0"])
            .arg(silent.path()).output()).unwrap().stdout;
        assert!(audio.is_empty(), "muted export has an audio stream");
        for encoder in hardware_encoders(&ffmpeg) {
            let mut file = tempfile::NamedTempFile::new_in(folder.path()).unwrap();
            let outcome = export(&ffmpeg, &project, &mut file, &Options { encoder: Some(encoder.clone()), target_mb: Some(2.0), ..Default::default() }, |_| {}).unwrap();
            assert!((1..=2_000_000).contains(&outcome.bytes) && probe(file.path())["streams"][0]["codec_name"] == "h264", "{encoder}: {}", outcome.bytes);
            eprintln!("{encoder}: {} bytes, {} encodes, cpu fallback {}", outcome.bytes, outcome.attempts, outcome.cpu_fallback);
        }
    }

    #[test]
    fn ffmpeg_exports_within_100mb() {
        let (Some(engine), Some(source)) = (
            std::env::var_os("CAPSTUDIO_TEST_FFMPEG_DIR").map(std::path::PathBuf::from),
            std::env::var_os("CAPSTUDIO_TEST_LARGE_EXPORT").map(std::path::PathBuf::from),
        ) else { return; };
        let ffmpeg = engine.join(format!("ffmpeg{}", std::env::consts::EXE_SUFFIX));
        let ffprobe = engine.join(format!("ffprobe{}", std::env::consts::EXE_SUFFIX));
        let media = crate::render::probe(&ffprobe, &source, "large".into()).unwrap();
        let frames = media.frames;
        let source_bytes = std::fs::metadata(source).unwrap().len();
        let project: Project = serde_json::from_value(serde_json::json!({
            "version":1, "title":"100 MB target", "size":"1080", "muted":[false], "media":[media],
            "clips":[{"id":"clip","mediaId":"large","track":0,"start":0,"sourceIn":0,"length":frames,"volume":100}]
        })).unwrap();
        let mut output = tempfile::Builder::new().suffix(".mp4").tempfile().unwrap();
        let result = export(&ffmpeg, &project, &mut output, &options(Some(100.0)), |_| {}).unwrap();
        eprintln!("source: {source_bytes} bytes, 100 MB target: {} bytes, {} encodes", result.bytes, result.attempts);
        assert!((1..=100_000_000).contains(&result.bytes));
    }

    #[test]
    fn ffmpeg_saves_first_export_below_the_limit() {
        let Some(engine) = std::env::var_os("CAPSTUDIO_TEST_FFMPEG_DIR").map(std::path::PathBuf::from) else { return; };
        let ffmpeg = engine.join(format!("ffmpeg{}", std::env::consts::EXE_SUFFIX));
        let folder = tempfile::tempdir().unwrap();
        let source = folder.path().join("solid.mp4");
        checked(command(&ffmpeg).args(["-v", "error", "-f", "lavfi", "-i", "color=c=blue:s=160x90:r=30:d=2",
            "-an", "-c:v", "libx264"]).arg(&source).output()).unwrap();
        let project: Project = serde_json::from_value(serde_json::json!({
            "version":1, "title":"File limit", "size":"720", "canvas":[160, 90], "muted":[false],
            "media":[{"id":"m","name":"m","path":source,"kind":"video","frames":60,"audio":false,"width":160,"height":90}],
            "clips":[{"id":"c","mediaId":"m","track":0,"start":0,"sourceIn":0,"length":60,"volume":100}]
        })).unwrap();
        let mut output = tempfile::Builder::new().suffix(".mp4").tempfile_in(folder.path()).unwrap();
        let options = Options { target_mb: Some(1.0), audio_kbps: Some(0), ..Default::default() };
        let result = export(&ffmpeg, &project, &mut output, &options, |_| {}).unwrap();
        assert!((1..950_000).contains(&result.bytes));
        assert_eq!(result.attempts, 1);
    }

    #[test]
    fn ffmpeg_recompresses_the_finished_video_and_copies_audio() {
        let Some(engine) = std::env::var_os("CAPSTUDIO_TEST_FFMPEG_DIR").map(std::path::PathBuf::from) else { return; };
        let ffmpeg = engine.join(format!("ffmpeg{}", std::env::consts::EXE_SUFFIX));
        let ffprobe = engine.join(format!("ffprobe{}", std::env::consts::EXE_SUFFIX));
        let folder = tempfile::tempdir().unwrap();
        let mut output = tempfile::Builder::new().suffix(".mp4").tempfile_in(folder.path()).unwrap();
        checked(command(&ffmpeg).args(["-v", "error", "-y", "-f", "lavfi", "-i",
            "testsrc2=s=320x180:r=30:d=3,noise=alls=55:allf=t", "-f", "lavfi", "-i", "sine=f=440:d=3:r=48000",
            "-c:v", "libx264", "-crf", "12", "-c:a", "aac", "-b:a", "96k", "-shortest"])
            .arg(output.path()).output()).unwrap();
        let probe = |args: &[&str], file: &Path| {
            checked(command(&ffprobe).args(["-v", "error"]).args(args).arg(file).output()).unwrap().stdout
        };
        let audio_hashes = |file: &Path| {
            let packets = probe(&["-select_streams", "a:0", "-show_packets", "-show_data_hash", "sha256",
                "-show_entries", "packet=data_hash", "-of", "csv=p=0"], file);
            String::from_utf8(packets).unwrap().lines().filter(|line| line.starts_with("SHA256:"))
                .map(str::to_owned).collect::<Vec<_>>()
        };
        let video_props = |file: &Path| probe(&["-select_streams", "v:0", "-show_entries",
            "stream=width,height,r_frame_rate,nb_frames,duration", "-of", "csv=p=0"], file);
        let original_audio = audio_hashes(output.path());
        let original_video = video_props(output.path());
        assert!(!original_audio.is_empty() && !original_video.is_empty());
        let original_bytes = output.as_file().metadata().unwrap().len();
        let limit = 190_000;
        assert!(original_bytes > limit);
        let mut encoding = Encoding::standard(320, 180);
        encoding.video = Rate::Kbps(6_000);
        encoding.audio_kbps = 96;
        let initial = outcome(&encoding, original_bytes, 1, false);
        let mut recompression = vec![];
        let result = fit_size(&ffmpeg, &mut output, encoding, 90, limit, initial, &mut |event| {
            if let Progress::Rendering { attempt, percent: 0, recompressing, .. } = event {
                recompression.push((attempt, recompressing));
            }
        }).unwrap();
        assert!((2..=3).contains(&result.attempts));
        assert_eq!(recompression, (2..=result.attempts).map(|attempt| (attempt, true)).collect::<Vec<_>>());
        assert!((1..=limit).contains(&result.bytes));
        assert_eq!(result.bytes, output.as_file().metadata().unwrap().len());
        assert_eq!(video_props(output.path()), original_video);
        assert_eq!(audio_hashes(output.path()), original_audio);
        eprintln!("{} → {} bytes; {} recompressions, copied {} audio packets",
            original_bytes, result.bytes, result.attempts - 1, original_audio.len());
    }

    #[test]
    fn encoder_arguments() {
        let mut encoding = Encoding::standard(1280, 720);
        assert!(encoding.video_args().join(" ").contains("-crf 19"));
        encoding.video = Rate::Kbps(2000);
        assert!(encoding.video_args().join(" ").contains("-b:v 2000k -maxrate 3000k -bufsize 4000k"));
        encoding.encoder = "h264_videotoolbox".into();
        let args = encoding.video_args().join(" ");
        assert!(args.contains("-c:v h264_videotoolbox -b:v 2000k -maxrate 3000k"), "{args}");
    }
}
