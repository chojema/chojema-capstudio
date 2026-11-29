use crate::render::{
    self, Clip, Crop, CursorFx, Curve, FPS, Graphic, Kind, MAX_FRAMES, MAX_SPEED, MIN_SPEED, Media, Project, Step, TrackMode, Transform,
};
use crate::{error, inspect_media, local_path, tool};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::{BTreeSet, HashMap},
    fs,
    io::Write,
    path::{Component, Path, PathBuf},
};
use tauri::{AppHandle, Manager};

const EDIT_RATE: i64 = 705_600_000;
const MAX_FILE: u64 = 32_000_000;

#[derive(Serialize)]
pub struct Imported {
    project: Project,
    warnings: Vec<String>,
    annotations: Vec<Annotation>,
    #[serde(skip)]
    trec_sources: HashMap<String, PathBuf>,
    #[serde(skip)]
    cursor_styles: HashMap<String, CursorFx>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Annotation {
    track: usize,
    start: u32,
    length: u32,
    transform: Option<Transform>,
    transform_offset: f64,
    graphic: Graphic,
}

fn number(value: &Value) -> Option<f64> {
    value
        .as_f64()
        .or_else(|| value.as_str()?.parse().ok())
        .filter(|n| n.is_finite())
}

/// Camtasia speed scalar (timeline / source duration): an integer, float or fraction string such as "51/101".
fn scalar(value: &Value) -> f64 {
    let parsed = value.as_str().and_then(|text| {
        let (top, bottom) = text.split_once('/')?;
        let (top, bottom): (f64, f64) = (top.trim().parse().ok()?, bottom.trim().parse().ok()?);
        (bottom != 0.0).then(|| top / bottom)
    });
    parsed.or_else(|| number(value)).filter(|value| *value > 0.0).unwrap_or(1.0)
}

/// Exact fraction string Camtasia accepts for a speed scalar (`1 / speed`).
fn scalar_text(speed: f64) -> Value {
    if (speed - 1.0).abs() < 1e-9 {
        return json!(1);
    }
    let bottom = (speed * 10_000.0).round() as i64;
    let (mut a, mut b) = (10_000_i64, bottom);
    while b != 0 {
        (a, b) = (b, a % b);
    }
    json!(format!("{}/{}", 10_000 / a, bottom / a))
}

/// A parameter's value, from a plain number or a keyframed parameter's default.
fn parameter(value: &Value) -> Option<f64> {
    number(value).or_else(|| number(&value["defaultValue"]))
}

fn seconds(value: &Value, rate: f64) -> f64 {
    number(value).unwrap_or(0.0) / rate
}

fn frames(seconds: f64) -> u32 {
    (seconds * f64::from(FPS))
        .round()
        .clamp(0.0, f64::from(MAX_FRAMES)) as u32
}

fn ticks(seconds: f64) -> i64 {
    (seconds * EDIT_RATE as f64).round() as i64
}

fn list(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}

fn channel(value: &Value, fallback: f64, rate: f64, sign: f64) -> Curve {
    let initial = number(value)
        .or_else(|| number(&value["defaultValue"]))
        .unwrap_or(fallback)
        * sign;
    let mut steps = Vec::new();
    let mut previous = 0.0_f64;
    for key in list(&value["keyframes"]).iter().take(128) {
        let Some(target) = number(&key["value"]) else {
            continue;
        };
        let start = seconds(&key["time"], rate).max(previous);
        let end = if key["endTime"].is_number() {
            seconds(&key["endTime"], rate)
        } else {
            start + seconds(&key["duration"], rate)
        };
        if start > 86_400.0 {
            break;
        }
        let end = end.clamp(start, 86_400.0);
        steps.push(Step {
            start,
            end,
            value: target * sign,
        });
        previous = end;
    }
    Curve { initial, steps }
}

fn transform(node: &Value, rate: f64, warnings: &mut BTreeSet<String>) -> Option<Transform> {
    let p = &node["parameters"];
    let keys = ["translation0", "translation1", "scale0", "scale1"];
    let framing = ["geometryCrop0", "geometryCrop1", "geometryCrop2", "geometryCrop3", "rotation2", "cursorScale", "cursorOpacity"];
    if let Some(properties) = p.as_object() {
        if properties.keys().any(|key| !keys.contains(&key.as_str()) && !framing.contains(&key.as_str())) {
            warnings.insert("Some project properties are unavailable (for example effects or cursor styling).".into());
        }
    }
    if !keys.iter().any(|key| !p[key].is_null()) {
        return None;
    }
    if keys
        .iter()
        .any(|key| !list(&p[key]["keyframes"]).is_empty() && p[key]["interp"] != "linr")
    {
        warnings.insert("Nonlinear keyframe easing was converted to linear interpolation.".into());
    }
    Some(Transform {
        x: channel(&p["translation0"], 0.0, rate, 1.0),
        y: channel(&p["translation1"], 0.0, rate, -1.0),
        sx: channel(&p["scale0"], 1.0, rate, 1.0),
        sy: channel(&p["scale1"], 1.0, rate, 1.0),
    })
}

/// Crop (source pixels, `geometryCrop0..3` = left, top, right, bottom) and rotation (`rotation2`, radians).
/// Camtasia's y axis points up, so a counterclockwise angle there is negative in CapStudio.
fn framing(node: &Value, (w, h): (f64, f64), warnings: &mut BTreeSet<String>) -> (Option<Crop>, f64) {
    let p = &node["parameters"];
    let animated = |key: &str| !list(&p[key]["keyframes"]).is_empty();
    if (0..4).any(|i| animated(&format!("geometryCrop{i}"))) || animated("rotation2") {
        warnings.insert("Animated crop and rotation were imported at their starting values.".into());
    }
    let side = |i: usize| parameter(&p[format!("geometryCrop{i}")]).unwrap_or(0.0);
    let crop = Crop::from_fractions(side(0) / w, side(1) / h, side(2) / w, side(3) / h);
    if crop.is_none() && (0..4).any(|i| side(i) > 0.0) {
        warnings.insert("A crop that would remove the whole clip was skipped.".into());
    }
    let degrees = -parameter(&p["rotation2"]).unwrap_or(0.0).to_degrees();
    let rotation = (degrees + 180.0).rem_euclid(360.0) - 180.0;
    let rotation = if (rotation * 1000.0).round() == 0.0 { 0.0 } else { (rotation * 1000.0).round() / 1000.0 };
    (crop, rotation)
}

fn source_path(folder: &Path, name: &str) -> Option<PathBuf> {
    let normalized = name.replace('\\', "/");
    let path = Path::new(&normalized);
    if path.is_absolute() {
        if let Ok(file) = local_path(path)
            && file.is_file()
        {
            return Some(file);
        }
    } else if path
        .components()
        .all(|part| matches!(part, Component::Normal(_)))
    {
        if let Ok(file) = local_path(&folder.join(path))
            && file.is_file()
        {
            return Some(file);
        }
    }
    let name = path.file_name()?;
    ["", "Media", "media", "Assets", "assets"]
        .into_iter()
        .find_map(|dir| {
            let file = local_path(&folder.join(dir).join(name)).ok()?;
            file.is_file().then_some(file)
        })
}

#[derive(Clone, Copy, Deserialize, Eq, Hash, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Stream {
    Default,
    Video,
    Audio(u32),
    VideoAudio(u32),
}

fn native_source(app: &AppHandle, path: &Path, stream: Stream) -> Result<Media, String> {
    let kind = render::kind(path);
    let trec = path
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("trec"));
    let converted = trec
        || matches!(stream, Stream::Audio(_) if kind != Some(Kind::Audio))
        || matches!(stream, Stream::Video | Stream::VideoAudio(_)) && kind == Some(Kind::Video);
    if !converted {
        return inspect_media(app, path);
    }

    let folder = app
        .path()
        .app_data_dir()
        .map_err(error)?
        .join("camtasia-media");
    fs::create_dir_all(&folder).map_err(error)?;
    let audio_only = matches!(stream, Stream::Audio(_));
    let extension = if audio_only { ".m4a" } else { ".mp4" };
    let mut temp = tempfile::Builder::new()
        .prefix("Imported-")
        .suffix(extension)
        .tempfile_in(folder)
        .map_err(error)?;
    let mut process = render::command(&tool(app, "ffmpeg"));
    process
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-nostdin",
            "-y",
            "-protocol_whitelist",
            "file,pipe",
            "-i",
        ])
        .arg(path);
    if !audio_only {
        process.args([
            "-map", "0:v:0", "-c:v", "libx264", "-preset", "veryfast", "-pix_fmt", "yuv420p",
        ]);
    }
    match stream {
        Stream::Audio(index) | Stream::VideoAudio(index) => {
            process.args(["-map", &format!("0:{index}"), "-c:a", "aac", "-b:a", "192k"]);
        }
        Stream::Default if trec => {
            process.args(["-map", "0:a:0?", "-c:a", "aac", "-b:a", "192k"]);
        }
        _ => {
            process.arg("-an");
        }
    }
    render::checked(process.arg(temp.path()).output())?;
    temp.as_file_mut().sync_all().map_err(error)?;
    let (_, retained) = temp.keep().map_err(error)?;
    let mut media = inspect_media(app, &retained)?;
    media.name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("Media")
        .into();
    Ok(media)
}

struct Reader<'a, F> {
    rate: f64,
    folder: &'a Path,
    sources: HashMap<u64, &'a Value>,
    resolve: F,
    media: HashMap<(u64, Stream), String>,
    project: Project,
    warnings: BTreeSet<String>,
    annotations: Vec<Annotation>,
    trec_sources: HashMap<String, PathBuf>,
    cursor_styles: HashMap<String, CursorFx>,
}

impl<F: FnMut(&Path, Stream) -> Result<Media, String>> Reader<'_, F> {
    fn media(&mut self, id: u64, stream: Stream, kind: Kind) -> Option<String> {
        if let Some(item) = self.media.get(&(id, stream)) {
            return Some(item.clone());
        }
        let file = self.sources.get(&id).and_then(|source| source["src"].as_str())
            .filter(|file| !file.is_empty() && file.len() <= 4096)
            .unwrap_or("Unknown media");
        let path = source_path(self.folder, file);
        let result = path.as_deref()
            .ok_or_else(|| "File missing".to_string())
            .and_then(|path| (self.resolve)(path, stream));
        let resolved = match result {
            Ok(media) => {
                let id = media.id.clone();
                if media.kind == Kind::Video && let Some(path) = path.filter(|path| trec(path)) {
                    self.trec_sources.insert(id.clone(), path);
                }
                if !self.project.media.iter().any(|item| item.id == id) {
                    self.project.media.push(media);
                }
                id
            }
            Err(reason) => {
                let name = file
                    .rsplit(['/', '\\'])
                    .next()
                    .filter(|name| !name.is_empty())
                    .unwrap_or("Media");
                self.warnings.insert(format!("{name}: {reason}"));
                let id = format!("missing-{}", self.project.media.len());
                self.project.media.push(Media {
                    id: id.clone(), name: name.to_string(), path: PathBuf::from(file), kind,
                    frames: MAX_FRAMES, audio: kind == Kind::Audio || matches!(stream, Stream::Default | Stream::VideoAudio(_)) && kind == Kind::Video,
                    alpha: false, width: 0, height: 0,
                    thumbnail: None, waveform: None, object_png: None, graphic: None,
                    cursor_events: None, group: None, missing: true, camtasia_stream: Some(stream),
                });
                id
            }
        };
        self.media.insert((id, stream), resolved.clone());
        Some(resolved)
    }

    fn clip(&mut self, node: &Value, track: usize, base: f64, bound: (f64, f64)) {
        let kind = node["_type"].as_str().unwrap_or("");
        if !list(&node["effects"]).is_empty() {
            self.warnings.insert("Camtasia effects are unavailable in this import.".into());
        }
        let camtasia_speed = 1.0 / scalar(&node["scalar"]);
        let start_raw = base + seconds(&node["start"], self.rate);
        let finish = (start_raw + seconds(&node["duration"], self.rate)).min(bound.1);
        let start = start_raw.max(bound.0);
        let start_frame = frames(start);
        let requested = frames(finish).saturating_sub(start_frame);
        if requested == 0 { return; }
        if kind == "Callout" {
            if let Some(graphic) = annotation_graphic(&node["def"]) {
                let transform = transform(node, self.rate, &mut self.warnings);
                self.annotations.push(Annotation { track, start: start_frame, length: requested,
                    transform, transform_offset: start - start_raw, graphic });
                self.warnings.insert("Camtasia text and callouts use CapStudio styling; check their appearance.".into());
                return;
            }
        }
        let (video, audio) = match kind {
            "UnifiedMedia" => (node.get("video"), node.get("audio")),
            "VMFile" | "IMFile" | "ScreenVMFile" => (Some(node), None),
            "AMFile" => (None, Some(node)),
            _ => {
                self.warnings
                    .insert(format!("Unsupported Camtasia clip: {kind}."));
                return;
            }
        };
        let source_start = seconds(&node["mediaStart"], self.rate);
        let audio_src = audio.and_then(|part| part["src"].as_u64());
        let video_src = video.and_then(|part| part["src"].as_u64());
        let a_index = audio
            .and_then(|part| part["trackNumber"].as_u64())
            .filter(|i| *i <= 63)
            .unwrap_or(0) as u32;
        let primary = video_src.or(audio_src);
        let result = match (video_src, audio_src) {
            (Some(video_id), Some(audio_id)) if video_id == audio_id => self.media(
                video_id,
                if a_index == 1 {
                    Stream::Default
                } else {
                    Stream::VideoAudio(a_index)
                },
                Kind::Video,
            ),
            (Some(video_id), _) => self.media(
                video_id,
                if kind == "IMFile" {
                    Stream::Default
                } else {
                    Stream::Video
                },
                if kind == "IMFile" { Kind::Image } else { Kind::Video },
            ),
            (None, Some(audio_id)) => self.media(audio_id, Stream::Audio(a_index), Kind::Audio),
            _ => None,
        };
        if let Some(id) = result {
            let media = self
                .project
                .media
                .iter()
                .find(|item| item.id == id)
                .unwrap();
            let still = matches!(media.kind, Kind::Image | Kind::Object | Kind::Cursor);
            let speed = if still {
                1.0
            } else {
                if !(MIN_SPEED..=MAX_SPEED).contains(&camtasia_speed) {
                    self.warnings.insert(format!("Clip speeds outside {MIN_SPEED}× to {MAX_SPEED}× were limited."));
                }
                camtasia_speed.clamp(MIN_SPEED, MAX_SPEED)
            };
            let source_in = if still { 0 } else { frames(source_start + (start - start_raw) * speed) };
            let length = if still {
                requested
            } else {
                requested.min((f64::from(media.frames.saturating_sub(source_in)) / speed).floor() as u32)
            };
            // Crop is in the source's pixels as Camtasia recorded them in the source bin.
            let size = video_src
                .and_then(|id| self.sources.get(&id))
                .and_then(|source| {
                    let rect = source["rect"].as_array()?;
                    Some((number(rect.get(2)?)?, number(rect.get(3)?)?))
                })
                .filter(|(w, h)| *w > 0.0 && *h > 0.0)
                .unwrap_or((f64::from(media.width.max(1)), f64::from(media.height.max(1))));
            let (crop, rotation) = video.map_or((None, 0.0), |part| framing(part, size, &mut self.warnings));
            let gain = audio
                .and_then(|node| number(&node["attributes"]["gain"]))
                .unwrap_or(1.0);
            let volume = (gain * 100.0).round().clamp(0.0, 100.0) as u16;
            if gain > 1.0 {
                self.warnings
                    .insert("Clip gain above 100% was limited.".into());
            }
            if length == 0 {
                return;
            }
            let transform = video.and_then(|part| transform(part, self.rate, &mut self.warnings));
            let clip_id = format!("clip-{}", self.project.clips.len());
            if let Some(video) = video {
                let properties = &video["parameters"];
                let scale = parameter(&properties["cursorScale"]).map(|value| value.clamp(0.25, 4.0));
                let hidden = parameter(&properties["cursorOpacity"]).is_some_and(|value| value <= 0.0);
                if scale.is_some() || hidden {
                    self.cursor_styles.insert(clip_id.clone(), CursorFx { scale, hidden, ..Default::default() });
                }
            }
            self.project.clips.push(Clip {
                id: clip_id,
                media_id: id,
                track: track as u32,
                start: start_frame,
                source_in,
                length,
                volume,
                transform,
                transform_offset: start - start_raw,
                fade_in: 0,
                fade_out: 0,
                crop,
                rotation,
                audio_effects: None,
                transition: None,
transition_out: None,
                morph: None,
                stream: None,
                speed: ((speed - 1.0).abs() > 1e-9).then_some(speed),
                cursor_fx: None,
                mask: None,
            });
        }
        if video_src.is_some() && audio_src.is_some() && primary != audio_src {
            self.warnings.insert(
                "A UnifiedMedia clip references a separate audio asset; the video was preserved."
                    .into(),
            );
        }
    }

    fn tracks(
        &mut self,
        tracks: &[Value],
        attributes: &[Value],
        base: f64,
        bound: (f64, f64),
        depth: usize,
    ) -> Result<(), String> {
        if depth > 8 {
            return Err("Too many nested Camtasia groups.".into());
        }
        for (index, track) in tracks.iter().enumerate().rev() {
            let attr = attributes.get(index);
            let audio_off = attr.is_some_and(|a| a["audioMuted"] == true);
            let picture_off = attr.is_some_and(|a| a["videoHidden"] == true);
            let mode = match (picture_off, audio_off) {
                (false, false) => TrackMode::Active,
                (false, true) => TrackMode::MuteAudio,
                (true, false) => TrackMode::MuteVideo,
                (true, true) => TrackMode::Off,
            };
            let slot = self.project.muted.len();
            self.project.muted.push(mode == TrackMode::Off);
            self.project.track_modes.push(mode);
            for clip in list(&track["medias"]) {
                if clip["_type"] == "Group" {
                    let start = base + seconds(&clip["start"], self.rate);
                    let end = start + seconds(&clip["duration"], self.rate);
                    self.tracks(
                        list(&clip["tracks"]),
                        &[],
                        start - seconds(&clip["mediaStart"], self.rate),
                        (start.max(bound.0), end.min(bound.1)),
                        depth + 1,
                    )?;
                    self.warnings
                        .insert("Camtasia groups were expanded onto editable tracks.".into());
                } else {
                    self.clip(clip, slot, base, bound);
                }
            }
        }
        Ok(())
    }
}

fn annotation_graphic(def: &Value) -> Option<Graphic> {
    let text: String = def["text"].as_str()?.chars().scan(500_usize, |left, ch| {
        *left = left.checked_sub(ch.len_utf16())?;
        Some(ch)
    }).collect();
    if text.trim().is_empty() { return None; }
    let width = parameter(&def["width"]).unwrap_or(640.0).round().clamp(1.0, 1920.0) as u32;
    let height = parameter(&def["height"]).unwrap_or(180.0).round().clamp(1.0, 1920.0) as u32;
    let attributes = list(&def["textAttributes"]["keyframes"]);
    let styles = attributes.first().map_or(&[][..], |frame| list(&frame["value"]));
    let style = |name| styles.iter().find(|style| style["name"] == name).map(|style| &style["value"]);
    let channel = |object: &Value, key: &str, fallback: f64| {
        (parameter(&object[key]).unwrap_or(fallback).clamp(0.0, 1.0) * 255.0).round() as u8
    };
    let color = style("fgColor").and_then(Value::as_str).and_then(|value| {
        let values = value.strip_prefix('(')?.strip_suffix(')')?.split(',')
            .map(|channel| channel.trim().parse::<u8>()).collect::<Result<Vec<_>, _>>().ok()?;
        let [r, g, b, _] = values.as_slice() else { return None };
        Some(format!("#{r:02x}{g:02x}{b:02x}"))
    }).unwrap_or_else(|| {
        let font = &def["font"];
        format!("#{:02x}{:02x}{:02x}", channel(font, "color-red", 1.0),
            channel(font, "color-green", 1.0), channel(font, "color-blue", 1.0))
    });
    let font = style("fontSize").and_then(number).or_else(|| parameter(&def["font"]["size"]))
        .unwrap_or(40.0).round().clamp(1.0, 512.0) as u16;
    let alpha = channel(def, "fill-color-opacity", 0.0);
    let background = (alpha != 0).then(|| format!("#{:02x}{:02x}{:02x}{alpha:02x}",
        channel(def, "fill-color-red", 0.0), channel(def, "fill-color-green", 0.0), channel(def, "fill-color-blue", 0.0)));
    Some(Graphic::imported_text(text, color, font, def["horizontal-alignment"].as_str().unwrap_or("center"),
        [width, height], background, def["shape"].as_str().is_some_and(|shape| shape.contains("bubble"))))
}

fn read(
    path: &Path,
    resolve: impl FnMut(&Path, Stream) -> Result<Media, String>,
) -> Result<Imported, String> {
    let path = if path.is_dir() {
        let mut candidates = fs::read_dir(path)
            .map_err(error)?
            .filter_map(Result::ok)
            .map(|item| item.path())
            .filter(|item| {
                item.is_file()
                    && item
                        .extension()
                        .is_some_and(|ext| ext.eq_ignore_ascii_case("tscproj"))
                    && !item
                        .file_name()
                        .is_some_and(|name| name.to_string_lossy().starts_with('~'))
            })
            .collect::<Vec<_>>();
        if candidates.len() != 1 {
            return Err("Choose a single Camtasia .tscproj file.".into());
        }
        candidates.pop().unwrap()
    } else {
        path.to_path_buf()
    };
    if fs::metadata(&path).map_err(error)?.len() > MAX_FILE {
        return Err("Camtasia project is too large.".into());
    }
    let data = fs::read(&path).map_err(error)?;
    let value: Value = serde_json::from_slice(data.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&data))
        .map_err(error)?;
    let rate = number(&value["editRate"])
        .filter(|rate| (1.0..=2_000_000_000.0).contains(rate))
        .ok_or("Invalid Camtasia edit rate.")?;
    let scenes = list(&value["timeline"]["sceneTrack"]["scenes"]);
    if scenes.len() != 1 {
        return Err("This import supports a single Camtasia timeline scene.".into());
    }
    let width = number(&value["width"])
        .unwrap_or(1920.0)
        .round()
        .clamp(16.0, 7680.0) as u32;
    let height = number(&value["height"])
        .unwrap_or(1080.0)
        .round()
        .clamp(16.0, 7680.0) as u32;
    let mut reader = Reader {
        rate,
        folder: path.parent().ok_or("No Camtasia project folder.")?,
        resolve,
        sources: list(&value["sourceBin"])
            .iter()
            .filter_map(|s| Some((s["id"].as_u64()?, s)))
            .collect(),
        media: HashMap::new(),
        warnings: BTreeSet::new(),
        annotations: Vec::new(),
        trec_sources: HashMap::new(),
        cursor_styles: HashMap::new(),
        project: Project {
            version: 1,
            title: value["title"]
                .as_str()
                .unwrap_or("")
                .chars()
                .take(120)
                .collect(),
            size: "1080".into(),
            canvas: Some([width & !1, height & !1]),
            muted: Vec::new(),
            track_modes: Vec::new(),
            track_names: Vec::new(),
            media: Vec::new(),
            clips: Vec::new(),
        },
    };
    reader.tracks(
        list(&scenes[0]["csml"]["tracks"]),
        list(&value["timeline"]["trackAttributes"]),
        0.0,
        (0.0, 86_400.0),
        0,
    )?;
    if reader.project.muted.is_empty() {
        reader.project.muted.push(false);
    }
    reader.project.validate()?;
    Ok(Imported {
        project: reader.project,
        warnings: reader.warnings.into_iter().collect(),
        annotations: reader.annotations,
        trec_sources: reader.trec_sources,
        cursor_styles: reader.cursor_styles,
    })
}

pub fn import(app: &AppHandle, path: &Path) -> Result<Imported, String> {
    let mut imported = read(path, |path, stream| native_source(app, path, stream))?;
    let shifts = add_trec_cursors(app, &mut imported.project, &imported.trec_sources, &imported.cursor_styles, &mut imported.warnings);
    for annotation in &mut imported.annotations {
        annotation.track += shifts.iter().filter(|track| **track <= annotation.track).count();
    }
    imported.project.validate()?;
    Ok(imported)
}

fn trec(path: &Path) -> bool {
    path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("trec"))
}

fn trec_media(app: &AppHandle, input: &Path, video: &Media) -> Result<Media, String> {
    let events = crate::trec_cursor::read(input)?;
    let folder = app.path().app_data_dir().map_err(error)?.join("camtasia-media");
    let mut file = tempfile::Builder::new().prefix("Cursor-").suffix(".jsonl").tempfile_in(folder).map_err(error)?;
    {
        let mut output = std::io::BufWriter::new(file.as_file_mut());
        writeln!(output, r#"{{"version":1,"units":"normalized"}}"#).map_err(error)?;
        for event in events {
            serde_json::to_writer(&mut output, &event).map_err(error)?;
            output.write_all(b"\n").map_err(error)?;
        }
        output.flush().map_err(error)?;
    }
    let mut media = Media { id: format!("cursor-{}", video.id), name: format!("{} · Cursor", video.name),
        path: file.path().to_path_buf(), kind: Kind::Cursor, frames: video.frames, audio: false, alpha: false,
        width: 32, height: 32, thumbnail: None, waveform: None, object_png: None, graphic: None,
        cursor_events: None, group: None, missing: false, camtasia_stream: None };
    render::load_cursor(&mut media)?;
    crate::asset(app, file.path())?;
    file.keep().map_err(error)?;
    Ok(media)
}

fn add_trec_cursors(app: &AppHandle, project: &mut Project, sources: &HashMap<String, PathBuf>,
    styles: &HashMap<String, CursorFx>, warnings: &mut Vec<String>) -> Vec<usize> {
    let mut by_track = std::collections::BTreeMap::<usize, Vec<Clip>>::new();
    let mut loaded = HashMap::new();
    let mut skipped = false;
    let mut cursor_count = 0;
    let Some(dimensions) = project.dimensions() else { return Vec::new() };
    let original_count = project.clips.len();
    for clip in &project.clips {
        let Some(path) = sources.get(&clip.media_id) else { continue };
        let video = project.media.iter().find(|media| media.id == clip.media_id).unwrap();
        if (video.width, video.height) != dimensions || clip.transform.is_some() || clip.crop.is_some()
            || clip.rotation != 0.0 || clip.speed() != 1.0 || clip.stream.is_some()
            || original_count + cursor_count >= 2000 || project.media.len() + loaded.len() >= 2000
        {
            skipped = true;
            continue;
        }
        let media = loaded.entry(video.id.clone()).or_insert_with(|| match trec_media(app, path, video) {
            Ok(media) => Some(media),
            Err(reason) => { warnings.push(format!("{}: {reason}", video.name)); None }
        });
        if let Some(media) = media {
            let mut cursor = clip.clone();
            cursor.id = format!("cursor-{}", clip.id);
            cursor.media_id.clone_from(&media.id);
            cursor.cursor_fx = styles.get(&clip.id).copied();
            cursor.volume = 100;
            cursor.audio_effects = None;
            cursor.transition = None;
            cursor.transition_out = None;
            cursor.fade_in = 0;
            cursor.fade_out = 0;
            cursor.morph = None;
            by_track.entry(clip.track as usize).or_default().push(cursor);
            cursor_count += 1;
        }
    }
    if skipped {
        warnings.push("Some TREC clips could not receive a cursor overlay in their current framing or speed.".into());
    }
    if cursor_count != 0 {
        warnings.push("TREC cursor positions use the CapStudio arrow. Original cursor shapes and clicks were not restored.".into());
    }
    project.media.extend(loaded.into_values().flatten());
    let shifts: Vec<_> = by_track.keys().copied().collect();
    for (offset, (track, mut cursors)) in by_track.into_iter().enumerate() {
        let at = track + offset;
        let mode = project.track_mode(at);
        if project.track_modes.is_empty() {
            project.track_modes = (0..project.muted.len()).map(|track| project.track_mode(track)).collect();
        }
        project.track_modes.insert(at, mode);
        project.muted.insert(at, mode == TrackMode::Off);
        if at < project.track_names.len() {
            project.track_names.insert(at, "Cursor".into());
        }
        for clip in &mut project.clips {
            if clip.track as usize >= at { clip.track += 1; }
        }
        for clip in &mut cursors { clip.track = at as u32; }
        project.clips.extend(cursors);
    }
    shifts
}

fn index_media(folder: &Path) -> Result<HashMap<String, Option<PathBuf>>, String> {
    let mut files = HashMap::new();
    let mut folders = vec![folder.to_path_buf()];
    let mut visited = 0;
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(&folder).map_err(error)? {
            let entry = entry.map_err(error)?;
            visited += 1;
            if visited > 50_000 {
                return Err("Choose a media folder with fewer than 50,000 entries.".into());
            }
            let kind = entry.file_type().map_err(error)?;
            if kind.is_dir() {
                folders.push(entry.path());
            } else if kind.is_file() {
                files.entry(entry.file_name().to_string_lossy().to_lowercase())
                    .and_modify(|path| *path = None)
                    .or_insert_with(|| Some(entry.path()));
            }
        }
    }
    Ok(files)
}

#[derive(Serialize)]
pub struct Relinked {
    project: Project,
    count: usize,
    warnings: Vec<String>,
    #[serde(skip)]
    trec_sources: HashMap<String, PathBuf>,
}

fn relink_with(folder: &Path, mut project: Project,
    mut resolve: impl FnMut(&Path, Stream) -> Result<Media, String>) -> Result<Relinked, String> {
    let files = index_media(folder)?;
    let mut warnings = Vec::new();
    let mut count = 0;
    let mut trec_sources = HashMap::new();
    for old in &mut project.media {
        let Some(stream) = old.camtasia_stream else { continue };
        let replacement: Result<Media, String> = (|| {
            let file = files.get(&old.name.to_lowercase())
                .ok_or("File missing")?
                .as_ref().ok_or("More than one matching file; select its containing folder")?;
            let file = local_path(file)?;
            if !file.starts_with(folder) {
                return Err("File points outside the selected media folder".into());
            }
            let mut media = resolve(&file, stream)?;
            if media.kind != old.kind || project.clips.iter().filter(|clip| clip.media_id == old.id).any(|clip| {
                (!matches!(media.kind, Kind::Image) && clip.source_in + clip.source_span(clip.length) > media.frames)
                    || (clip.stream.is_some() && !media.audio)
            }) {
                return Err("File does not match the original media type or clip duration".into());
            }
            media.id.clone_from(&old.id);
            if media.kind == Kind::Video && trec(&file) { trec_sources.insert(media.id.clone(), file); }
            Ok(media)
        })();
        match replacement {
            Ok(media) => { *old = media; count += 1; }
            Err(reason) => warnings.push(format!("{}: {reason}", old.name)),
        }
    }
    project.validate()?;
    Ok(Relinked { project, count, warnings, trec_sources })
}

pub fn relink(app: &AppHandle, folder: &Path, project: Project) -> Result<Relinked, String> {
    let mut result = relink_with(folder, project, |path, stream| native_source(app, path, stream))?;
    add_trec_cursors(app, &mut result.project, &result.trec_sources, &HashMap::new(), &mut result.warnings);
    result.project.validate()?;
    Ok(result)
}

fn keyframes(curve: &Curve, sign: f64, offset: f64) -> Value {
    if curve.steps.is_empty() {
        return json!(curve.initial * sign);
    }
    let mut initial = curve.initial;
    let mut steps = Vec::new();
    for step in &curve.steps {
        if step.end <= offset {
            initial = step.value;
            continue;
        }
        let start = (step.start - offset).max(0.0);
        let end = (step.end - offset).max(start);
        if step.start < offset && step.end > step.start {
            initial += (step.value - initial) * (offset - step.start) / (step.end - step.start);
        }
        steps.push(json!({"time": ticks(start), "endTime": ticks(end), "duration": ticks(end-start), "value": step.value * sign}));
    }
    json!({"type": "double", "defaultValue": initial * sign, "interp": "linr", "keyframes": steps})
}

fn attributes() -> Value {
    json!({"ident": "", "audioMuted": false, "videoHidden": false, "magnetic": false, "matte": 0, "solo": false,
        "metadata":{"IsLocked":"False","trackHeight":"78"}})
}

fn parameters(clip: &Clip, media: &Media) -> Value {
    let mut params = match &clip.transform {
        Some(t) => {
            let offset = clip.transform_offset;
            json!({
                "translation0": keyframes(&t.x, 1.0, offset), "translation1": keyframes(&t.y, -1.0, offset),
                "scale0": keyframes(&t.sx, 1.0, offset), "scale1": keyframes(&t.sy, 1.0, offset)
            })
        }
        None => json!({}),
    };
    if let Some(crop) = clip.crop {
        let [left, top, right, bottom] = crop.fractions();
        let (w, h) = (f64::from(media.width), f64::from(media.height));
        for (key, value) in ["geometryCrop0", "geometryCrop1", "geometryCrop2", "geometryCrop3"].iter().zip([left * w, top * h, right * w, bottom * h]) {
            params[*key] = json!(value);
        }
    }
    if clip.rotation != 0.0 {
        params["rotation2"] = json!(-clip.rotation.to_radians());
    }
    params
}

fn source_track(media: &Media, kind: i64) -> Value {
    let (edit_rate, sample_rate, width, height, channels) = if kind == 2 {
        (48_000, 48_000, 0, 0, 2)
    } else {
        (30_000, 30, media.width, media.height, 0)
    };
    json!({"range": [0, i64::from(media.frames)*edit_rate/30], "type": kind,
        "editRate": edit_rate, "trackRect": [0, 0, width, height], "sampleRate": sample_rate,
        "bitDepth": 24, "numChannels": channels, "integratedLUFS": 100.0,
        "peakLevel": -1.0, "metaData": ""})
}

fn document(project: &Project, paths: &[String]) -> Result<Value, String> {
    project.validate()?;
    let (width, height) = project.dimensions().ok_or("Invalid canvas size.")?;
    let mut sources = Vec::new();
    let mut media_index = HashMap::new();
    for (index, (media, path)) in project.media.iter().zip(paths).enumerate() {
        let id = index + 1;
        let mut tracks = Vec::new();
        if media.kind != Kind::Audio {
            let kind = if matches!(media.kind, Kind::Image | Kind::Object | Kind::Cursor) {
                1
            } else {
                0
            };
            tracks.push(source_track(media, kind));
        }
        if media.audio || media.kind == Kind::Audio {
            tracks.push(source_track(media, 2));
        }
        media_index.insert(&media.id, (id, media));
        sources.push(
            json!({"id": id, "src": path, "rect": [0,0,media.width,media.height],
            "lastMod": "", "loudnessNormalization": false, "sourceTracks": tracks}),
        );
    }
    let mut id = project.media.len() + 2;
    let mut tracks: Vec<Vec<Value>> = vec![Vec::new(); project.muted.len()];
    for clip in &project.clips {
        let (src, media) = media_index[&clip.media_id];
        // Zoom and blur regions have no Camtasia clip equivalent here.
        if media.graphic.as_ref().and_then(render::Graphic::region).is_some() {
            continue;
        }
        let start = ticks(f64::from(clip.start) / f64::from(FPS));
        let duration = ticks(f64::from(clip.length) / f64::from(FPS));
        let media_duration = ticks(f64::from(clip.source_span(clip.length)) / f64::from(FPS));
        let speed_scalar = scalar_text(clip.speed());
        let source_in = if media.kind == Kind::Cursor {
            0
        } else {
            ticks(f64::from(clip.source_in) / f64::from(FPS))
        };
        let gain = f64::from(clip.volume) / 100.0;
        let common = |id, node: &str, index, attrs, params| {
            json!({
                "id": id, "_type": node, "src": src, "trackNumber": index, "attributes": attrs, "parameters": params,
                "start": start, "duration": duration, "mediaStart": source_in, "mediaDuration": media_duration,
                "scalar": speed_scalar, "effects": [], "animationTracks": {}
            })
        };
        let audio = |i, index| {
            let mut node = common(
                i,
                "AMFile",
                index,
                json!({"ident":"","gain":gain,"mixToMono":false,
                "loudnessNormalization":false,"sourceFileOffset":0}),
                json!({}),
            );
            node["channelNumber"] = json!(0);
            node
        };
        let params = if media.kind == Kind::Cursor {
            let events = render::read_cursor(&media.path)?;
            let begin = u64::from(clip.source_in) * 1_000_000_000 / u64::from(FPS);
            let finish = begin + u64::from(clip.length) * 1_000_000_000 / u64::from(FPS);
            let initial = events.partition_point(|event| event.ns <= begin);
            let curve = |horizontal: bool| {
                let dimension = f64::from(if horizontal { width } else { height });
                let coordinate = |event: Option<&render::CursorEvent>| {
                    if let Some(event) = event.filter(|event| event.visible) {
                        if horizontal {
                            (event.x - 0.5) * dimension + 14.0
                        } else {
                            (0.5 - event.y) * dimension - 15.0
                        }
                    } else if horizontal {
                        -dimension - 32.0
                    } else {
                        0.0
                    }
                };
                let mut keys = Vec::new();
                for event in events[initial..]
                    .iter()
                    .take_while(|event| event.ns < finish)
                {
                    let time = ticks((event.ns - begin) as f64 / 1e9);
                    keys.push(json!({"time":time, "endTime":time, "duration":0, "value":coordinate(Some(event))}));
                }
                json!({"type":"double", "defaultValue":coordinate(initial.checked_sub(1).map(|i| &events[i])),
                    "interp":"linr", "keyframes":keys})
            };
            json!({"translation0":curve(true), "translation1":curve(false), "scale0":1.0, "scale1":1.0})
        } else {
            parameters(clip, media)
        };
        let value = match clip.kind(media) {
            Kind::Audio => audio(id, if media.kind == Kind::Video { 1 } else { 0 }),
            Kind::Image | Kind::Object | Kind::Cursor => {
                common(id, "IMFile", 0, json!({"ident":""}), params.clone())
            }
            Kind::Video if clip.has_audio(media) => {
                let v = common(id + 1, "VMFile", 0, json!({"ident":""}), params.clone());
                let a = audio(id + 2, 1);
                json!({"id":id,"_type":"UnifiedMedia","video":v,"audio":a,"start":start,"duration":duration,
                    "mediaStart":source_in,"mediaDuration":media_duration,"scalar":speed_scalar,"effects":[],"metadata":{}})
            }
            Kind::Video => common(id, "VMFile", 0, json!({"ident":""}), params.clone()),
        };
        id += 3;
        tracks[project.muted.len() - 1 - clip.track as usize].push(value);
    }
    let tracks: Vec<_> = tracks
        .into_iter()
        .enumerate()
        .map(|(i, medias)| json!({"trackIndex": i, "medias": medias, "parameters": {}}))
        .collect();
    let track_options: Vec<_> = (0..project.muted.len())
        .rev()
        .map(|index| {
            let mode = project.track_mode(index);
            let mut attr = attributes();
            attr["audioMuted"] = json!(!mode.plays_audio());
            attr["videoHidden"] = json!(!mode.shows_video());
            attr
        })
        .collect();
    let duration = project
        .clips
        .iter()
        .map(|clip| clip.start + clip.length)
        .max()
        .unwrap_or(0)
        / FPS;
    Ok(json!({
        "title": project.title, "description":"", "author":"", "targetLoudness":-18.0,
        "shouldApplyLoudnessNormalization":false, "videoFormatFrameRate":30, "audioFormatSampleRate":48000,
        "allowSubFrameEditing":false, "width":width, "height":height, "version":"10.0", "editRate":EDIT_RATE,
        "authoringClientName":{"name":"Camtasia","version":"2026.2.4","platform":"Windows"},
        "metadata":{"IsStandalone": true,"Title":project.title,
            "projectDuration":format!("{:02}:{:02}", duration/60, duration%60)}, "sourceBin":sources,
        "timeline":{"id":project.media.len()+1,"sceneTrack":{"scenes":[{"csml":{"tracks":tracks}}]},
            "trackAttributes":track_options,"gain":1.0,"legacyAttenuateAudioMix":false,"backgroundColor":[0,0,0,255],"parameters":{},
            "captionAttributes":{"enabled":true,"fontName":"Arial","fontSize":32,"backgroundColor":[0,0,0,204],
            "foregroundColor":[255,255,255,255],"lang":"en","alignment":0,"defaultFontSize":true,"opacity":0.5,
            "backgroundEnabled":true,"backgroundOnlyAroundText":true}}
    }))
}

pub fn export(app: &AppHandle, project: &Project, path: &Path) -> Result<(), String> {
    project.validate()?;
    let parent = local_path(path.parent().ok_or("Choose a project output folder.")?)?;
    let path = parent.join(path.file_name().ok_or("Choose a project filename.")?);
    if path
        .extension()
        .is_none_or(|ext| !ext.eq_ignore_ascii_case("tscproj"))
    {
        return Err("Choose a .tscproj filename.".into());
    }
    let assets = tempfile::Builder::new()
        .prefix("CapStudio Media-")
        .tempdir_in(&parent)
        .map_err(error)?;
    let assets_name = assets.path().file_name().unwrap().to_string_lossy();
    let mut paths = Vec::new();
    for (index, media) in project.media.iter().enumerate() {
        let name = if matches!(media.kind, Kind::Object | Kind::Cursor) {
            let name = format!("Object-{}.png", index + 1);
            let bytes = if media.kind == Kind::Cursor {
                let source = local_path(&media.path)?;
                if !app.asset_protocol_scope().is_allowed(&source) {
                    return Err("Reopen the recording to authorize its cursor track.".into());
                }
                render::CURSOR_PNG.to_vec()
            } else {
                media.object_bytes()?
            };
            fs::write(assets.path().join(&name), bytes).map_err(error)?;
            name
        } else {
            let source =
                local_path(&media.path).map_err(|_| format!("Missing media: {}", media.name))?;
            if !app.asset_protocol_scope().is_allowed(&source) {
                return Err(format!("Reopen the project to authorize {}.", media.name));
            }
            let file = source
                .file_name()
                .ok_or("Unknown media filename.")?
                .to_string_lossy();
            let name = format!("{}-{}", index + 1, file);
            fs::copy(&source, assets.path().join(&name)).map_err(error)?;
            name
        };
        paths.push(format!("{assets_name}/{name}"));
    }
    let mut temp = tempfile::NamedTempFile::new_in(&parent).map_err(error)?;
    serde_json::to_writer_pretty(&mut temp, &document(project, &paths)?).map_err(error)?;
    temp.write_all(b"\n").map_err(error)?;
    temp.as_file().sync_all().map_err(error)?;
    temp.persist(&path).map_err(error)?;
    let _ = assets.keep();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_cuts_keep_their_track_time_trim_and_can_find_nested_media() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("project.tscproj");
        let project = json!({
            "editRate": 30,
            "sourceBin": [{"id": 1, "src": "X:/Old Project/screen.mp4"}],
            "timeline": {"sceneTrack": {"scenes": [{"csml": {"tracks": [
                {"medias": [
                    {"_type": "VMFile", "src": 1, "start": 90, "duration": 60, "mediaStart": 30},
                    {"_type": "Callout", "start": 160, "duration": 10, "def": {
                        "text": "Editable title", "width": {"defaultValue": 180}, "height": 90,
                        "font": {"size": {"defaultValue": 42}}, "fill-color-opacity": 1
                    }}
                ]},
                {"medias": []}
            ]}}]}}
        });
        fs::write(&path, project.to_string()).unwrap();
        let imported = read(&path, |_, _| unreachable!()).unwrap();
        let [clip] = imported.project.clips.as_slice() else { panic!("missing clip disappeared") };
        assert_eq!((clip.track, clip.start, clip.source_in, clip.length), (1, 90, 30, 60));
        assert!(imported.project.media[0].missing);
        assert!(imported.project.media[0].camtasia_stream == Some(Stream::Video));
        let [annotation] = imported.annotations.as_slice() else { panic!("title disappeared") };
        let graphic = serde_json::to_value(&annotation.graphic).unwrap();
        assert_eq!((annotation.track, annotation.start, annotation.length), (1, 160, 10));
        assert_eq!(graphic["text"], "Editable title");
        assert_eq!(graphic["layout"]["size"], json!([180, 90]));
        let project = serde_json::from_str::<Project>(&serde_json::to_string(&imported.project).unwrap()).unwrap();
        project.validate().unwrap();
        let media = folder.path().join("moved");
        fs::create_dir(&media).unwrap();
        fs::write(media.join("Screen.mp4"), b"first").unwrap();
        assert_eq!(index_media(folder.path()).unwrap()["screen.mp4"], Some(media.join("Screen.mp4")));
        let root = local_path(folder.path()).unwrap();
        let replacement = relink_with(&root, project.clone(), |path, stream| {
            assert_eq!(path, local_path(&media.join("Screen.mp4")).unwrap());
            assert!(stream == Stream::Video);
            let mut source = project.media[0].clone();
            source.id = "new-source".into();
            source.path = path.to_path_buf();
            source.frames = 90;
            source.missing = false;
            source.camtasia_stream = None;
            Ok(source)
        }).unwrap();
        assert_eq!(replacement.count, 1);
        assert!(!replacement.project.media[0].missing);
        assert_eq!(replacement.project.media[0].id, project.media[0].id);
        let [clip] = replacement.project.clips.as_slice() else { panic!("relinked clip disappeared") };
        assert_eq!((clip.track, clip.start, clip.source_in, clip.length), (1, 90, 30, 60));
        fs::write(folder.path().join("screen.mp4"), b"duplicate").unwrap();
        assert_eq!(index_media(folder.path()).unwrap()["screen.mp4"], None);
        assert_eq!(relink_with(&root, project, |_, _| unreachable!()).unwrap().count, 0);
    }
    #[test]
    fn editable_project_round_trip_preserves_order_trim_and_animated_scale() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("media.mp4");
        fs::write(&file, b"synthetic").unwrap();
        let project = Project {
            version: 1,
            title: "Test".into(),
            size: "1080".into(),
            canvas: Some([1440, 1080]),
            muted: vec![false, true, false, false],
            track_modes: vec![TrackMode::MuteAudio, TrackMode::Off, TrackMode::MuteVideo, TrackMode::Active],
            track_names: Vec::new(),
            media: vec![Media {
                id: "m".into(),
                name: "Clip".into(),
                path: file,
                kind: Kind::Video,
                frames: 240,
                width: 1440,
                height: 1080,
                audio: true,
                missing: false,
                camtasia_stream: None,
                thumbnail: None,
                alpha: false,
                waveform: None,
                object_png: None,
                graphic: None,
                cursor_events: None,
                group: None,
            }],
            clips: vec![Clip {
                id: "c".into(),
                media_id: "m".into(),
                track: 3,
                start: 45,
                source_in: 30,
                length: 60,
                volume: 62,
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
                transform: Some(Transform {
                    x: channel(&json!(20), 0.0, 1.0, 1.0),
                    y: channel(&json!(-40), 0.0, 1.0, 1.0),
                    sx: Curve {
                        initial: 1.0,
                        steps: vec![Step {
                            start: 0.5,
                            end: 1.5,
                            value: 1.25,
                        }],
                    },
                    sy: channel(&json!(1), 1.0, 1.0, 1.0),
                }),
            }],
        };
        let path = dir.path().join("Test.tscproj");
        fs::write(
            &path,
            serde_json::to_vec(&document(&project, &["media.mp4".into()]).unwrap()).unwrap(),
        )
        .unwrap();
        let result = read(&path, |_, _| Ok(project.media[0].clone())).unwrap();
        assert!(result.warnings.is_empty());
        assert_eq!(result.project.muted, project.muted);
        assert_eq!(result.project.track_modes, project.track_modes);
        assert_eq!(result.project.canvas, project.canvas);
        let clip = &result.project.clips[0];
        assert_eq!(
            (
                clip.track,
                clip.start,
                clip.source_in,
                clip.length,
                clip.volume
            ),
            (3, 45, 30, 60, 62)
        );
        let transform = clip.transform.as_ref().unwrap();
        assert_eq!(transform.y.initial, -40.0);
        assert_eq!(transform.sx.steps[0].value, 1.25);
    }
    #[test]
    fn speed_crop_and_rotation_survive_round_trip() {
        assert_eq!(scalar(&json!("51/101")), 51.0 / 101.0);
        assert_eq!(scalar(&json!(1)), 1.0);
        assert_eq!(scalar(&json!("1/0")), 1.0);
        assert_eq!(scalar_text(2.0), json!("1/2"));
        assert_eq!(scalar_text(1.0), json!(1));
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("media.mp4");
        fs::write(&file, b"synthetic").unwrap();
        let project: Project = serde_json::from_value(json!({
            "version": 1, "title": "Speed", "size": "1080", "muted": [false],
            "media": [{"id": "m", "name": "Clip", "path": file, "kind": "video", "frames": 300, "audio": true, "width": 1920, "height": 1080}],
            "clips": [{"id": "c", "mediaId": "m", "track": 0, "start": 0, "sourceIn": 30, "length": 60, "volume": 100,
                "speed": 2.0, "rotation": 30.0, "crop": {"left": 1000, "top": 500, "right": 0, "bottom": 2000}}]
        })).unwrap();
        let document = document(&project, &["media.mp4".into()]).unwrap();
        let text = document.to_string();
        assert!(text.contains("\"scalar\":\"1/2\""), "{text}");
        assert!(text.contains("\"geometryCrop0\":192.0"), "{text}");
        let path = dir.path().join("Speed.tscproj");
        fs::write(&path, serde_json::to_vec(&document).unwrap()).unwrap();
        let result = read(&path, |_, _| Ok(project.media[0].clone())).unwrap();
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);
        let clip = &result.project.clips[0];
        assert_eq!((clip.source_in, clip.length, clip.speed), (30, 60, Some(2.0)));
        assert_eq!(clip.crop, project.clips[0].crop);
        assert!((clip.rotation - 30.0).abs() < 1e-3, "{}", clip.rotation);
    }
    #[test]
    fn optional_camtasia_fixtures() {
        let Some(paths) = std::env::var_os("CAPSTUDIO_TEST_CAMTASIA_PROJECTS") else {
            return;
        };
        for path in std::env::split_paths(&paths) {
            let mut trecs = BTreeSet::new();
            let imported = read(&path, |path, stream| {
                if trec(path) { trecs.insert(path.to_path_buf()); }
                let kind = if matches!(stream, Stream::Audio(_)) {
                    Kind::Audio
                } else {
                    render::kind(path).unwrap_or(Kind::Video)
                };
                let name = path.file_name().unwrap().to_string_lossy().into_owned();
                let id = {
                    use std::hash::{Hash, Hasher};
                    let mut hasher = std::collections::hash_map::DefaultHasher::new();
                    (path, stream).hash(&mut hasher);
                    format!("{:x}", hasher.finish())
                };
                let path = path.with_extension(match kind {
                    Kind::Audio => "wav",
                    Kind::Image => "png",
                    _ => "mp4",
                });
                Ok(Media {
                    id,
                    name,
                    path,
                    kind,
                    frames: MAX_FRAMES - 1,
                    width: 1920,
                    height: 1080,
                    audio: kind != Kind::Image,
                    missing: false,
                    camtasia_stream: None,
                    thumbnail: None,
                    alpha: false,
                    waveform: None,
                    object_png: None,
                    graphic: None,
                    cursor_events: None,
                    group: None,
                })
            })
            .unwrap();
            assert!(!imported.project.clips.is_empty());
            assert!(imported.project.muted.len() >= 4);
            eprintln!(
                "Camtasia fixture: {} editable clips ({} cropped, {} rotated, {} with speed), {} tracks, {} distinct warnings",
                imported.project.clips.len(),
                imported.project.clips.iter().filter(|clip| clip.crop.is_some()).count(),
                imported.project.clips.iter().filter(|clip| clip.rotation != 0.0).count(),
                imported.project.clips.iter().filter(|clip| clip.speed.is_some()).count(),
                imported.project.muted.len(),
                imported.warnings.len()
            );
            for warning in &imported.warnings {
                eprintln!("  warning: {warning}");
            }
            for file in trecs {
                let events = crate::trec_cursor::read(&file);
                if let Ok(events) = events {
                    assert!(events.windows(2).all(|pair| pair[0].ns < pair[1].ns));
                    eprintln!("  TREC: {} cursor positions, {} visible", events.len(),
                        events.iter().filter(|event| event.visible).count());
                } else {
                    eprintln!("  TREC: unrecognized cursor layout");
                }
            }
        }
        if let Some(folder) = std::env::var_os("CAPSTUDIO_TEST_EXPORT_DIR") {
            let folder = PathBuf::from(folder);
            let engine = PathBuf::from(std::env::var_os("CAPSTUDIO_TEST_FFMPEG_DIR").unwrap());
            let path = folder.join("source.mp4");
            let media_folder = folder.join("CapStudio QA media");
            fs::create_dir_all(&media_folder).unwrap();
            fs::copy(&path, media_folder.join("source.mp4")).unwrap();
            let media = render::probe(&engine.join("ffprobe"), &path, "video".into()).unwrap();
            let project = Project {
                version: 1,
                title: "CapStudio interchange QA".into(),
                size: "720".into(),
                canvas: None,
                muted: vec![false; 4],
                track_modes: Vec::new(),
                track_names: Vec::new(),
                media: vec![media],
                clips: vec![Clip {
                    id: "c".into(),
                    media_id: "video".into(),
                    track: 2,
                    start: 30,
                    source_in: 15,
                    length: 75,
                    volume: 80,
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
                }],
            };
            fs::write(
                folder.join("CapStudio QA verified.tscproj"),
                serde_json::to_vec_pretty(
                    &document(&project, &["CapStudio QA media/source.mp4".into()]).unwrap(),
                )
                .unwrap(),
            )
            .unwrap();
        }
    }
}
