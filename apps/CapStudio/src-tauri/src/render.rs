use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde::{Deserialize, Serialize};

use crate::transitions;
pub use crate::transitions::Transition;
use std::{
    path::{Path, PathBuf},
    process::{Command, Output},
};

pub const FPS: u32 = 30;
pub const MAX_FRAMES: u32 = 24 * 60 * 60 * FPS;
pub const VIDEO: &[&str] = &["mp4", "mov", "m4v", "webm", "mkv", "avi", "mpeg", "mpg"];
pub const IMAGE: &[&str] = &["jpg", "jpeg", "png", "webp", "bmp"];
pub const AUDIO: &[&str] = &["wav", "mp3", "m4a", "aac", "flac", "ogg"];

#[derive(Clone, Copy, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Video,
    Image,
    Audio,
    Object,
    Cursor,
}

impl Kind {
    fn still(self) -> bool {
        matches!(self, Self::Image | Self::Object | Self::Cursor)
    }
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Media {
    pub id: String,
    pub name: String,
    pub path: PathBuf,
    pub kind: Kind,
    pub frames: u32,
    pub audio: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub alpha: bool,
    pub width: u32,
    pub height: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thumbnail: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub waveform: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub object_png: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub graphic: Option<Graphic>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor_events: Option<Vec<CursorEvent>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<MediaGroup>,
    #[serde(default)]
    pub missing: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub camtasia_stream: Option<crate::camtasia::Stream>,
}

/// Membership in a recording archive: members share `id` and keep their recorded sync offset and track order.
#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaGroup {
    pub id: String,
    pub name: String,
    pub archive: PathBuf,
    pub offset: u32,
    pub order: u32,
}

#[derive(Clone, Deserialize, Serialize)]
pub struct Graphic {
    color: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    layout: Option<TextLayout>,
    #[serde(flatten)]
    content: GraphicContent,
}

#[derive(Clone, Deserialize, Serialize)]
struct TextLayout {
    size: [u32; 2],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    background: Option<String>,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "lowercase",
    rename_all_fields = "camelCase"
)]
enum GraphicContent {
    Rectangle,
    Ellipse,
    Triangle,
    Arrow,
    /// Regions: the object's frame marks a canvas area to zoom into or blur; nothing is drawn.
    Zoom,
    Blur,
    Text {
        text: String,
        font_size: u16,
        #[serde(rename = "align")]
        alignment: TextAlignment,
    },
    Callout {
        text: String,
        font_size: u16,
        #[serde(rename = "align")]
        alignment: TextAlignment,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tail_x: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tail_y: Option<f64>,
    },
}

#[derive(Clone, Copy, PartialEq)]
pub enum Region {
    Zoom,
    Blur,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum TextAlignment {
    Left,
    Center,
    Right,
}

impl Graphic {
    pub(crate) fn imported_text(text: String, color: String, font_size: u16, align: &str,
        size: [u32; 2], background: Option<String>, bubble: bool) -> Self {
        let alignment = match align {
            "left" => TextAlignment::Left,
            "right" => TextAlignment::Right,
            _ => TextAlignment::Center,
        };
        let content = if bubble { GraphicContent::Callout { text, font_size, alignment, tail_x: None, tail_y: None } }
            else { GraphicContent::Text { text, font_size, alignment } };
        Self { color, layout: Some(TextLayout { size, background }), content }
    }

    pub fn region(&self) -> Option<Region> {
        match self.content {
            GraphicContent::Zoom => Some(Region::Zoom),
            GraphicContent::Blur => Some(Region::Blur),
            _ => None,
        }
    }

    fn valid(&self) -> bool {
        let hex = |color: &str, len| color.len() == len && color.starts_with('#')
            && color.as_bytes()[1..].iter().all(u8::is_ascii_hexdigit);
        hex(&self.color, 7)
            && self.layout.as_ref().is_none_or(|layout| {
                matches!(self.content, GraphicContent::Text { .. } | GraphicContent::Callout { .. })
                    && layout.size.iter().all(|dimension| (1..=1920).contains(dimension))
                    && layout.background.as_ref().is_none_or(|color| hex(color, 9))
            })
            && match &self.content {
                GraphicContent::Text {
                    text, font_size, ..
                }
                | GraphicContent::Callout {
                    text, font_size, ..
                } => {
                    !text.trim().is_empty()
                        && text.encode_utf16().count() <= 500
                        && (if self.layout.is_some() { 1..=512 } else { 18..=108 }).contains(font_size)
                }
                _ => true,
            }
    }
}

#[derive(Clone, Deserialize, Serialize)]
pub struct CursorEvent {
    pub ns: u64,
    pub x: f64,
    pub y: f64,
    pub visible: bool,
    pub buttons: u32,
}

pub const CURSOR_PNG: &[u8] = include_bytes!("cursor-arrow.png");

pub fn read_cursor(path: &Path) -> Result<Vec<CursorEvent>, String> {
    use std::io::{BufRead, BufReader};
    let file = std::fs::File::open(path).map_err(crate::error)?;
    if file.metadata().map_err(crate::error)?.len() > 24_000_000 {
        return Err("The cursor track is too large to load.".into());
    }
    let mut lines = BufReader::new(file).lines();
    let header: serde_json::Value = serde_json::from_str(
        &lines
            .next()
            .ok_or("Empty cursor track.")?
            .map_err(crate::error)?,
    )
    .map_err(crate::error)?;
    if header["version"] != 1 || header["units"] != "normalized" {
        return Err("Unsupported cursor track format.".into());
    }
    let mut data: Vec<CursorEvent> = Vec::new();
    for line in lines {
        let event: CursorEvent =
            serde_json::from_str(&line.map_err(crate::error)?).map_err(crate::error)?;
        if event.ns > 86_400_000_000_000
            || !(0.0..=1.0).contains(&event.x)
            || !(0.0..=1.0).contains(&event.y)
            || event.buttons > 7
            || data.last().is_some_and(|prev| prev.ns > event.ns)
        {
            return Err("Invalid cursor event.".into());
        }
        if let Some(prev) = data.last_mut()
            && prev.ns / (1_000_000_000 / 30) == event.ns / (1_000_000_000 / 30)
        {
            *prev = event;
        } else {
            data.push(event);
        }
    }
    Ok(data)
}

pub fn load_cursor(media: &mut Media) -> Result<(), String> {
    media.cursor_events = Some(read_cursor(&media.path)?);
    media.object_png = Some(STANDARD.encode(CURSOR_PNG));
    Ok(())
}

impl Media {
    pub(crate) fn object_bytes(&self) -> Result<Vec<u8>, String> {
        let png = self.object_png.as_deref().ok_or("Missing object image.")?;
        if png.len() > 1_000_000 {
            return Err("Object image is too large.".into());
        }
        let bytes = STANDARD
            .decode(png)
            .map_err(|_| "Invalid object image encoding.")?;
        if !bytes.starts_with(b"\x89PNG\r\n\x1a\n\x00\x00\x00\x0dIHDR") || bytes.len() < 33 {
            return Err("Invalid object PNG image.".into());
        }
        let width = u32::from_be_bytes(bytes[16..20].try_into().unwrap());
        let height = u32::from_be_bytes(bytes[20..24].try_into().unwrap());
        if (width, height) != (self.width, self.height)
            || !(1..=1920).contains(&width)
            || !(1..=1920).contains(&height)
        {
            return Err("Invalid object image dimensions.".into());
        }
        Ok(bytes)
    }
}

#[derive(Clone, Deserialize, Serialize)]
pub struct Curve {
    pub initial: f64,
    pub steps: Vec<Step>,
}

#[derive(Clone, Deserialize, Serialize)]
pub struct Step {
    pub start: f64,
    pub end: f64,
    pub value: f64,
}

impl Curve {
    fn valid(&self, min: f64, max: f64) -> bool {
        self.steps.len() <= 128
            && (min..=max).contains(&self.initial)
            && self
                .steps
                .iter()
                .scan(0.0, |end, step| {
                    let valid = (*end..=86_400.0).contains(&step.start)
                        && (step.start..=86_400.0).contains(&step.end)
                        && (min..=max).contains(&step.value);
                    *end = step.end;
                    Some(valid)
                })
                .all(|valid| valid)
    }

    fn value(&self, time: f64) -> f64 {
        let mut previous = self.initial;
        for step in &self.steps {
            if time < step.start {
                break;
            }
            if time < step.end {
                return previous + (step.value - previous) * (time - step.start) / (step.end - step.start);
            }
            previous = step.value;
        }
        previous
    }

    fn expression(&self, clock: &str) -> String {
        let mut result = self.initial.to_string();
        let mut previous = self.initial;
        for step in &self.steps {
            let change = step.value - previous;
            if step.start == step.end {
                result.push_str(&format!("+({change})*gte(({clock}),{})", step.start));
            } else {
                result.push_str(&format!(
                    "+({change})*clip((({clock})-{})/({}),0,1)",
                    step.start,
                    step.end - step.start
                ));
            }
            previous = step.value;
        }
        result
    }
}

#[derive(Clone, Deserialize, Serialize)]
pub struct Transform {
    pub x: Curve,
    pub y: Curve,
    pub sx: Curve,
    pub sy: Curve,
}

impl Transform {
    fn valid(&self) -> bool {
        self.x.valid(-16_384.0, 16_384.0)
            && self.y.valid(-16_384.0, 16_384.0)
            && self.sx.valid(0.001, 7680.0)
            && self.sy.valid(0.001, 7680.0)
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Serialize)]
pub struct Crop {
    left: u16,
    top: u16,
    right: u16,
    bottom: u16,
}

impl Crop {
    /// Crop from fractions of the width (left, right) and height (top, bottom); `None` when nothing remains.
    pub fn from_fractions(left: f64, top: f64, right: f64, bottom: f64) -> Option<Self> {
        let part = |value: f64| (value.clamp(0.0, 1.0) * 10_000.0).round() as u16;
        let crop = Self { left: part(left), top: part(top), right: part(right), bottom: part(bottom) };
        (crop.valid() && crop.active()).then_some(crop)
    }

    /// Left, top, right and bottom as fractions of the frame.
    pub fn fractions(self) -> [f64; 4] {
        [self.left, self.top, self.right, self.bottom].map(|value| f64::from(value) / 10_000.0)
    }

    fn valid(self) -> bool {
        u32::from(self.left) + u32::from(self.right) <= 9900
            && u32::from(self.top) + u32::from(self.bottom) <= 9900
    }

    fn mask(self) -> String {
        let mut filters = String::from("format=yuva420p,");
        for (amount, horizontal, trailing) in [
            (self.left, true, false),
            (self.top, false, false),
            (self.right, true, true),
            (self.bottom, false, true),
        ] {
            if amount == 0 {
                continue;
            }
            let dimension = if horizontal { "iw" } else { "ih" };
            let pixels = format!("floor({dimension}*{amount}/10000)");
            let cut = format!("max(1,{pixels})");
            let start = if trailing {
                format!("{dimension}-{cut}")
            } else {
                "0".into()
            };
            let start = format!("if(eq({pixels},0),-1,{start})");
            let (x, y, w, h) = if horizontal {
                (start.as_str(), "0", cut.as_str(), "ih")
            } else {
                ("0", start.as_str(), "iw", cut.as_str())
            };
            filters.push_str(&format!(
                "drawbox=x='{x}':y='{y}':w='{w}':h='{h}':color=black@0:t=fill:replace=1,"
            ));
        }
        filters
    }

    fn active(self) -> bool {
        self.left > 0 || self.top > 0 || self.right > 0 || self.bottom > 0
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum MaskMode {
    Alpha,
    AlphaInvert,
    Luminosity,
    LuminosityInvert,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Clip {
    pub id: String,
    pub media_id: String,
    pub track: u32,
    pub start: u32,
    pub source_in: u32,
    pub length: u32,
    pub volume: u16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transform: Option<Transform>,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub transform_offset: f64,
    #[serde(default, skip_serializing_if = "zero_frames")]
    pub fade_in: u32,
    #[serde(default, skip_serializing_if = "zero_frames")]
    pub fade_out: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub crop: Option<Crop>,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub rotation: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audio_effects: Option<AudioEffects>,
    /// Transition into this clip (or across a connected cut from the prior clip on the same track).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transition: Option<Transition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transition_out: Option<Transition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub morph: Option<Morph>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stream: Option<ClipStream>,
    /// Playback speed for video and audio; `None` is 1. The clip reads `length × speed` source frames.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speed: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor_fx: Option<CursorFx>,
    /// When set, this visual clip masks the composite of all lower tracks instead of drawing itself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mask: Option<MaskMode>,
}

#[derive(Clone, Copy, Default, Deserialize, Serialize)]
pub struct CursorFx {
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub highlight: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub click: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hidden: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub smooth: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale: Option<f64>,
}

impl CursorFx {
    fn scale(self) -> f64 {
        self.scale.unwrap_or(1.0)
    }
}

pub const MIN_SPEED: f64 = 0.25;
pub const MAX_SPEED: f64 = 4.0;

#[derive(Clone, Copy, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum ClipStream {
    Video,
    Audio,
}

impl Clip {
    pub fn kind(&self, media: &Media) -> Kind {
        if self.stream == Some(ClipStream::Audio) { Kind::Audio } else { media.kind }
    }

    pub fn has_audio(&self, media: &Media) -> bool {
        media.audio && self.stream != Some(ClipStream::Video)
    }

    pub fn speed(&self) -> f64 {
        self.speed.unwrap_or(1.0)
    }

    /// Source frames read by the first `frames` timeline frames.
    pub fn source_span(&self, frames: u32) -> u32 {
        (f64::from(frames) * self.speed()).round() as u32
    }
}

#[derive(Clone, Deserialize, Serialize)]
pub struct Morph {
    start: i32,
    frames: u32,
    keys: Vec<MorphKey>,
}

#[derive(Clone, Deserialize, Serialize)]
struct MorphKey {
    frame: u32,
    x: f64,
    y: f64,
    sx: f64,
    sy: f64,
    rotation: f64,
    crop: Crop,
}

impl Morph {
    fn expression(
        &self,
        clock: &str,
        base: &str,
        initial: f64,
        values: impl Iterator<Item = f64>,
    ) -> String {
        let start = self.start;
        let local = format!("(({clock})*{FPS}+0.00001-({start}))");
        let mut curve = initial.to_string();
        let mut before = initial;
        let mut from = 0;
        for (key, value) in self.keys.iter().zip(values) {
            let change = value - before;
            if change != 0.0 {
                if key.frame == from {
                    curve.push_str(&format!("+({change})"));
                } else {
                    let progress = format!("clip(({local}-{from})/{},0,1)", key.frame - from);
                    curve.push_str(&format!("+({change})*pow({progress},2)*(3-2*{progress})"));
                }
            }
            before = value;
            from = key.frame;
        }
        format!("if(lt({local},0),{base},{curve})")
    }

    fn valid(&self) -> bool {
        (-(MAX_FRAMES as i32)..MAX_FRAMES as i32).contains(&self.start)
            && (1..=MAX_FRAMES).contains(&self.frames)
            && i64::from(self.start) + i64::from(self.frames) <= i64::from(MAX_FRAMES)
            && self.keys.len() <= 128
            && self.keys.windows(2).all(|pair| pair[0].frame < pair[1].frame)
            && self.keys.iter().all(|key| {
                key.frame <= self.frames
                    && (-16_384.0..=16_384.0).contains(&key.x)
                    && (-16_384.0..=16_384.0).contains(&key.y)
                    && (0.001..=7680.0).contains(&key.sx)
                    && (0.001..=7680.0).contains(&key.sy)
                    && (-180.0..=180.0).contains(&key.rotation)
                    && key.crop.valid()
            })
    }
}

fn cut_transition_split(frames: u32, prior_len: u32, clip_len: u32) -> (u32, u32) {
    let mut before = (frames / 2).min(prior_len);
    let after = (frames - before).min(clip_len);
    if before + after < frames {
        before = (frames - after).min(prior_len);
    }
    (before, after)
}

#[derive(Clone, Copy, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioEffects {
    #[serde(default, skip_serializing_if = "zero_frames")]
    pub fade_in: u32,
    #[serde(default, skip_serializing_if = "zero_frames")]
    pub fade_out: u32,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub denoise: bool,
}

const DENOISE_FILTER: &str = "afftdn=nr=12:nf=-30:tn=1";

/// FFmpeg filters for a clip's audio effects, each prefixed with a comma; times are clip-relative.
fn audio_effect_filters(fx: &AudioEffects, length: u32) -> String {
    let seconds = |frames: u32| f64::from(frames) / f64::from(FPS);
    let mut filters = String::new();
    if fx.denoise {
        filters.push(',');
        filters.push_str(DENOISE_FILTER);
    }
    if fx.fade_in > 0 {
        filters.push_str(&format!(",afade=t=in:st=0:d={:.6}", seconds(fx.fade_in)));
    }
    if fx.fade_out > 0 {
        filters.push_str(&format!(
            ",afade=t=out:st={:.6}:d={:.6}",
            seconds(length - fx.fade_out),
            seconds(fx.fade_out)
        ));
    }
    filters
}

fn zero_frames(value: &u32) -> bool {
    *value == 0
}

fn is_zero(value: &f64) -> bool {
    *value == 0.0
}

#[derive(Clone, Copy, Default, Deserialize, Serialize, PartialEq, Eq, Debug)]
#[serde(rename_all = "camelCase")]
pub enum TrackMode {
    #[default]
    Active,
    MuteAudio,
    MuteVideo,
    Off,
}

impl TrackMode {
    pub fn shows_video(self) -> bool {
        matches!(self, Self::Active | Self::MuteAudio)
    }

    pub fn plays_audio(self) -> bool {
        matches!(self, Self::Active | Self::MuteVideo)
    }
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    pub version: u32,
    pub title: String,
    pub size: String,
    pub muted: Vec<bool>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub track_modes: Vec<TrackMode>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub track_names: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub canvas: Option<[u32; 2]>,
    pub media: Vec<Media>,
    pub clips: Vec<Clip>,
}

pub fn kind(path: &Path) -> Option<Kind> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    if VIDEO.contains(&ext.as_str()) {
        Some(Kind::Video)
    } else if IMAGE.contains(&ext.as_str()) {
        Some(Kind::Image)
    } else if AUDIO.contains(&ext.as_str()) {
        Some(Kind::Audio)
    } else if ext == "jsonl" {
        Some(Kind::Cursor)
    } else {
        None
    }
}

pub fn dimensions(size: &str) -> Option<(u32, u32)> {
    match size {
        "1080" => Some((1920, 1080)),
        "720" => Some((1280, 720)),
        "2160" => Some((3840, 2160)),
        "vertical" => Some((1080, 1920)),
        "square" => Some((1080, 1080)),
        _ => None,
    }
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
}

impl Project {
    pub fn track_mode(&self, track: usize) -> TrackMode {
        self.track_modes.get(track).copied().unwrap_or_else(|| {
            if self.muted.get(track).copied().unwrap_or(false) {
                TrackMode::Off
            } else {
                TrackMode::Active
            }
        })
    }

    pub fn dimensions(&self) -> Option<(u32, u32)> {
        match self.canvas {
            Some([w, h])
                if (16..=7680).contains(&w)
                    && (16..=7680).contains(&h)
                    && w % 2 == 0
                    && h % 2 == 0 =>
            {
                Some((w, h))
            }
            Some(_) => None,
            None => dimensions(&self.size),
        }
    }
    pub fn validate(&self) -> Result<(), String> {
        use std::collections::{HashMap, HashSet};
        if self.version != 1
            || self.dimensions().is_none()
            || self.muted.is_empty()
            || (!self.track_modes.is_empty() && self.track_modes.len() != self.muted.len())
            || self.track_names.len() > self.muted.len()
            || self.track_names.iter().any(|name| name.len() > 256)
            || self.title.len() > 1024
            || self.media.len() > 2000
            || self.clips.len() > 2000
        {
            return Err("Unsupported or invalid CapStudio project.".into());
        }
        let mut media = HashMap::new();
        let mut object_size = 0;
        for source in &self.media {
            if source.kind == Kind::Object {
                if !source.path.as_os_str().is_empty()
                    || source.audio
                    || source.thumbnail.is_some()
                    || source.missing
                    || source.cursor_events.is_some()
                    || source
                        .graphic
                        .as_ref()
                        .is_some_and(|graphic| !graphic.valid())
                {
                    return Err("Invalid object entry.".into());
                }
                source.object_bytes()?;
                object_size += source.object_png.as_ref().unwrap().len();
                if object_size > 8_000_000 {
                    return Err("Project object images exceed the size limit.".into());
                }
            } else if (source.camtasia_stream.is_none()
                && (kind(&source.path) != Some(source.kind) || !source.path.is_absolute()))
                || (source.camtasia_stream.is_some()
                    && (!source.missing || !matches!(source.kind, Kind::Video | Kind::Audio | Kind::Image)
                        || source.path.as_os_str().is_empty() || source.path.as_os_str().len() > 4096))
                || source.graphic.is_some()
                || (source.kind != Kind::Cursor
                    && (source.object_png.is_some() || source.cursor_events.is_some()))
                || (source.kind == Kind::Cursor
                    && (source.audio || source.width != 32 || source.height != 32))
            {
                return Err("Invalid media source.".into());
            }
            if !valid_id(&source.id)
                || source.group.as_ref().is_some_and(|group| {
                    source.kind == Kind::Object
                        || group.name.len() > 128
                        || group.id.len() > 128
                        || !group.archive.is_absolute()
                        || group.offset > MAX_FRAMES
                })
                || source.frames == 0
                || source.frames > MAX_FRAMES
                || media.insert(&source.id, source).is_some()
            {
                return Err("Invalid media entry.".into());
            }
        }
        let mut ids = HashSet::new();
        let mut tracks = vec![Vec::new(); self.muted.len()];
        for clip in &self.clips {
            let source = media
                .get(&clip.media_id)
                .ok_or("A clip refers to unknown media.")?;
            let kind = clip.kind(source);
            if !valid_id(&clip.id)
                || (clip.stream.is_some() && (source.kind != Kind::Video || !source.audio))
                || clip.track as usize >= tracks.len()
                || clip.length == 0
                || clip.start.saturating_add(clip.length) > MAX_FRAMES
                || (source.kind.still() && source.kind != Kind::Cursor && clip.source_in != 0)
                || ((!source.kind.still() || source.kind == Kind::Cursor)
                    && clip.source_in.saturating_add(clip.source_span(clip.length)) > source.frames)
                || clip.speed.is_some_and(|speed| {
                    !(MIN_SPEED..=MAX_SPEED).contains(&speed)
                        || !matches!(source.kind, Kind::Video | Kind::Audio)
                })
                || clip.cursor_fx.is_some_and(|fx| source.kind != Kind::Cursor || !(0.25..=4.0).contains(&fx.scale()))
                || (clip.mask.is_some() && (clip.kind(source) == Kind::Audio || source.kind == Kind::Cursor))
                || clip.volume > 100
                || clip.fade_in >= clip.length
                || clip.fade_out >= clip.length
                || ((clip.fade_in != 0
                    || clip.fade_out != 0
                    || clip.crop.is_some()
                    || clip.rotation != 0.0)
                    && matches!(kind, Kind::Audio | Kind::Cursor))
                || !(-180.0..=180.0).contains(&clip.rotation)
                || clip.crop.is_some_and(|crop| !crop.valid())
                || [clip.transition, clip.transition_out].into_iter().flatten().any(|transition| {
                    transition.frames == 0
                        || transition.frames > clip.length
                        || transition.frames > 5 * FPS
                        || matches!(kind, Kind::Audio | Kind::Cursor)
                })
                || clip.morph.as_ref().is_some_and(|morph| {
                    !morph.valid() || matches!(kind, Kind::Audio | Kind::Cursor)
                })
                || clip.audio_effects.is_some_and(|fx| {
                    !clip.has_audio(source) || fx.fade_in >= clip.length || fx.fade_out >= clip.length
                })
                || !(-86_400.0..=86_400.0).contains(&clip.transform_offset)
                || clip
                    .transform
                    .as_ref()
                    .is_some_and(|transform| !transform.valid())
                || !ids.insert(&clip.id)
            {
                return Err("Invalid timeline clip.".into());
            }
            tracks[clip.track as usize].push(clip);
        }
        for mut track in tracks {
            track.sort_by_key(|clip| clip.start);
            if track
                .windows(2)
                .any(|pair| pair[0].start + pair[0].length > pair[1].start)
            {
                return Err("Clips on a track must not overlap.".into());
            }
        }
        Ok(())
    }
}

pub fn command(binary: &Path) -> Command {
    let mut process = Command::new(binary);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        process.creation_flags(0x08000000);
    }
    // Keep the binding mutable when Windows-specific flags are unavailable.
    process.stdin(std::process::Stdio::null());
    process
}

pub fn checked(output: std::io::Result<Output>) -> Result<Output, String> {
    let output = output.map_err(|e| format!("FFmpeg / FFprobe: {e}"))?;
    if output.status.success() {
        return Ok(output);
    }
    let log = String::from_utf8_lossy(&output.stderr);
    let lines: Vec<_> = log
        .lines()
        .filter(|line| !line.trim().is_empty())
        .rev()
        .take(5)
        .collect();
    Err(lines.into_iter().rev().collect::<Vec<_>>().join("\n"))
}

pub fn probe(binary: &Path, path: &Path, id: String) -> Result<Media, String> {
    let media_kind = kind(path).ok_or("Unsupported file extension.")?;
    let report = checked(command(binary).args(["-v", "error", "-protocol_whitelist", "file,pipe",
        "-show_entries", "format=duration:stream=codec_type,width,height,duration,pix_fmt:stream_disposition=attached_pic",
        "-of", "json"]).arg(path).output())?;
    let info: serde_json::Value =
        serde_json::from_slice(&report.stdout).map_err(|e| e.to_string())?;
    let streams = info["streams"]
        .as_array()
        .ok_or("No media streams were detected.")?;
    let video = streams
        .iter()
        .find(|s| s["codec_type"] == "video" && s["disposition"]["attached_pic"] != 1);
    let audio = streams.iter().find(|s| s["codec_type"] == "audio");
    let stream = if media_kind == Kind::Audio {
        audio
    } else {
        video
    }
    .ok_or("The expected media stream was not found.")?;
    let seconds = |value: &serde_json::Value| {
        value
            .as_str()?
            .parse::<f64>()
            .ok()
            .filter(|n| n.is_finite() && *n > 0.0)
    };
    let frames = if media_kind == Kind::Image {
        FPS * 5
    } else {
        let duration = seconds(&stream["duration"])
            .or_else(|| seconds(&info["format"]["duration"]))
            .ok_or("Could not determine the media duration.")?;
        (duration * f64::from(FPS))
            .floor()
            .clamp(1.0, f64::from(MAX_FRAMES)) as u32
    };
    Ok(Media {
        id,
        path: path.to_path_buf(),
        kind: media_kind,
        frames,
        audio: audio.is_some(),
        alpha: media_kind == Kind::Image && stream["pix_fmt"].as_str().is_some_and(|fmt|
            matches!(fmt, "rgba" | "bgra" | "argb" | "abgr" | "pal8")
                || ["yuva", "gbrap", "ya", "rgba", "bgra"].iter().any(|prefix| fmt.starts_with(prefix))),
        name: path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("Media")
            .into(),
        width: stream["width"].as_u64().unwrap_or(0) as u32,
        height: stream["height"].as_u64().unwrap_or(0) as u32,
        thumbnail: None,
        waveform: None,
        object_png: None,
        graphic: None,
        cursor_events: None,
        group: None,
        missing: false,
        camtasia_stream: None,
    })
}

pub fn waveform_filter(frames: u32, denoise: bool) -> String {
    // Decode an amplitude envelope at a bounded sample rate, then draw only the upper half.
    let duration = f64::from(frames) / f64::from(FPS);
    let rate = (2_000_000.0 / duration).clamp(100.0, 2000.0) as u32;
    let width = (duration * f64::from(rate) / 2.0).clamp(1.0, 1024.0) as u32;
    let prefix = if denoise {
        format!("aformat=sample_rates=48000:channel_layouts=stereo,{DENOISE_FILTER},")
    } else {
        String::new()
    };
    format!("[0:a:0]{prefix}aeval=abs(val(ch)),aformat=sample_rates={rate}:channel_layouts=mono,apad=whole_dur={duration:.6},atrim=duration={duration:.6},showwavespic=s={width}x104:colors=0x83bea9:scale=sqrt:filter=peak:draw=full,crop=iw:ih/2:0:0")
}

pub fn read_audio_peaks(
    binary: &Path, path: &Path, start: u32, frames: u32, columns: u32, denoise: bool,
) -> Result<Vec<u8>, String> {
    if !(1..=128 * FPS).contains(&frames)
        || !(1..=2048).contains(&columns)
        || start.checked_add(frames).is_none_or(|end| end > MAX_FRAMES)
    {
        return Err("Invalid waveform range.".into());
    }
    const SAMPLE_RATE: usize = 9_600;
    // Give afftdn a short preroll when seeking so adaptive noise tracking settles before the tile.
    let preroll = if denoise { start.min(2 * FPS) } else { 0 };
    let seek = start - preroll;
    let span = preroll + frames;
    let filter = if denoise {
        format!(
            "aformat=sample_rates=48000:channel_layouts=stereo,{DENOISE_FILTER},atrim=start={}:duration={},asetpts=PTS-STARTPTS,aeval=abs(val(ch)),aformat=channel_layouts=mono,aresample=9600:async=1:first_pts=0",
            seconds(preroll),
            seconds(frames)
        )
    } else {
        "aeval=abs(val(ch)),aformat=channel_layouts=mono,aresample=9600:async=1:first_pts=0".into()
    };
    let output = checked(command(binary)
        .args(["-v", "error", "-protocol_whitelist", "file,pipe", "-ss", &seconds(seek), "-i"])
        .arg(path)
        .args(["-map", "0:a:0", "-t", &seconds(span), "-af", &filter, "-c:a", "pcm_u8", "-f", "u8", "pipe:1"])
        .output())?;
    let samples = frames as usize * SAMPLE_RATE / FPS as usize;
    let columns = columns as usize;
    let data = &output.stdout;
    Ok((0..columns).map(|index| {
        let from = (index * samples / columns).min(data.len());
        let to = ((index + 1) * samples).div_ceil(columns).min(data.len());
        data[from..to].iter().copied().max().unwrap_or(128).saturating_sub(128)
    }).collect())
}

fn seconds(frames: u32) -> String {
    format!("{:.6}", f64::from(frames) / f64::from(FPS))
}

fn cursor_position(event: Option<&CursorEvent>, width: u32, height: u32, scale: f64) -> (i32, i32) {
    if let Some(event) = event.filter(|event| event.visible) {
        ((event.x * f64::from(width)).round() as i32 - (2.0 * scale).round() as i32,
            (event.y * f64::from(height)).round() as i32 - scale.round() as i32)
    } else {
        (-256, 0)
    }
}

fn smooth_cursor(events: &[CursorEvent], i: usize) -> CursorEvent {
    let mut event = events[i].clone();
    if let Some(before) = i.checked_sub(1).and_then(|i| events.get(i))
        && let Some(after) = events.get(i + 1)
        && [before, &event, after].iter().all(|sample| sample.visible && sample.buttons == 0)
        && event.ns - before.ns <= 90_000_000 && after.ns - event.ns <= 90_000_000
    {
        event.x = (before.x + 2.0 * event.x + after.x) / 4.0;
        event.y = (before.y + 2.0 * event.y + after.y) / 4.0;
    }
    event
}

/// Diameter in output pixels of the cursor highlight disc and the click ring.
const CURSOR_FX_SIZE: i32 = 72;
/// Seconds a click ring stays visible.
const CLICK_RING: f64 = 0.35;

/// Overlay position of a centred effect at the cursor hot spot, or off canvas when the cursor is hidden.
fn cursor_fx_position(event: Option<&CursorEvent>, width: u32, height: u32) -> (i32, i32) {
    match event.filter(|event| event.visible) {
        Some(event) => (
            (event.x * f64::from(width)).round() as i32 - CURSOR_FX_SIZE / 2,
            (event.y * f64::from(height)).round() as i32 - CURSOR_FX_SIZE / 2,
        ),
        None => (-4 * CURSOR_FX_SIZE, 0),
    }
}

/// `sendcmd` script moving the cursor overlay (and the highlight and click ring when enabled) over time.
fn cursor_commands(
    events: &[CursorEvent],
    clip: &Clip,
    width: u32,
    height: u32,
    filter: &str,
    fx: CursorFx,
) -> String {
    use std::fmt::Write;
    // FFmpeg 8+ matches the full `overlay@name` and older releases the bare instance name.
    let set = |name: &str, (x, y): (i32, i32)| format!("{name} x {x},{name} y {y},overlay@{name} x {x},overlay@{name} y {y}");
    let source_ns = u64::from(clip.source_in) * 1_000_000_000 / u64::from(FPS);
    let end_ns =
        (u64::from(clip.source_in) + u64::from(clip.length)) * 1_000_000_000 / u64::from(FPS);
    let start = f64::from(clip.start) / f64::from(FPS);
    let initial = events.partition_point(|event| event.ns <= source_ns);
    let mut entries: Vec<(f64, String)> = Vec::new();
    let move_to = |time: f64, event: Option<&CursorEvent>, entries: &mut Vec<(f64, String)>| {
        entries.push((time, set(filter, cursor_position(event, width, height, fx.scale()))));
        if fx.highlight {
            entries.push((time, set(&format!("{filter}hl"), cursor_fx_position(event, width, height))));
        }
    };
    let event_at = |index| if fx.smooth { smooth_cursor(events, index) } else { events[index].clone() };
    let first = initial.checked_sub(1).map(event_at);
    move_to(start, first.as_ref(), &mut entries);
    let shown: Vec<_> = events[initial..].iter().take_while(|event| event.ns < end_ns).collect();
    let mut pressed = initial.checked_sub(1).is_some_and(|index| events[index].buttons != 0);
    let mut presses = Vec::new();
    for (index, event) in shown.iter().enumerate() {
        let time = start + (event.ns - source_ns) as f64 / 1e9;
        move_to(time, Some(&event_at(initial + index)), &mut entries);
        if event.buttons != 0 && !pressed && event.visible {
            presses.push((time, cursor_fx_position(Some(event), width, height)));
        }
        pressed = event.buttons != 0;
    }
    if fx.click {
        let ring = format!("{filter}ck");
        for (index, &(time, position)) in presses.iter().enumerate() {
            entries.push((time, set(&ring, position)));
            let hide = time + CLICK_RING;
            if presses.get(index + 1).is_none_or(|next| next.0 > hide) {
                entries.push((hide, set(&ring, (-4 * CURSOR_FX_SIZE, 0))));
            }
        }
    }
    entries.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut text = String::new();
    let mut index = 0;
    while index < entries.len() {
        let time = entries[index].0;
        let mut same = Vec::new();
        while index < entries.len() && entries[index].0 == time {
            same.push(entries[index].1.as_str());
            index += 1;
        }
        write!(text, "{time:.6} {};", same.join(",")).unwrap();
    }
    text
}

/// Filtergraph sources for the highlight disc and click ring, `duration` seconds long.
fn cursor_fx_sources(fx: CursorFx, index: usize, duration: &str) -> Vec<String> {
    let size = CURSOR_FX_SIZE;
    let centre = f64::from(size) / 2.0 - 0.5;
    let disc = |label: &str, rgb: &str, alpha: &str| {
        format!("color=c=black@0:s={size}x{size}:r={FPS}:d={duration},format=rgba,geq={rgb}:a='{alpha}'[{label}{index}]")
    };
    let mut sources = Vec::new();
    if fx.highlight {
        sources.push(disc("chl", "r=255:g=214:b=0", &format!("if(lte(hypot(X-{centre},Y-{centre}),{}),96,0)", size / 2 - 2)));
    }
    if fx.click {
        sources.push(disc("cck", "r=255:g=72:b=72", &format!("if(between(hypot(X-{centre},Y-{centre}),{},{}),235,0)", size / 2 - 9, size / 2 - 2)));
    }
    sources
}

/// Per-clip video filter after trimming (clip-local `t`) and the overlay position expressions (timeline `t`).
fn visual_filter(clip: &Clip, media: &Media, width: u32, height: u32, fades: bool, frame: Option<u32>) -> (String, String, String) {
    let start = format!("{}/{FPS}", clip.start);
    let has_fade = clip.fade_in > 0 || clip.fade_out > 0;
    let morph = clip.morph.as_ref().filter(|effect| !effect.keys.is_empty() && i64::from(effect.start) < i64::from(clip.length));
    let crop = clip.crop.filter(|crop| crop.active());
    let dynamic_crop = morph.filter(|effect| effect.keys.iter().any(|key| key.crop != crop.unwrap_or_default()));
    let dynamic_rotation = morph.filter(|effect| effect.keys.iter().any(|key| key.rotation != clip.rotation));
    let framing = crop.is_some() || clip.rotation != 0.0 || dynamic_crop.is_some() || dynamic_rotation.is_some();
    let transparent = media.kind == Kind::Object || media.alpha || framing;
    let pixel_format = if transparent || has_fade {
        "yuva420p"
    } else {
        "yuv420p"
    };
    let padding = if transparent { "black@0" } else { "black" };
    let mut x = "0".to_string();
    let mut y = "0".to_string();
    let mut filter = if let Some(effect) = dynamic_crop {
        let baseline = crop.unwrap_or_default();
        let expr = |side: fn(Crop) -> u16| {
            let initial = f64::from(side(baseline));
            effect.expression("T", &initial.to_string(), initial, effect.keys.iter().map(|key| f64::from(side(key.crop))))
        };
        let (left, top, right, bottom) = (expr(|c| c.left), expr(|c| c.top), expr(|c| c.right), expr(|c| c.bottom));
        format!("format=yuva444p,geq=lum='lum(X,Y)':cb='cb(X,Y)':cr='cr(X,Y)':a='if(between(X,floor(W*({left})/10000),W-1-floor(W*({right})/10000))*between(Y,floor(H*({top})/10000),H-1-floor(H*({bottom})/10000)),alpha(X,Y),0)',")
    } else {
        crop.map(Crop::mask).unwrap_or_default()
    };
    let fit = format!(
        "scale={width}:{height}:force_original_aspect_ratio=decrease:force_divisible_by=2"
    );
    if clip.transform.is_none() && morph.is_none() && framing {
        filter.push_str(&fit);
        filter.push(',');
    }
    if let Some(effect) = dynamic_rotation {
        let angles = effect.keys.iter().scan(clip.rotation, |previous, key| {
            *previous += (key.rotation - *previous + 180.0).rem_euclid(360.0) - 180.0;
            Some(*previous)
        });
        let angle = effect.expression("t", &clip.rotation.to_string(), clip.rotation, angles);
        filter.push_str(&format!("format=yuva420p,rotate='({angle})*PI/180':ow='ceil(hypot(iw,ih)/2)*2':oh=ow:c=black@0,"));
    } else if clip.rotation != 0.0 {
        // Rotate fixed-size frames before applying animated scaling.
        let angle = format!("({}*PI/180)", clip.rotation);
        filter.push_str(&format!("format=yuva420p,rotate={angle}:ow='ceil((rotw({angle})-0.000001)/2)*2':oh='ceil((roth({angle})-0.000001)/2)*2':c=black@0,"));
    }
    let mut fade = String::new();
    if fades && has_fade {
        if let Some(frame) = frame {
            let fraction = |at: u32, fade: u32| f64::from(at.min(fade.max(1))) / f64::from(fade.max(1));
            let enter = if clip.fade_in == 0 { 1.0 } else { fraction(frame, clip.fade_in) };
            let leave = if clip.fade_out == 0 { 1.0 } else { fraction(clip.length - 1 - frame, clip.fade_out) };
            fade.push_str(&format!(",lutyuv=a='val*{}'", enter * leave));
        } else {
            if clip.fade_in > 0 {
                fade.push_str(&format!(",fade=t=in:s=0:n={}:alpha=1", clip.fade_in));
            }
            if clip.fade_out > 0 {
                let first = clip.length - 1 - clip.fade_out;
                fade.push_str(&format!(",fade=t=out:s={first}:n={}:alpha=1", clip.fade_out));
            }
        }
    }
    // FFmpeg 9 filters reject frames whose size changes mid-stream, so fade before animated scaling.
    let resized = morph.is_some() || clip.transform.is_some();
    if resized && !fade.is_empty() {
        filter.push_str(&format!("format=yuva420p{fade},"));
    }
    if let Some(effect) = morph {
        let fit = (f64::from(width) / f64::from(media.width)).min(f64::from(height) / f64::from(media.height));
        let transform = clip.transform.as_ref();
        let base_time = f64::from(effect.start) / f64::from(FPS) + clip.transform_offset;
        let expr = |clock: &str, curve: Option<&Curve>, default: f64, value: fn(&MorphKey) -> f64| {
            let base = curve.map_or_else(|| default.to_string(), |curve| {
                curve.expression(&format!("({clock})+({})", clip.transform_offset))
            });
            let initial = curve.map_or(default, |curve| curve.value(base_time));
            effect.expression(clock, &base, initial, effect.keys.iter().map(value))
        };
        let sx = expr("t", transform.map(|t| &t.sx), fit, |key| key.sx);
        let sy = expr("t", transform.map(|t| &t.sy), fit, |key| key.sy);
        let clock = format!("t-({start})");
        x = format!("(W-w)/2+({})", expr(&clock, transform.map(|t| &t.x), 0.0, |key| key.x));
        y = format!("(H-h)/2+({})", expr(&clock, transform.map(|t| &t.y), 0.0, |key| key.y));
        filter.push_str(&format!(
            "scale=w='clip(trunc(iw*({sx})/2)*2,2,7680)':h='clip(trunc(ih*({sy})/2)*2,2,7680)':eval=frame,format={pixel_format}"
        ));
    } else if let Some(transform) = &clip.transform {
        let clock = format!("t+({})", clip.transform_offset);
        let sx = transform.sx.expression(&clock);
        let sy = transform.sy.expression(&clock);
        let clock = format!("t-({start})+({})", clip.transform_offset);
        x = format!("(W-w)/2+({})", transform.x.expression(&clock));
        y = format!("(H-h)/2+({})", transform.y.expression(&clock));
        filter.push_str(&format!(
            "scale=w='clip(trunc(iw*({sx})/2)*2,2,7680)':h='clip(trunc(ih*({sy})/2)*2,2,7680)':eval=frame,format={pixel_format}"
        ));
    } else if framing {
        x = "(W-w)/2".into();
        y = "(H-h)/2".into();
        filter.push_str("format=yuva420p");
    } else {
        filter.push_str(&format!(
            "{fit},format={pixel_format},pad={width}:{height}:(ow-iw)/2:(oh-ih)/2:{padding}"
        ));
    }
    if !resized {
        filter.push_str(&fade);
    }
    (filter, x, y)
}

/// Renders with the editor's original settings (canvas size, 30 fps, CRF 19).
#[cfg(test)]
pub fn render(binary: &Path, project: &Project, output: &Path) -> Result<(), String> {
    let (width, height) = project.dimensions().ok_or("Unknown export size.")?;
    render_with(binary, project, output, &crate::export::Encoding::standard(width, height), &mut |_| {})
}

pub fn render_with(
    binary: &Path, project: &Project, output: &Path, encoding: &crate::export::Encoding,
    progress: &mut dyn FnMut(u8),
) -> Result<(), String> {
    compose(binary, project, output, OutputMode::Mp4(encoding, progress))
}

pub fn save_frame_image(binary: &Path, project: &Project, frame: u32, folder: &Path) -> Result<PathBuf, String> {
    let mut file = tempfile::Builder::new().suffix(".png").tempfile_in(folder).map_err(crate::error)?;
    compose(binary, project, file.path(), OutputMode::Png(frame))?;
    if file.as_file().metadata().map_err(crate::error)?.len() == 0 {
        return Err("No frame was rendered.".into());
    }
    file.as_file().sync_all().map_err(crate::error)?;
    let stem = format!("Frame-{:02}-{:02}-{:02}-{:02}", frame / (3600 * FPS), frame / (60 * FPS) % 60, frame / FPS % 60, frame % FPS);
    for index in 0.. {
        let name = if index == 0 { format!("{stem}.png") } else { format!("{stem}-{index}.png") };
        let path = folder.join(name);
        match file.persist_noclobber(&path) {
            Ok(_) => return Ok(path),
            Err(failure) if failure.error.kind() == std::io::ErrorKind::AlreadyExists => file = failure.file,
            Err(failure) => return Err(crate::error(failure.error)),
        }
    }
    unreachable!()
}

enum OutputMode<'a> {
    Mp4(&'a crate::export::Encoding, &'a mut dyn FnMut(u8)),
    Png(u32),
}

fn render_input<'a>(media: &'a Media, objects: &mut std::collections::HashMap<&'a str, tempfile::NamedTempFile>) -> Result<PathBuf, String> {
    if matches!(media.kind, Kind::Object | Kind::Cursor) {
        use std::collections::hash_map::Entry;
        use std::io::Write;
        let image = match objects.entry(media.id.as_str()) {
            Entry::Occupied(image) => image.into_mut(),
            Entry::Vacant(slot) => {
                let mut file = tempfile::Builder::new().suffix(".png").tempfile().map_err(crate::error)?;
                if media.kind == Kind::Cursor {
                    if media.missing || !media.path.is_file() {
                        return Err(format!("Missing media: {}", media.name));
                    }
                    file.write_all(CURSOR_PNG).map_err(crate::error)?;
                } else {
                    file.write_all(&media.object_bytes()?).map_err(crate::error)?;
                }
                slot.insert(file)
            }
        };
        Ok(image.path().to_path_buf())
    } else if media.missing || !media.path.is_file() {
        Err(format!("Missing media: {}", media.name))
    } else {
        Ok(media.path.clone())
    }
}

fn compose(binary: &Path, project: &Project, output: &Path, mode: OutputMode<'_>) -> Result<(), String> {
    project.validate()?;
    let end = project
        .clips
        .iter()
        .map(|clip| clip.start + clip.length)
        .max()
        .ok_or("The timeline is empty.")?;
    let snapshot = match mode {
        OutputMode::Png(frame) if frame <= end => Some(frame.min(end - 1)),
        OutputMode::Png(_) => return Err("Move the playhead inside the timeline.".into()),
        OutputMode::Mp4(..) => None,
    };
    let muted = matches!(&mode, OutputMode::Mp4(encoding, _) if encoding.audio_kbps == 0);
    let (width, height) = project.dimensions().ok_or("Unknown export size.")?;
    let sources: std::collections::HashMap<_, _> = project
        .media
        .iter()
        .map(|media| (&media.id, media))
        .collect();
    let mut clips: Vec<_> = project
        .clips
        .iter()
        .filter(|clip| {
            let track_mode = project.track_mode(clip.track as usize);
            let media = sources.get(&clip.media_id);
            let has_video = track_mode.shows_video()
                && media.is_some_and(|m| clip.kind(m) != Kind::Audio)
                && !clip.cursor_fx.is_some_and(|fx| fx.hidden);
            let has_audio = snapshot.is_none()
                && track_mode.plays_audio()
                && media.is_some_and(|m| clip.has_audio(m) && clip.volume > 0);
            has_video || has_audio
        })
        .collect();
    clips.sort_by_key(|clip| (std::cmp::Reverse(clip.track), clip.start));
    let mut process = command(binary);
    process.args([
        "-hide_banner",
        "-loglevel",
        "error",
        "-nostdin",
        "-y",
        "-filter_complex_threads",
        "2",
    ]);
    let base_duration = seconds(if snapshot.is_some() { 1 } else { end });
    let mut filters = vec![format!(
        "color=c=black:s={width}x{height}:r={FPS}:d={base_duration},setpts=PTS+{}[base]",
        snapshot.unwrap_or(0)
    )];
    let mut video = "base".to_string();
    let mut audio = Vec::new();
    let mut objects = std::collections::HashMap::new();
    // Clip index -> (prior clip index, frames taken from prior's tail, frames taken from incoming's head).
    let mut previous: std::collections::HashMap<usize, (usize, u32, u32)> =
        std::collections::HashMap::new();
    let mut cut_tail: std::collections::HashMap<usize, u32> = std::collections::HashMap::new();
    for (index, clip) in clips.iter().enumerate() {
        let Some(transition) = clip.transition else { continue };
        if !project.track_mode(clip.track as usize).shows_video() {
            continue;
        }
        let Some(from) = clips.iter().position(|other| {
            other.track == clip.track
                && project.track_mode(other.track as usize).shows_video()
                && other.start + other.length == clip.start
                && !matches!(other.kind(sources[&other.media_id]), Kind::Audio | Kind::Cursor)
        }) else {
            continue;
        };
        let (before, after) = cut_transition_split(transition.frames, clips[from].length, clip.length);
        previous.insert(index, (from, before, after));
        if before > 0 {
            cut_tail.insert(from, before);
        }
    }
    let mut inputs = 0;
    let mut zooms = Vec::new();
    for (index, clip) in clips.iter().enumerate() {
        let media = sources[&clip.media_id];
        let kind = clip.kind(media);
        let track_mode = project.track_mode(clip.track as usize);
        let show_video = track_mode.shows_video();
        let play_audio = track_mode.plays_audio();
        let stop = clip.start + clip.length;
        let cut_split = previous.get(&index).copied();
        let cut_tail_frames = cut_tail.get(&index).copied().unwrap_or(0);
        let (before, after) = match (clip.transition, cut_split) {
            (Some(_), Some((_, b, a))) => (b, a),
            (Some(t), None) => (0, t.frames.min(clip.length)),
            (None, _) => (0, 0),
        };
        let trans_start = clip.start - before;
        let out_frames = clip.transition_out.map_or(0, |t| {
            t.frames.min(clip.length.saturating_sub(after + cut_tail_frames))
        });
        if snapshot.is_some_and(|frame| {
            !show_video || kind == Kind::Audio || !(trans_start..stop).contains(&frame)
        }) {
            continue;
        }
        let local = snapshot.and_then(|frame| frame.checked_sub(clip.start));
        if let Some(region) = media.graphic.as_ref().and_then(Graphic::region) {
            let rect = region_rect(clip, media, width, height);
            match region {
                Region::Zoom => zooms.push(ZoomRegion { start: clip.start, end: stop, rect }),
                Region::Blur if show_video => {
                    let (x, y, w, h) = pixel_rect(rect, width, height);
                    let radius = 20.min(w.min(h) / 2 - 1).max(1);
                    let chroma = (radius / 2).min((w.min(h) / 4).saturating_sub(1));
                    filters.push(format!(
                        "[{video}]split[bs{index}][bc{index}];[bc{index}]crop={w}:{h}:{x}:{y},boxblur={radius}:2:{chroma}:2[bb{index}];[bs{index}][bb{index}]overlay={x}:{y}:enable='gte(round(t*{FPS}),{})*lt(round(t*{FPS}),{stop})'[vout{index}]",
                        clip.start
                    ));
                    video = format!("vout{index}");
                }
                Region::Blur => {}
            }
            continue;
        }
        let in_transition = clip.transition.filter(|_| {
            show_video && snapshot.is_none_or(|frame| frame >= trans_start && frame < clip.start + after)
        });
        let out_transition = clip.transition_out.filter(|_| {
            show_video
                && out_frames > 0
                && snapshot.is_none_or(|frame| frame >= stop - out_frames && frame < stop)
        });
        // Keep a short decode preroll so long clips can be sampled without decoding from the start.
        let skip = if in_transition.is_some() || out_transition.is_some() || cut_tail_frames > 0 {
            0
        } else {
            local.unwrap_or(0).saturating_sub(FPS)
        };
        let source_frame = if media.kind.still() { 0 } else { clip.source_in + clip.source_span(skip) };
        let seek = if snapshot.is_some() { source_frame.saturating_sub(FPS) } else { 0 };
        let input = render_input(media, &mut objects)?;
        if media.kind.still() {
            process.args(["-loop", "1", "-framerate", "30"]);
        } else if seek > 0 {
            process.args(["-ss", &seconds(seek)]);
        }
        process.args(["-protocol_whitelist", "file,pipe", "-i"]).arg(input);
        let input = inputs;
        inputs += 1;
        let start = clip.start;
        let length = seconds(clip.length - skip);
        // Source seconds read for the shown frames; equal to `length` at normal speed.
        let source_length = if media.kind.still() {
            length.clone()
        } else {
            seconds(clip.source_span(clip.length).saturating_sub(clip.source_span(skip)))
        };
        let speed = clip.speed();
        let source_in = seconds(source_frame - seek);
        let enable = |shown| format!("gte(round(t*{FPS}),{shown})*lt(round(t*{FPS}),{stop})");
        let fx = clip.cursor_fx.unwrap_or_default();
        let cursor_input = if kind == Kind::Cursor && fx.scale() != 1.0 {
            let size = (32.0 * fx.scale()).round() as u32;
            filters.push(format!("[{input}:v]format=rgba,scale={size}:{size}[pointer{index}]"));
            format!("pointer{index}")
        } else {
            format!("{input}:v")
        };
        if show_video && kind == Kind::Cursor && let Some(frame) = local {
            let events = read_cursor(&media.path)?;
            let ns = u64::from(clip.source_in + frame) * 1_000_000_000 / u64::from(FPS);
            let position = events.partition_point(|event| event.ns <= ns);
            let event = position.checked_sub(1).map(|i| if fx.smooth { smooth_cursor(&events, i) } else { events[i].clone() });
            let (x, y) = cursor_position(event.as_ref(), width, height, fx.scale());
            if fx.highlight {
                let (hx, hy) = cursor_fx_position(event.as_ref(), width, height);
                let only = CursorFx { highlight: true, ..Default::default() };
                filters.extend(cursor_fx_sources(only, index, "1"));
                filters.push(format!("[{video}][chl{index}]overlay=x={hx}:y={hy}:eof_action=pass[vhl{index}]"));
                video = format!("vhl{index}");
            }
            filters.push(format!("[{video}][{cursor_input}]overlay=x={x}:y={y}[vout{index}]"));
            video = format!("vout{index}");
        } else if show_video && kind == Kind::Cursor {
            let cursor_filter = format!("cursor{index}");
            let commands = cursor_commands(
                &read_cursor(&media.path)?,
                clip,
                width,
                height,
                &cursor_filter,
                fx,
            );
            filters.extend(cursor_fx_sources(fx, index, &base_duration));
            filters.push(format!("[{video}]sendcmd=c='{commands}'[cbase{index}]"));
            video = format!("cbase{index}");
            let hidden = -4 * CURSOR_FX_SIZE;
            for (enabled, label) in [(fx.highlight, "hl"), (fx.click, "ck")] {
                if enabled {
                    filters.push(format!(
                        "[{video}][c{label}{index}]overlay@{cursor_filter}{label}=x={hidden}:y=0:eof_action=pass:enable='{}'[v{label}{index}]",
                        enable(start)
                    ));
                    video = format!("v{label}{index}");
                }
            }
            filters.push(format!("[{video}][{cursor_input}]overlay@{}=x=-256:y=0:enable='{}'[vout{index}]", cursor_filter, enable(start)));
            video = format!("vout{index}");
        } else if let (true, Some(mask_mode)) = (show_video && kind != Kind::Audio, clip.mask) {
            let (filter, x, y) = visual_filter(clip, media, width, height, true, local.filter(|_| skip > 0));
            filters.push(format!(
                "[{input}:v:0]trim=start={source_in}:duration={source_length},setpts=(PTS-STARTPTS)/{speed},fps={FPS},setpts=PTS+{skip},{filter},setsar=1,setpts=PTS+round({start}/({FPS}*TB))[v{index}]"
            ));
            let base_offset = snapshot.unwrap_or(0);
            let enable_mask = format!("gte(round(t*{FPS}),{start})*lt(round(t*{FPS}),{stop})");
            let (canvas_color, extract) = match mask_mode {
                MaskMode::Alpha => ("black@0", "format=rgba,alphaextract"),
                MaskMode::AlphaInvert => ("black@0", "format=rgba,alphaextract,negate"),
                MaskMode::Luminosity => ("black", "format=gray"),
                MaskMode::LuminosityInvert => ("black", "format=gray,negate"),
            };
            filters.push(format!(
                "color=c={canvas_color}:s={width}x{height}:r={FPS}:d={base_duration},format=rgba,setpts=PTS+{base_offset}[mcan{index}]"
            ));
            filters.push(format!(
                "[mcan{index}][v{index}]overlay=x='{x}':y='{y}':eof_action=pass:repeatlast=0:enable='{enable_mask}',{extract}[ma{index}]"
            ));
            filters.push(format!("[{video}]split[mb{index}][mf{index}]"));
            filters.push(format!(
                "[mf{index}]format=rgba[mfa{index}];[mfa{index}][ma{index}]alphamerge[mm{index}]"
            ));
            filters.push(format!(
                "color=c=black:s={width}x{height}:r={FPS}:d={base_duration},setpts=PTS+{base_offset}[mbg{index}];[mbg{index}][mm{index}]overlay=0:0:eof_action=pass:repeatlast=0[mcomp{index}]"
            ));
            filters.push(format!(
                "[mb{index}][mcomp{index}]overlay=0:0:eof_action=pass:repeatlast=0:enable='{enable_mask}'[vout{index}]"
            ));
            video = format!("vout{index}");
        } else if show_video && kind != Kind::Audio {
            let (filter, x, y) = visual_filter(clip, media, width, height, true, local.filter(|_| skip > 0));
            filters.push(format!(
                "[{input}:v:0]trim=start={source_in}:duration={source_length},setpts=(PTS-STARTPTS)/{speed},fps={FPS},setpts=PTS+{skip},{filter},setsar=1,setpts=PTS+round({start}/({FPS}*TB))[v{index}]"
            ));
            let shown_start = clip.start + after;
            let shown_end = stop.saturating_sub(out_frames + cut_tail_frames);
            let need_main = shown_start < shown_end;
            let mut split_labels = Vec::new();
            let main_src = if need_main {
                let name = format!("v{index}m");
                split_labels.push(name.clone());
                name
            } else {
                String::new()
            };
            let in_src = if in_transition.is_some() {
                let name = format!("v{index}t");
                split_labels.push(name.clone());
                name
            } else {
                String::new()
            };
            let out_src = if out_transition.is_some() {
                let name = format!("v{index}o");
                split_labels.push(name.clone());
                name
            } else {
                String::new()
            };
            let (main_src, in_src, out_src) = if split_labels.len() >= 2 {
                let joined: String = split_labels.iter().map(|label| format!("[{label}]")).collect();
                filters.push(format!("[v{index}]split={}{joined}", split_labels.len()));
                (main_src, in_src, out_src)
            } else {
                let base = format!("v{index}");
                (
                    if need_main { base.clone() } else { main_src },
                    if in_transition.is_some() { base.clone() } else { in_src },
                    if out_transition.is_some() { base } else { out_src },
                )
            };
            // Cut both transition inputs to exact frame counts: FFmpeg 6.0 xfade never finishes if the first input runs longer.
            let canvas = |duration: &str, at: u32| {
                format!("color=c=black@0:s={width}x{height}:r={FPS}:d={duration},format=yuva420p,setpts=PTS+{at}")
            };
            if let Some(transition) = in_transition {
                let total = before + after;
                let after_span = seconds(after);
                let tpad = if before > 0 {
                    format!(",tpad=start_mode=clone:start={before}")
                } else {
                    String::new()
                };
                filters.push(format!(
                    "[{in_src}]trim=start={}:duration={after_span}[vit{index}];{}[tc{index}];[tc{index}][vit{index}]overlay=x='{x}':y='{y}':eof_action=pass:repeatlast=0,setpts=PTS-STARTPTS{tpad},trim=end_frame={total}[tb{index}]",
                    seconds(clip.start),
                    canvas(&after_span, clip.start)
                ));
                if let Some((from, b, _)) = cut_split {
                    let prior = clips[from];
                    let prior_media = sources[&prior.media_id];
                    let path = render_input(prior_media, &mut objects)?;
                    let p_take = b.max(1);
                    let skip_prior = prior.length - p_take;
                    let p_source_frame = if prior_media.kind.still() { 0 } else { prior.source_in + prior.source_span(skip_prior) };
                    let p_seek = if prior_media.kind.still() { 0 } else { p_source_frame.saturating_sub(FPS) };
                    if prior_media.kind.still() {
                        process.args(["-loop", "1", "-framerate", "30"]);
                    } else if p_seek > 0 {
                        process.args(["-ss", &seconds(p_seek)]);
                    }
                    process.args(["-protocol_whitelist", "file,pipe", "-i"]).arg(path);
                    let held = inputs;
                    inputs += 1;
                    let (hold_filter, hx, hy) = visual_filter(prior, prior_media, width, height, true, Some(skip_prior));
                    let p_len = seconds(p_take);
                    let p_source_len = if prior_media.kind.still() {
                        p_len.clone()
                    } else {
                        seconds(prior.source_span(prior.length).saturating_sub(prior.source_span(skip_prior)))
                    };
                    let p_speed = prior.speed();
                    let p_source_in = seconds(p_source_frame - p_seek);
                    let p_pad = total - p_take;
                    let tpad_out = if p_pad > 0 {
                        format!(",tpad=stop_mode=clone:stop={p_pad}")
                    } else {
                        String::new()
                    };
                    filters.push(format!(
                        "[{held}:v:0]trim=start={p_source_in}:duration={p_source_len},setpts=(PTS-STARTPTS)/{p_speed},fps={FPS},setpts=PTS+{skip_prior},{hold_filter},setsar=1,setpts=PTS+round({}/({FPS}*TB))[hv{index}]",
                        prior.start
                    ));
                    filters.push(format!(
                        "{}[hc{index}];[hc{index}][hv{index}]overlay=x='{hx}':y='{hy}':eof_action=pass:repeatlast=0,setpts=PTS-STARTPTS{tpad_out},trim=end_frame={total}[ta{index}]",
                        canvas(&p_len, prior.start + skip_prior)
                    ));
                }
                let outgoing = cut_split.map(|_| format!("ta{index}"));
                filters.extend(transitions::filters(
                    &transition, outgoing.as_deref(), Some(&format!("tb{index}")), &format!("tf{index}"), total, width, height,
                ));
                filters.push(format!("[tf{index}]setpts=PTS+round({trans_start}/({FPS}*TB))[tx{index}]"));
                filters.push(format!("[{video}][tx{index}]overlay=0:0:eof_action=pass:repeatlast=0[vt{index}]"));
                video = format!("vt{index}");
            }
            if need_main {
                let enable_main = format!("gte(round(t*{FPS}),{shown_start})*lt(round(t*{FPS}),{shown_end})");
                filters.push(format!(
                    "[{video}][{main_src}]overlay=x='{x}':y='{y}':eof_action=pass:repeatlast=0:enable='{enable_main}'[vout{index}]"
                ));
                video = format!("vout{index}");
            }
            if let Some(transition) = out_transition {
                let out_start = stop - out_frames;
                let out_span = seconds(out_frames);
                filters.push(format!(
                    "[{out_src}]trim=start={}:duration={out_span}[vo{index}];{}[oc{index}];[oc{index}][vo{index}]overlay=x='{x}':y='{y}':eof_action=pass:repeatlast=0,setpts=PTS-STARTPTS,trim=end_frame={out_frames}[oa{index}]",
                    seconds(out_start),
                    canvas(&out_span, out_start)
                ));
                filters.extend(transitions::filters(
                    &transition, Some(&format!("oa{index}")), None, &format!("of{index}"), out_frames, width, height,
                ));
                filters.push(format!("[of{index}]setpts=PTS+round({out_start}/({FPS}*TB))[ox{index}]"));
                filters.push(format!("[{video}][ox{index}]overlay=0:0:eof_action=pass:repeatlast=0[vx{index}]"));
                video = format!("vx{index}");
            }
        }
        if snapshot.is_none() && !muted && play_audio && clip.has_audio(media) && clip.volume > 0 {
            let gain = f64::from(clip.volume) / 100.0;
            let delay_samples = u64::from(clip.start) * 48_000 / u64::from(FPS);
            let effects = clip.audio_effects.map(|fx| audio_effect_filters(&fx, clip.length)).unwrap_or_default();
            let tempo = atempo(speed);
            filters.push(format!("[{input}:a:0]atrim=start={source_in}:duration={source_length},asetpts=PTS-STARTPTS{tempo},aformat=sample_rates=48000:channel_layouts=stereo,volume={gain}{effects},adelay={delay_samples}S:all=1,apad[a{index}]"));
            audio.push(format!("[a{index}]"));
        }
    }
    if !zooms.is_empty() {
        let keys = zoom_keys(&zooms, width, height);
        let frame = format!("(on+{})", snapshot.unwrap_or(0));
        let z = zoom_expression(&keys, &frame, |key| key.z, 1.0);
        let cx = zoom_expression(&keys, &frame, |key| key.cx, f64::from(width) / 2.0);
        let cy = zoom_expression(&keys, &frame, |key| key.cy, f64::from(height) / 2.0);
        filters.push(format!(
            "[{video}]zoompan=z='{z}':x='clip(({cx})-iw/zoom/2,0,iw-iw/zoom)':y='clip(({cy})-ih/zoom/2,0,ih-ih/zoom)':d=1:s={width}x{height}:fps={FPS}[vzoom]"
        ));
        video = "vzoom".into();
    }
    match &mode {
        OutputMode::Mp4(encoding, _) => {
            if muted {
            } else if audio.is_empty() {
                filters.push("anullsrc=r=48000:cl=stereo[aout]".into());
            } else {
                filters.push(format!(
                    "{}amix=inputs={}:normalize=0,alimiter=limit=0.95:level=false:latency=true[aout]",
                    audio.join(""), audio.len()
                ));
            }
            if (encoding.width, encoding.height) != (width, height) || encoding.fps != FPS {
                filters.push(format!(
                    "[{video}]scale={}:{}:flags=lanczos,setsar=1,fps={}[vfinal]",
                    encoding.width, encoding.height, encoding.fps
                ));
                video = "vfinal".into();
            }
        }
        OutputMode::Png(_) => {
            filters.push(format!("[{video}]setpts=PTS-STARTPTS[vfinal]"));
            video = "vfinal".into();
        }
    }
    let mut graph = tempfile::NamedTempFile::new().map_err(crate::error)?;
    std::io::Write::write_all(&mut graph, filters.join(";").as_bytes()).map_err(crate::error)?;
    process
        .arg(filter_script_option(binary))
        .arg(graph.path())
        .args(["-map", &format!("[{video}]")]);
    match mode {
        OutputMode::Mp4(encoding, progress) => {
            if muted {
                process.arg("-an");
            } else {
                process.args(["-map", "[aout]", "-c:a", "aac", "-b:a", &format!("{}k", encoding.audio_kbps)]);
            }
            process.args(["-t", &seconds(end)]).args(encoding.video_args()).args(["-movflags", "+faststart", "-f", "mp4"]);
            run_with_progress(process.arg(output), end, progress)
        }
        OutputMode::Png(_) => {
            process.args(["-frames:v", "1", "-c:v", "png", "-pix_fmt", "rgb24", "-update", "1", "-f", "image2"]);
            checked(process.arg(output).output()).map(|_| ())
        }
    }
}

/// `atempo` chain for a playback speed; one stage accepts 0.5 to 2.
fn atempo(speed: f64) -> String {
    let mut rest = speed;
    let mut chain = String::new();
    while (rest - 1.0).abs() > 1e-9 {
        let step = rest.clamp(0.5, 2.0);
        chain.push_str(&format!(",atempo={step:.6}"));
        rest /= step;
    }
    chain
}

/// Centre and size of a region object's frame on the canvas at the clip's first frame.
#[derive(Clone, Copy, Debug)]
pub struct Rect {
    pub cx: f64,
    pub cy: f64,
    pub width: f64,
    pub height: f64,
}

fn region_rect(clip: &Clip, media: &Media, width: u32, height: u32) -> Rect {
    let fit = (f64::from(width) / f64::from(media.width)).min(f64::from(height) / f64::from(media.height));
    let at = clip.transform_offset;
    let (x, y, sx, sy) = clip.transform.as_ref().map_or((0.0, 0.0, fit, fit), |t| {
        (t.x.value(at), t.y.value(at), t.sx.value(at), t.sy.value(at))
    });
    Rect {
        cx: f64::from(width) / 2.0 + x,
        cy: f64::from(height) / 2.0 + y,
        width: f64::from(media.width) * sx.abs(),
        height: f64::from(media.height) * sy.abs(),
    }
}

/// Even-sized pixel rectangle `(x, y, w, h)` of a region, clipped to the canvas.
fn pixel_rect(rect: Rect, width: u32, height: u32) -> (u32, u32, u32, u32) {
    let even = |value: f64| ((value / 2.0).floor() * 2.0) as i64;
    let x0 = even(rect.cx - rect.width / 2.0).clamp(0, i64::from(width) - 4);
    let y0 = even(rect.cy - rect.height / 2.0).clamp(0, i64::from(height) - 4);
    let x1 = even(rect.cx + rect.width / 2.0).clamp(x0 + 4, i64::from(width));
    let y1 = even(rect.cy + rect.height / 2.0).clamp(y0 + 4, i64::from(height));
    (x0 as u32, y0 as u32, (x1 - x0) as u32, (y1 - y0) as u32)
}

pub struct ZoomRegion {
    pub start: u32,
    pub end: u32,
    pub rect: Rect,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ZoomKey {
    pub frame: u32,
    pub z: f64,
    pub cx: f64,
    pub cy: f64,
}

pub const MAX_ZOOM: f64 = 8.0;
const ZOOM_EASE: u32 = 15;

/// Camera keys for zoom regions; must match `zoomKeys` in project.ts.
pub fn zoom_keys(regions: &[ZoomRegion], width: u32, height: u32) -> Vec<ZoomKey> {
    let (w, h) = (f64::from(width), f64::from(height));
    let base = |frame| ZoomKey { frame, z: 1.0, cx: w / 2.0, cy: h / 2.0 };
    let mut sorted: Vec<&ZoomRegion> = regions.iter().collect();
    sorted.sort_by_key(|region| region.start);
    let mut kept: Vec<&ZoomRegion> = Vec::new();
    for region in sorted {
        if region.end > region.start && kept.last().is_none_or(|last| region.start >= last.end) {
            kept.push(region);
        }
    }
    let mut keys = Vec::new();
    for (index, region) in kept.iter().enumerate() {
        let ease = ((region.end - region.start) / 3).clamp(1, ZOOM_EASE);
        let z = (w / region.rect.width.max(1.0)).min(h / region.rect.height.max(1.0)).clamp(1.0, MAX_ZOOM);
        let target = |frame| ZoomKey { frame, z, cx: region.rect.cx, cy: region.rect.cy };
        if index == 0 || kept[index - 1].end != region.start {
            keys.push(base(region.start));
        }
        keys.push(target(region.start + ease));
        if kept.get(index + 1).is_some_and(|next| next.start == region.end) {
            keys.push(target(region.end));
        } else {
            keys.push(target(region.end - ease));
            keys.push(base(region.end));
        }
    }
    keys
}

/// FFmpeg expression of one camera value over `frame`, eased between keys and `rest` outside them.
fn zoom_expression(keys: &[ZoomKey], frame: &str, value: impl Fn(&ZoomKey) -> f64, rest: f64) -> String {
    let mut expression = format!("{rest:.4}");
    for pair in keys.windows(2).rev() {
        let (a, b) = (pair[0], pair[1]);
        let (va, vb) = (value(&a), value(&b));
        let span = f64::from(b.frame - a.frame).max(1.0);
        let segment = if (va - vb).abs() < 1e-6 {
            format!("{va:.4}")
        } else {
            let p = format!("(({frame}-{})/{span})", a.frame);
            format!("{va:.4}+({:.4})*{p}*{p}*(3-2*{p})", vb - va)
        };
        expression = format!("if(gte({frame},{})*lt({frame},{}),{segment},{expression})", a.frame, b.frame);
    }
    expression
}

/// FFmpeg 7 added `-/filter_complex <file>` and 9 removed `-filter_complex_script`; snapshot builds are new.
pub(crate) fn filter_script_option(binary: &Path) -> &'static str {
    let version = command(binary).arg("-version").output().map(|o| String::from_utf8_lossy(&o.stdout).into_owned());
    if version.is_ok_and(|text| ffmpeg_major(&text).is_some_and(|major| major < 7)) { "-filter_complex_script" } else { "-/filter_complex" }
}

pub fn ffmpeg_major(version: &str) -> Option<u32> {
    let token = version.strip_prefix("ffmpeg version ")?.split_whitespace().next()?;
    token.trim_start_matches('n').split(|c: char| !c.is_ascii_digit()).next()?.parse().ok()
}

/// Set by the user to stop the running export or engine download; cleared when the next one starts.
pub static CANCEL: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub const CANCELLED: &str = "Cancelled.";

pub fn cancelled() -> bool {
    CANCEL.load(std::sync::atomic::Ordering::SeqCst)
}

pub(crate) fn run_with_progress(process: &mut Command, frames: u32, report: &mut dyn FnMut(u8)) -> Result<(), String> {
    use std::io::{BufRead, BufReader, Read, Seek};
    use std::process::Stdio;
    if cancelled() { return Err(CANCELLED.into()); }
    let mut log = tempfile::tempfile().map_err(crate::error)?;
    let mut child = process.args(["-nostats", "-stats_period", "0.25", "-progress", "pipe:1"])
        .stdout(Stdio::piped())
        .stderr(Stdio::from(log.try_clone().map_err(crate::error)?))
        .spawn().map_err(crate::error)?;
    let total = u64::from(frames) * 1_000_000 / u64::from(FPS);
    let mut last = 0;
    for line in BufReader::new(child.stdout.take().unwrap()).lines().map_while(Result::ok) {
        // FFmpeg writes a progress block every 0.25 s, so cancelling takes effect within that time.
        if cancelled() {
            let _ = child.kill();
            let _ = child.wait();
            return Err(CANCELLED.into());
        }
        let Some(us) = line.strip_prefix("out_time_us=").and_then(|time| time.parse::<u64>().ok()) else { continue; };
        let percent = (us.min(total) * 100 / total).min(99) as u8;
        if percent > last {
            last = percent;
            report(percent);
        }
    }
    let status = child.wait().map_err(crate::error)?;
    if cancelled() { return Err(CANCELLED.into()); }
    let mut stderr = Vec::new();
    if !status.success() {
        log.rewind().map_err(crate::error)?;
        log.read_to_end(&mut stderr).map_err(crate::error)?;
    }
    checked(Ok(Output { status, stderr, stdout: Vec::new() })).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cursor_smoothing_preserves_clicks_gaps_and_scaled_hotspot() {
        let event = |ms: u64, x, buttons| CursorEvent { ns: ms * 1_000_000, x, y: 0.5, visible: true, buttons };
        let mut events = [event(0, 0.25, 0), event(20, 0.75, 0), event(40, 0.25, 0)];
        let smoothed = smooth_cursor(&events, 1);
        assert_eq!(smoothed.x, 0.5);
        assert_eq!(cursor_position(Some(&smoothed), 100, 100, 2.0), (46, 48));
        events[1].buttons = 1;
        assert_eq!(smooth_cursor(&events, 1).x, 0.75);
        events[1].buttons = 0;
        events[2].ns = 200_000_000;
        assert_eq!(smooth_cursor(&events, 1).x, 0.75);
    }

    #[test]
    fn reads_ffmpeg_major_versions() {
        assert_eq!(ffmpeg_major("ffmpeg version 9.1-essentials_build-www.gyan.dev Copyright"), Some(9));
        assert_eq!(ffmpeg_major("ffmpeg version 6.0 Copyright (c) 2000-2023"), Some(6));
        assert_eq!(ffmpeg_major("ffmpeg version n7.1.1 Copyright"), Some(7));
        assert_eq!(ffmpeg_major("ffmpeg version N-122320-g38e89fe502 Copyright"), None);
        assert_eq!(ffmpeg_major("garbage"), None);
    }

    #[test]
    fn graphic_metadata_roundtrips_and_validates() {
        let graphic = serde_json::json!({
            "kind": "text", "text": "첫 줄\nSecond line", "fontSize": 88,
            "align": "left", "color": "#8d72df"
        });
        let decoded: Graphic = serde_json::from_value(graphic.clone()).unwrap();
        assert!(decoded.valid());
        assert_eq!(serde_json::to_value(decoded).unwrap(), graphic);
        let bad: Graphic = serde_json::from_value(serde_json::json!({
            "kind": "text", "text": " ", "fontSize": 88, "align": "left", "color": "#8d72df"
        }))
        .unwrap();
        assert!(!bad.valid());
    }

    #[test]
    fn ffmpeg_composites_crop_rotation_and_animated_scale() {
        let Some(engine) = std::env::var_os("CAPSTUDIO_TEST_FFMPEG_DIR").map(PathBuf::from) else {
            return;
        };
        let ffmpeg = engine.join(format!("ffmpeg{}", std::env::consts::EXE_SUFFIX));
        let folder = tempfile::tempdir().unwrap();
        let foreground = folder.path().join("red.mp4");
        let backdrop = folder.path().join("blue.mp4");
        for (color, dimensions, path) in [
            ("red", "80x40", &foreground),
            ("blue", "160x120", &backdrop),
        ] {
            checked(
                command(&ffmpeg)
                    .args([
                        "-v",
                        "error",
                        "-f",
                        "lavfi",
                        "-i",
                        &format!("color={color}:s={dimensions}:r=30:d=1.1"),
                        "-c:v",
                        "libx264",
                    ])
                    .arg(path)
                    .output(),
            )
            .unwrap();
        }
        let mut project: Project = serde_json::from_value(serde_json::json!({
            "version": 1, "title": "Canvas effects", "size": "720", "canvas": [160, 120],
            "muted": [false, false],
            "media": [
                {"id": "red", "name": "Red", "path": foreground, "kind": "video", "frames": 33, "audio": false, "width": 80, "height": 40},
                {"id": "blue", "name": "Blue", "path": backdrop, "kind": "video", "frames": 33, "audio": false, "width": 160, "height": 120}
            ],
            "clips": [
                {"id": "top", "mediaId": "red", "track": 0, "start": 0, "sourceIn": 0,
                 "length": 33, "volume": 100, "rotation": 90.0,
                 "crop": {"left": 5000, "top": 0, "right": 0, "bottom": 0},
                 "transform": {
                    "x": {"initial": -20, "steps": [{"start": 0, "end": 1, "value": 20}]},
                    "y": {"initial": 0, "steps": []},
                    "sx": {"initial": 0.5, "steps": [{"start": 0, "end": 1, "value": 1}]},
                    "sy": {"initial": 0.5, "steps": [{"start": 0, "end": 1, "value": 1}]}
                 }},
                {"id": "bottom", "mediaId": "blue", "track": 1, "start": 0, "sourceIn": 0, "length": 33, "volume": 100}
            ]
        })).unwrap();
        let output = folder.path().join("canvas.mp4");
        render(&ffmpeg, &project, &output).unwrap();
        let pixel = |at: &str, x, y| {
            checked(
                command(&ffmpeg)
                    .args(["-v", "error", "-ss", at, "-i"])
                    .arg(&output)
                    .args([
                        "-frames:v",
                        "1",
                        "-vf",
                        &format!("format=rgb24,crop=1:1:{x}:{y}"),
                        "-f",
                        "rawvideo",
                        "-pix_fmt",
                        "rgb24",
                        "pipe:1",
                    ])
                    .output(),
            )
            .unwrap()
            .stdout
        };
        let early_inside = pixel("0", 60, 70);
        let early_cropped = pixel("0", 60, 50);
        let late_inside = pixel("1", 114, 87);
        let late_outside = pixel("1", 78, 85);
        assert!(early_inside[0] > 200, "{early_inside:?}");
        assert!(early_cropped[2] > 200, "{early_cropped:?}");
        assert!(late_inside[0] > 200, "{late_inside:?}");
        assert!(late_outside[2] > 200, "{late_outside:?}");
        let roundtrip: Project =
            serde_json::from_slice(&serde_json::to_vec(&project).unwrap()).unwrap();
        assert_eq!(roundtrip.clips[0].rotation, 90.0);
        assert_eq!(roundtrip.clips[0].crop.unwrap().left, 5000);
        project.clips[0].crop.as_mut().unwrap().right = 5000;
        assert!(project.validate().is_err());
        project.clips[0].crop = None;
        project.clips[0].rotation = 181.0;
        assert!(project.validate().is_err());

        let top = &mut project.clips[0];
        top.rotation = 0.0;
        top.transform = Some(Transform {
            x: Curve { initial: -24.0, steps: vec![] },
            y: Curve { initial: 0.0, steps: vec![] },
            sx: Curve { initial: 0.75, steps: vec![] },
            sy: Curve { initial: 0.75, steps: vec![] },
        });
        top.morph = Some(Morph {
            start: 3,
            frames: 27,
            keys: vec![MorphKey {
                frame: 27,
                x: 26.0,
                y: 0.0,
                sx: 1.0,
                sy: 1.0,
                rotation: 90.0,
                crop: Crop { left: 5000, ..Crop::default() },
            }],
        });
        let restored: Project =
            serde_json::from_slice(&serde_json::to_vec(&project).unwrap()).unwrap();
        assert_eq!(restored.clips[0].morph.as_ref().unwrap().keys[0].frame, 27);
        render(&ffmpeg, &restored, &output).unwrap();
        let early = pixel("0", 41, 60);
        let middle = pixel("0.57", 82, 67);
        let late = pixel("1.06", 106, 77);
        let cropped = pixel("1.06", 106, 46);
        assert!(early[0] > 200, "early {early:?}");
        assert!(middle[0] > 200, "middle {middle:?}");
        assert!(late[0] > 200, "late {late:?}");
        assert!(cropped[2] > 200, "cropped {cropped:?}");
        project.clips[0].morph.as_mut().unwrap().keys[0].frame = 28;
        assert!(project.validate().is_err());
        project.clips[0].morph = None;
        render(&ffmpeg, &project, &output).unwrap();
        assert!(pixel("1.06", 41, 60)[0] > 200);
    }

    #[test]
    fn ffmpeg_renders_keyframes_and_fades() {
        let Some(engine) = std::env::var_os("CAPSTUDIO_TEST_FFMPEG_DIR").map(PathBuf::from) else {
            return;
        };
        let ffmpeg = engine.join(format!("ffmpeg{}", std::env::consts::EXE_SUFFIX));
        let folder = tempfile::tempdir().unwrap();
        let project: Project =
            if let Some(path) = std::env::var_os("CAPSTUDIO_TEST_MOTION_PROJECT") {
                serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
            } else {
                let image = folder.path().join("shape.png");
                checked(command(&ffmpeg).args([
                "-v", "error", "-f", "lavfi", "-i",
                "color=0x8d72df:s=512x288,format=rgba,pad=1280:720:384:216:color=black@0",
                "-frames:v", "1", "-update", "1",
            ]).arg(&image).output()).unwrap();
                serde_json::from_value(serde_json::json!({
                    "version": 1, "title": "Motion and fades", "size": "1080", "muted": [false],
                    "media": [{
                        "id": "shape", "name": "Rectangle", "path": "", "kind": "object",
                        "frames": 150, "audio": false, "width": 1280, "height": 720,
                        "graphic": {"kind": "rectangle", "color": "#8d72df"},
                        "objectPng": STANDARD.encode(std::fs::read(image).unwrap())
                    }],
                    "clips": [{
                        "id": "clip", "mediaId": "shape", "track": 0, "start": 0, "sourceIn": 0,
                        "length": 150, "volume": 100, "fadeIn": 30, "fadeOut": 30,
                        "transform": {
                            "x": {"initial": -400, "steps": [{"start": 0, "end": 1, "value": 400}]},
                            "y": {"initial": 0, "steps": []},
                            "sx": {"initial": 1.5, "steps": [{"start": 0, "end": 1, "value": 1}]},
                            "sy": {"initial": 1.5, "steps": []}
                        }
                    }],
                }))
                .unwrap()
            };
        project.validate().unwrap();
        assert!(project.media[0].graphic.as_ref().unwrap().valid());
        let roundtrip: Project =
            serde_json::from_slice(&serde_json::to_vec(&project).unwrap()).unwrap();
        assert_eq!(roundtrip.clips[0].fade_in, 30);
        assert_eq!(roundtrip.clips[0].fade_out, 30);
        let output = folder.path().join("motion.mp4");
        render(&ffmpeg, &roundtrip, &output).unwrap();
        let sample = |at: &str, x, y| {
            checked(
                command(&ffmpeg)
                    .args(["-v", "error", "-ss", at, "-i"])
                    .arg(&output)
                    .args([
                        "-frames:v",
                        "1",
                        "-vf",
                        &format!("format=rgb24,crop=1:1:{x}:{y}"),
                        "-f",
                        "rawvideo",
                        "-pix_fmt",
                        "rgb24",
                        "pipe:1",
                    ])
                    .output(),
            )
            .unwrap()
            .stdout[2]
        };
        assert!(sample("0", 560, 540) < 10);
        assert!((75..155).contains(&sample("0.5", 960, 540)));
        assert!(sample("1", 1360, 540) > 170);
        assert!(sample("1", 700, 540) < 10);
        assert!((75..155).contains(&sample("4.46666", 1360, 540)));
        assert!(sample("4.96666", 1360, 540) < 10);
    }

    #[test]
    fn ffmpeg_composites_independent_cursor_motion() {
        let Some(engine) = std::env::var_os("CAPSTUDIO_TEST_FFMPEG_DIR").map(PathBuf::from) else {
            return;
        };
        let ffmpeg = engine.join(format!("ffmpeg{}", std::env::consts::EXE_SUFFIX));
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("cursor.jsonl");
        let output = folder.path().join("cursor.mp4");
        std::fs::write(
            &file,
            concat!(
                "{\"version\":1,\"units\":\"normalized\"}\n",
                "{\"ns\":0,\"x\":0.25,\"y\":0.25,\"visible\":true,\"buttons\":0}\n",
                "{\"ns\":400000000,\"x\":0.75,\"y\":0.5,\"visible\":true,\"buttons\":1}\n",
                "{\"ns\":800000000,\"x\":0.75,\"y\":0.5,\"visible\":false,\"buttons\":0}\n",
            ),
        )
        .unwrap();
        let project = Project {
            version: 1,
            title: "Cursor movement".into(),
            size: "720".into(),
            canvas: Some([192, 108]),
            muted: vec![false],
            track_modes: Vec::new(),
            track_names: Vec::new(),
            media: vec![Media {
                id: "arrow".into(),
                name: "Cursor".into(),
                path: file,
                kind: Kind::Cursor,
                frames: 30,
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
            }],
            clips: vec![Clip {
                id: "clip".into(),
                media_id: "arrow".into(),
                track: 0,
                start: 0,
                source_in: 0,
                length: 30,
                volume: 100,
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
        render(&ffmpeg, &project, &output).unwrap();
        let pixel = |at, filter| {
            checked(
                command(&ffmpeg)
                    .args(["-v", "error", "-ss", at, "-i"])
                    .arg(&output)
                    .args([
                        "-frames:v",
                        "1",
                        "-vf",
                        filter,
                        "-f",
                        "rawvideo",
                        "-pix_fmt",
                        "rgb24",
                        "pipe:1",
                    ])
                    .output(),
            )
            .unwrap()
            .stdout[0]
        };
        assert!(pixel("0.20", "format=rgb24,crop=1:1:52:36") > 180);
        assert!(pixel("0.55", "format=rgb24,crop=1:1:148:63") > 180);
        assert!(pixel("0.90", "format=rgb24,crop=1:1:148:63") < 35);
    }

    #[test]
    fn ffmpeg_renders_transitions_between_adjacent_clips() {
        let Some(engine) = std::env::var_os("CAPSTUDIO_TEST_FFMPEG_DIR").map(PathBuf::from) else {
            return;
        };
        let ffmpeg = engine.join(format!("ffmpeg{}", std::env::consts::EXE_SUFFIX));
        let folder = tempfile::tempdir().unwrap();
        for (name, color) in [("red", "red"), ("blue", "blue")] {
            checked(command(&ffmpeg).args([
                "-v", "error", "-f", "lavfi", "-i", &format!("color={color}:s=320x180:r=30:d=2"),
                "-pix_fmt", "yuv420p",
            ]).arg(folder.path().join(format!("{name}.mp4"))).output()).unwrap();
        }
        let media = |id: &str| serde_json::json!({
            "id": id, "name": id, "path": folder.path().join(format!("{id}.mp4")), "kind": "video",
            "frames": 60, "audio": false, "width": 320, "height": 180
        });
        let sample = |output: &Path, at: &str, x: u32| {
            checked(command(&ffmpeg).args(["-v", "error", "-ss", at, "-i"]).arg(output).args([
                "-frames:v", "1", "-vf", &format!("format=rgb24,crop=1:1:{x}:360"),
                "-f", "rawvideo", "-pix_fmt", "rgb24", "pipe:1",
            ]).output()).unwrap().stdout
        };
        for kind in ["fade", "fadeblack", "wipeleft", "slideleft", "circleopen", "dissolve", "zoomin"] {
            let project: Project = serde_json::from_value(serde_json::json!({
                "version": 1, "title": "Transition", "size": "720", "muted": [false],
                "media": [media("red"), media("blue")],
                "clips": [
                    {"id": "a", "mediaId": "red", "track": 0, "start": 0, "sourceIn": 0, "length": 60, "volume": 100},
                    {"id": "b", "mediaId": "blue", "track": 0, "start": 60, "sourceIn": 0, "length": 60, "volume": 100,
                     "transition": {"kind": kind, "frames": 30}}
                ]
            })).unwrap();
            project.validate().unwrap();
            let output = folder.path().join(format!("{kind}.mp4"));
            render(&ffmpeg, &project, &output).unwrap();
            let before = sample(&output, "1.0", 640);
            let after = sample(&output, "3.0", 640);
            assert!(before[0] > 200 && before[2] < 60, "{kind} before {before:?}");
            assert!(after[2] > 200 && after[0] < 60, "{kind} after {after:?}");
            let (left, middle, right) = (sample(&output, "2.0", 100), sample(&output, "2.0", 640), sample(&output, "2.0", 1180));
            eprintln!("{kind}: left {left:?} middle {middle:?} right {right:?}");
            if kind == "fade" {
                assert!((90..170).contains(&middle[0]) && (90..170).contains(&middle[2]), "fade {middle:?}");
                let png = save_frame_image(&ffmpeg, &project, 52, folder.path()).unwrap();
                let frame = sample(&png, "0", 640);
                assert!(frame[0] > 100 && frame[2] > 20, "snapshot cut-front fade {frame:?}");
            }
        }
        // A single clip with both front and back transitions fades in at the start and out at the end.
        let project: Project = serde_json::from_value(serde_json::json!({
            "version": 1, "title": "Lone", "size": "720", "muted": [false], "media": [media("blue")],
            "clips": [{"id": "b", "mediaId": "blue", "track": 0, "start": 0, "sourceIn": 0, "length": 60,
                       "volume": 100, "transition": {"kind": "fade", "frames": 20}, "transitionOut": {"kind": "fade", "frames": 20}}]
        })).unwrap();
        let output = folder.path().join("lone.mp4");
        render(&ffmpeg, &project, &output).unwrap();
        assert!(sample(&output, "0.25", 640)[2] < 180 && sample(&output, "1.0", 640)[2] > 200 && sample(&output, "1.8", 640)[2] < 180);
        let mut invalid = project.clone();
        invalid.clips[0].transition = Some(Transition { kind: "fade", option: None, frames: 61 });
        assert!(invalid.validate().is_err());
    }

    #[test]
    fn ffmpeg_renders_every_transition_choice() {
        let Some(engine) = std::env::var_os("CAPSTUDIO_TEST_FFMPEG_DIR").map(PathBuf::from) else {
            return;
        };
        let ffmpeg = engine.join(format!("ffmpeg{}", std::env::consts::EXE_SUFFIX));
        let folder = tempfile::tempdir().unwrap();
        // Optional folder for mid-transition frames to inspect by eye.
        let sheet = std::env::var_os("CAPSTUDIO_TEST_TRANSITION_FRAMES").map(PathBuf::from);
        for color in ["red", "blue", "lime"] {
            checked(command(&ffmpeg).args([
                "-v", "error", "-f", "lavfi", "-i", &format!("color={color}:s=320x180:r=30:d=2"), "-pix_fmt", "yuv420p",
            ]).arg(folder.path().join(format!("{color}.mp4"))).output()).unwrap();
        }
        let media = |id: &str| serde_json::json!({
            "id": id, "name": id, "path": folder.path().join(format!("{id}.mp4")), "kind": "video",
            "frames": 60, "audio": false, "width": 320, "height": 180
        });
        let sample = |output: &Path, at: &str| {
            checked(command(&ffmpeg).args(["-v", "error", "-ss", at, "-i"]).arg(output).args([
                "-frames:v", "1", "-vf", "format=rgb24,crop=1:1:640:360", "-f", "rawvideo", "-pix_fmt", "rgb24", "pipe:1",
            ]).output()).unwrap().stdout
        };
        for transition in crate::transitions::every_choice() {
            let name = format!("{}-{}", transition.kind, transition.option.unwrap_or("default"));
            let value = serde_json::to_value(transition).unwrap();
            let project: Project = serde_json::from_value(serde_json::json!({
                "version": 1, "title": "Transition", "size": "720", "muted": [false, false],
                "media": [media("red"), media("blue"), media("lime")],
                "clips": [
                    {"id": "a", "mediaId": "red", "track": 0, "start": 0, "sourceIn": 0, "length": 60, "volume": 100},
                    {"id": "b", "mediaId": "blue", "track": 0, "start": 60, "sourceIn": 0, "length": 60, "volume": 100, "transition": value},
                    {"id": "c", "mediaId": "lime", "track": 1, "start": 120, "sourceIn": 0, "length": 60, "volume": 100,
                     "transition": value, "transitionOut": value}
                ]
            })).unwrap();
            project.validate().unwrap();
            let output = folder.path().join(format!("{name}.mp4"));
            render(&ffmpeg, &project, &output).unwrap_or_else(|error| panic!("{name}: {error}"));
            let (red, blue, lime) = (sample(&output, "1.0"), sample(&output, "3.0"), sample(&output, "5.0"));
            assert!(red[0] > 200 && red[2] < 60, "{name} before {red:?}");
            assert!(blue[2] > 200 && blue[0] < 60, "{name} after {blue:?}");
            assert!(lime[1] > 200 && lime[0] < 60, "{name} lone clip {lime:?}");
            if let Some(sheet) = &sheet {
                checked(command(&ffmpeg).args(["-v", "error", "-y", "-ss", "2.0", "-i"]).arg(&output)
                    .args(["-frames:v", "1", "-vf", "scale=320:180"]).arg(sheet.join(format!("{name}.png"))).output()).unwrap();
            }
        }
    }

    #[test]
    fn ffmpeg_separates_audio_and_saves_playhead_png() {
        let Some(engine) = std::env::var_os("CAPSTUDIO_TEST_FFMPEG_DIR").map(PathBuf::from) else {
            return;
        };
        let ffmpeg = engine.join(format!("ffmpeg{}", std::env::consts::EXE_SUFFIX));
        let folder = tempfile::tempdir().unwrap();
        let input = folder.path().join("source.mp4");
        checked(command(&ffmpeg).args([
            "-v", "error", "-f", "lavfi", "-i", "color=c=red:s=160x120:r=30:d=3,drawbox=c=blue:t=fill:enable='gte(t,1.5)'",
            "-f", "lavfi", "-i", "aevalsrc='0.6*((gte(t,0.5)*lt(t,1))+(gte(t,2)*lt(t,2.5)))*sin(880*PI*t)':s=48000:d=3",
            "-c:v", "libx264", "-pix_fmt", "yuv420p", "-c:a", "aac", "-shortest",
        ]).arg(&input).output()).unwrap();

        let wave = checked(command(&ffmpeg).args(["-v", "error", "-i"]).arg(&input)
            .args(["-filter_complex", &waveform_filter(90, false), "-frames:v", "1", "-f", "rawvideo", "-pix_fmt", "rgba", "pipe:1"])
            .output()).unwrap().stdout;
        assert_eq!(wave.len(), 1024 * 52 * 4);
        let alpha = |x: usize, y: usize| wave[(y * 1024 + x) * 4 + 3];
        assert_eq!(alpha(240, 0), 0);
        assert!(alpha(240, 51) > 0 && alpha(240, 40) > 0);
        assert_eq!(alpha(45, 40), 0);
        let detail = read_audio_peaks(&ffmpeg, &input, 0, 90, 1440, false).unwrap();
        assert_eq!(detail.len(), 1440);
        assert!(detail[24..200].iter().all(|&peak| peak <= 1));
        assert!(detail[270..440].iter().any(|&peak| peak > 30));
        let trimmed = read_audio_peaks(&ffmpeg, &input, 60, 24, 384, false).unwrap();
        assert!(trimmed[30..200].iter().any(|&peak| peak > 30));
        assert!(trimmed[280..].iter().all(|&peak| peak <= 1));
        assert!(read_audio_peaks(&ffmpeg, &input, 0, FPS, 2049, false).is_err());

        let noisy = folder.path().join("noisy.wav");
        checked(command(&ffmpeg).args([
            "-v", "error", "-f", "lavfi",
            "-i", "aevalsrc='0.12*(random(0)*2-1)+0.6*(gte(t,2.5)*lt(t,3.0))*sin(880*PI*t)':s=48000:d=4",
        ]).arg(&noisy).output()).unwrap();
        let raw_noisy = read_audio_peaks(&ffmpeg, &noisy, 60, 45, 360, false).unwrap();
        let denoised = read_audio_peaks(&ffmpeg, &noisy, 60, 45, 360, true).unwrap();
        assert_eq!(denoised.len(), 360);
        let sum = |slice: &[u8]| slice.iter().map(|&v| u32::from(v)).sum::<u32>();
        assert!(sum(&denoised[..100]) < sum(&raw_noisy[..100]));
        assert!(denoised[140..220].iter().any(|&peak| peak > 30));
        let denoised_overview = checked(command(&ffmpeg).args(["-v", "error", "-i"]).arg(&noisy)
            .args(["-filter_complex", &waveform_filter(120, true), "-frames:v", "1", "-f", "rawvideo", "-pix_fmt", "rgba", "pipe:1"])
            .output()).unwrap().stdout;
        assert_eq!(denoised_overview.len(), 1024 * 52 * 4);

        let mut project: Project = serde_json::from_value(serde_json::json!({
            "version": 1, "title": "Snapshot", "size": "720", "canvas": [160, 120], "muted": [false, false],
            "media": [{"id": "source", "name": "AV", "path": input, "kind": "video",
                       "frames": 90, "audio": true, "width": 160, "height": 120}],
            "clips": [{"id": "av", "mediaId": "source", "track": 0, "start": 1, "sourceIn": 4, "length": 80,
                       "volume": 73, "fadeOut": 10, "audioEffects": {"fadeIn": 6}}]
        })).unwrap();
        let sound = |file: &Path| checked(command(&ffmpeg).args(["-v", "error", "-i"]).arg(file)
            .args(["-ss", "0.55", "-t", "0.2", "-vn", "-ac", "1", "-f", "s16le", "pipe:1"])
            .output()).unwrap().stdout;
        let original = folder.path().join("original.mp4");
        render(&ffmpeg, &project, &original).unwrap();
        let mut audio = project.clips[0].clone();
        audio.id = "audio".into();
        audio.track = 1;
        audio.stream = Some(ClipStream::Audio);
        audio.fade_out = 0;
        project.clips.push(audio);
        project.clips[0].audio_effects = None;
        project.clips[0].stream = Some(ClipStream::Video);
        let split = folder.path().join("split.mp4");
        render(&ffmpeg, &project, &split).unwrap();
        let original_sound = sound(&original);
        assert!(original_sound.iter().any(|&part| part != 0));
        assert_eq!(sound(&split), original_sound);
        project.muted[1] = true;
        render(&ffmpeg, &project, &split).unwrap();
        assert!(sound(&split).iter().all(|&part| part == 0));

        // Verify MuteVideo (audio only) and MuteAudio (video only) track modes.
        project.muted[1] = false;
        project.track_modes = vec![TrackMode::MuteAudio, TrackMode::MuteVideo];
        render(&ffmpeg, &project, &split).unwrap();
        assert_eq!(sound(&split), original_sound);
        project.track_modes = vec![TrackMode::MuteVideo, TrackMode::MuteAudio];
        render(&ffmpeg, &project, &split).unwrap();
        assert!(sound(&split).iter().all(|&part| part == 0));
        assert!(save_frame_image(&ffmpeg, &project, 1, folder.path()).is_ok());
        project.track_modes = vec![TrackMode::Active, TrackMode::Active];

        let pixel = |frame| {
            let path = save_frame_image(&ffmpeg, &project, frame, folder.path()).unwrap();
            let png = std::fs::read(&path).unwrap();
            assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
            assert_eq!(&png[16..24], &[0, 0, 0, 160, 0, 0, 0, 120]);
            let bytes = checked(command(&ffmpeg).args(["-v", "error", "-i"]).arg(&path)
                .args(["-frames:v", "1", "-vf", "crop=1:1:80:60", "-f", "rawvideo", "-pix_fmt", "rgb24", "pipe:1"])
                .output()).unwrap().stdout;
            (path, bytes)
        };
        assert!(pixel(1).1[0] > 200);
        let (first_path, blue) = pixel(61);
        assert!(blue[2] > 200, "{blue:?}");
        let (second_path, second_blue) = pixel(61);
        assert_ne!(first_path, second_path);
        assert_eq!(blue, second_blue);
        assert!(pixel(81).1.iter().all(|&component| component < 10));
    }

    #[test]
    fn ffmpeg_composites_a_transparent_library_icon() {
        let Some(engine) = std::env::var_os("CAPSTUDIO_TEST_FFMPEG_DIR").map(PathBuf::from) else { return; };
        let ffmpeg = engine.join(format!("ffmpeg{}", std::env::consts::EXE_SUFFIX));
        let ffprobe = engine.join(format!("ffprobe{}", std::env::consts::EXE_SUFFIX));
        let folder = tempfile::tempdir().unwrap();
        let icon = folder.path().join("icon.png");
        let blue = folder.path().join("blue.png");
        for (path, filter) in [
            (&icon, "color=black:s=160x120,format=rgba,geq=r=255:g=0:b=0:a='255*between(X,50,110)*between(Y,30,90)'"),
            (&blue, "color=blue:s=160x120"),
        ] {
            checked(command(&ffmpeg).args(["-v","error","-f","lavfi","-i",filter,"-frames:v","1","-update","1"])
                .arg(path).output()).unwrap();
        }
        let icon = probe(&ffprobe, &icon, "icon".into()).unwrap();
        assert!(icon.alpha);
        let blue = probe(&ffprobe, &blue, "blue".into()).unwrap();
        let project: Project = serde_json::from_value(serde_json::json!({
            "version":1, "title":"Icon", "size":"720", "canvas":[160,120], "muted":[false,false],
            "media":[icon,blue],
            "clips":[
                {"id":"top","mediaId":"icon","track":0,"start":0,"sourceIn":0,"length":5,"volume":100},
                {"id":"bottom","mediaId":"blue","track":1,"start":0,"sourceIn":0,"length":5,"volume":100}
            ]
        })).unwrap();
        let png = save_frame_image(&ffmpeg, &project, 1, folder.path()).unwrap();
        let rgb = checked(command(&ffmpeg).args(["-v","error","-i"]).arg(png)
            .args(["-frames:v","1","-f","rawvideo","-pix_fmt","rgb24","pipe:1"]).output()).unwrap().stdout;
        assert!(rgb[(60*160+80)*3] > 200);
        assert!(rgb[(60*160+10)*3+2] > 200);
    }

    #[test]
    fn audio_effects_filters_and_json() {
        let fx = AudioEffects { fade_in: 30, fade_out: 15, denoise: true };
        assert_eq!(
            audio_effect_filters(&fx, 90),
            ",afftdn=nr=12:nf=-30:tn=1,afade=t=in:st=0:d=1.000000,afade=t=out:st=2.500000:d=0.500000"
        );
        assert_eq!(audio_effect_filters(&AudioEffects::default(), 90), "");
        let json = serde_json::to_string(&fx).unwrap();
        assert_eq!(json, r#"{"fadeIn":30,"fadeOut":15,"denoise":true}"#);
        let only: AudioEffects = serde_json::from_str(r#"{"denoise":true}"#).unwrap();
        assert!(only.denoise && only.fade_in == 0 && only.fade_out == 0);
    }

    #[test]
    fn validates_track_overlap_and_source_bounds() {
        let media = Media {
            id: "m".into(),
            name: "Video".into(),
            path: std::env::temp_dir().join("source.mp4"),
            kind: Kind::Video,
            frames: 100,
            audio: true,
            width: 1280,
            height: 720,
            thumbnail: None,
            alpha: false,
            waveform: None,
            object_png: None,
            graphic: None,
            cursor_events: None,
            group: None,
            missing: false,
            camtasia_stream: None,
        };
        let mut project = Project {
            version: 1,
            title: "Edit".into(),
            size: "720".into(),
            muted: vec![false; 3],
            track_modes: Vec::new(),
            track_names: Vec::new(),
            canvas: None,
            media: vec![media],
            clips: vec![
                Clip {
                    id: "a".into(),
                    media_id: "m".into(),
                    track: 1,
                    start: 0,
                    source_in: 20,
                    length: 40,
                    volume: 100,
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
                },
                Clip {
                    id: "b".into(),
                    media_id: "m".into(),
                    track: 1,
                    start: 40,
                    source_in: 0,
                    length: 20,
                    volume: 100,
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
                },
            ],
        };
        assert!(project.validate().is_ok());
        project.clips[1].start = 39;
        assert!(project.validate().is_err());
        project.clips[1].track = 0;
        assert!(project.validate().is_ok());
        // No upper track limit; clips must still sit on an existing track.
        project.muted = vec![false; 100];
        project.clips[1].track = 99;
        assert!(project.validate().is_ok());
        project.clips[1].track = 100;
        assert!(project.validate().is_err());
        project.clips[1].track = 0;
        project.clips[1].audio_effects = Some(AudioEffects { fade_in: 19, fade_out: 0, denoise: true });
        assert!(project.validate().is_ok());
        project.clips[1].audio_effects = Some(AudioEffects { fade_in: 20, fade_out: 0, denoise: false });
        assert!(project.validate().is_err());
        project.media[0].audio = false;
        project.clips[1].audio_effects = Some(AudioEffects { denoise: true, ..Default::default() });
        assert!(project.validate().is_err());
        project.media[0].audio = true;
        project.clips[1].audio_effects = None;
        project.clips[1].source_in = 81;
        assert!(project.validate().is_err());
        project.clips[1].source_in = 0;
        project.media[0].id = "../escape".into();
        project
            .clips
            .iter_mut()
            .for_each(|clip| clip.media_id = "../escape".into());
        assert!(project.validate().is_err());
    }

    #[test]
    fn ffmpeg_exports_mixed_tracks_and_transparent_objects() {
        let Some(engine) = std::env::var_os("CAPSTUDIO_TEST_FFMPEG_DIR").map(PathBuf::from) else {
            return;
        };
        let binary = engine.join(format!("ffmpeg{}", std::env::consts::EXE_SUFFIX));
        let probe_binary = engine.join(format!("ffprobe{}", std::env::consts::EXE_SUFFIX));
        let folder = tempfile::tempdir().unwrap();
        let blue = folder.path().join("blue.mp4");
        let red = folder.path().join("red.png");
        let tone = folder.path().join("tone.wav");
        let overlay = folder.path().join("overlay.png");
        let output = folder.path().join("composite.mp4");
        let generate = |args: &[&str], output: &Path| {
            checked(
                command(&binary)
                    .args(["-hide_banner", "-loglevel", "error", "-y"])
                    .args(args)
                    .arg(output)
                    .output(),
            )
            .unwrap();
        };
        generate(
            &[
                "-f",
                "lavfi",
                "-i",
                "color=blue:s=192x108:r=30:d=1",
                "-c:v",
                "libx264",
                "-pix_fmt",
                "yuv420p",
            ],
            &blue,
        );
        generate(
            &[
                "-f",
                "lavfi",
                "-i",
                "color=red:s=192x108",
                "-frames:v",
                "1",
                "-update",
                "1",
            ],
            &red,
        );
        generate(
            &["-f", "lavfi", "-i", "sine=frequency=440:duration=1.5"],
            &tone,
        );
        generate(
            &[
                "-f",
                "lavfi",
                "-i",
                "color=red:s=96x54,format=rgba,pad=192:108:48:27:color=black@0",
                "-frames:v",
                "1",
                "-update",
                "1",
            ],
            &overlay,
        );
        let source = |path: &Path, id: &str| probe(&probe_binary, path, id.into()).unwrap();
        let mut object = source(&overlay, "o");
        object.kind = Kind::Object;
        object.path.clear();
        object.object_png = Some(STANDARD.encode(std::fs::read(&overlay).unwrap()));
        let edit = Project {
            version: 1,
            title: "Mixed media".into(),
            size: "720".into(),
            muted: vec![false; 3],
            track_modes: Vec::new(),
            track_names: Vec::new(),
            canvas: None,
            media: vec![
                source(&blue, "v"),
                source(&red, "i"),
                source(&tone, "a"),
                object,
            ],
            clips: vec![
                Clip {
                    id: "1".into(),
                    media_id: "v".into(),
                    track: 2,
                    start: 0,
                    source_in: 0,
                    length: 30,
                    volume: 100,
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
                },
                Clip {
                    id: "2".into(),
                    media_id: "o".into(),
                    track: 0,
                    start: 12,
                    source_in: 0,
                    length: 12,
                    volume: 100,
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
                },
                Clip {
                    id: "3".into(),
                    media_id: "i".into(),
                    track: 2,
                    start: 30,
                    source_in: 0,
                    length: 15,
                    volume: 100,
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
                },
                Clip {
                    id: "4".into(),
                    media_id: "a".into(),
                    track: 1,
                    start: 0,
                    source_in: 0,
                    length: 45,
                    volume: 60,
                    transform: None,
                    transform_offset: 0.0,
                    fade_in: 0,
                    fade_out: 0,
                    crop: None,
                    rotation: 0.0,
                    // Exercise the audio effect filters through a real FFmpeg export.
                    audio_effects: Some(AudioEffects { fade_in: 10, fade_out: 10, denoise: true }),
                    transition: None,
transition_out: None,
                    morph: None,
                    stream: None,
                    speed: None,
                    cursor_fx: None,
                mask: None,
                },
            ],
        };
        let saved = serde_json::to_vec(&edit).unwrap();
        let reopened: Project = serde_json::from_slice(&saved).unwrap();
        std::fs::remove_file(&overlay).unwrap();
        render(&binary, &reopened, &output).unwrap();
        let rendered = source(&output, "out");
        assert_eq!(
            (rendered.width, rendered.height, rendered.frames),
            (1280, 720, 45)
        );
        assert!(rendered.audio);
        let sample = |at: &str, pixel: &str| {
            checked(
                command(&binary)
                    .args(["-v", "error", "-ss", at, "-i"])
                    .arg(&output)
                    .args([
                        "-frames:v",
                        "1",
                        "-vf",
                        pixel,
                        "-f",
                        "rawvideo",
                        "-pix_fmt",
                        "rgb24",
                        "pipe:1",
                    ])
                    .output(),
            )
            .unwrap()
            .stdout
        };
        let center = "format=rgb24,crop=1:1:640:360";
        let first = sample("0.20", center);
        let overlap = sample("0.60", center);
        let transparent = sample("0.60", "format=rgb24,crop=1:1:100:100");
        let tail = sample("1.30", center);
        assert!(first[2] > 200 && first[0] < 30, "first frame: {first:?}");
        assert!(
            overlap[0] > 200 && overlap[2] < 30,
            "overlay frame: {overlap:?}"
        );
        assert!(
            transparent[2] > 200 && transparent[0] < 30,
            "transparent area: {transparent:?}"
        );
        assert!(tail[0] > 200 && tail[2] < 30, "image tail frame: {tail:?}");
        let pcm = checked(
            command(&binary)
                .args(["-v", "error", "-i"])
                .arg(&output)
                .args(["-map", "0:a", "-t", "0.2", "-f", "s16le", "pipe:1"])
                .output(),
        )
        .unwrap()
        .stdout;
        assert!(
            pcm.chunks_exact(2)
                .any(|sample| i16::from_le_bytes([sample[0], sample[1]]).unsigned_abs() > 100)
        );
        println!(
            "FFmpeg verified mixed tracks, audible audio, and a transparent object reopened from project JSON."
        );
    }

    fn test_ffmpeg() -> Option<PathBuf> {
        let engine = std::env::var_os("CAPSTUDIO_TEST_FFMPEG_DIR").map(PathBuf::from)?;
        Some(engine.join(format!("ffmpeg{}", std::env::consts::EXE_SUFFIX)))
    }

    fn lavfi(ffmpeg: &Path, source: &str, filter: &str, output: &Path, frames: &str) {
        checked(command(ffmpeg).args(["-v", "error", "-y", "-f", "lavfi", "-i", source, "-vf", filter, "-frames:v", frames])
            .arg(output).output()).unwrap();
    }

    fn rgb_at(ffmpeg: &Path, video: &Path, at: &str, x: u32, y: u32) -> [u8; 3] {
        let out = checked(command(ffmpeg).args(["-v", "error", "-ss", at, "-i"]).arg(video)
            .args(["-frames:v", "1", "-vf", &format!("format=rgb24,crop=1:1:{x}:{y}"), "-f", "rawvideo", "-pix_fmt", "rgb24", "pipe:1"])
            .output()).unwrap().stdout;
        [out[0], out[1], out[2]]
    }

    fn region_object(id: &str, kind: &str, png: &Path) -> serde_json::Value {
        serde_json::json!({
            "id": id, "name": id, "path": "", "kind": "object", "frames": 150, "audio": false,
            "width": 1280, "height": 720, "graphic": {"kind": kind, "color": "#8d72df"},
            "objectPng": STANDARD.encode(std::fs::read(png).unwrap())
        })
    }

    #[test]
    fn zoom_keys_ease_hold_and_pan_between_adjacent_regions() {
        let rect = |cx: f64| Rect { cx, cy: 54.0, width: 96.0, height: 54.0 };
        let regions = [
            ZoomRegion { start: 30, end: 90, rect: rect(144.0) },
            ZoomRegion { start: 90, end: 150, rect: rect(48.0) },
            ZoomRegion { start: 100, end: 120, rect: rect(10.0) },
        ];
        let keys = zoom_keys(&regions, 192, 108);
        let frames: Vec<u32> = keys.iter().map(|key| key.frame).collect();
        assert_eq!(frames, [30, 45, 90, 105, 135, 150]);
        assert_eq!(keys[1].z, 2.0);
        assert_eq!((keys[2].cx, keys[3].cx), (144.0, 48.0));
        assert_eq!((keys[0].z, keys[5].z), (1.0, 1.0));
        let expression = zoom_expression(&keys, "on", |key| key.z, 1.0);
        assert!(expression.starts_with("if(gte(on,30)*lt(on,45),"), "{expression}");
        assert_eq!(atempo(1.0), "");
        assert_eq!(atempo(4.0), ",atempo=2.000000,atempo=2.000000");
        assert_eq!(atempo(0.25), ",atempo=0.500000,atempo=0.500000");
    }

    #[test]
    fn ffmpeg_zooms_blurs_and_changes_speed() {
        let Some(ffmpeg) = test_ffmpeg() else { return };
        let folder = tempfile::tempdir().unwrap();
        let halves = folder.path().join("halves.png");
        lavfi(&ffmpeg, "color=c=red:s=192x108", "drawbox=x=96:y=0:w=96:h=108:color=blue:t=fill", &halves, "1");
        let edge = folder.path().join("edge.png");
        lavfi(&ffmpeg, "color=c=white:s=192x108", "drawbox=x=96:y=0:w=96:h=108:color=black:t=fill", &edge, "1");
        // Red for the first second, blue for the second.
        let speed_source = folder.path().join("speed.mp4");
        checked(command(&ffmpeg).args(["-v", "error", "-y", "-f", "lavfi", "-i", "color=c=red:s=192x108:r=30:d=1", "-f", "lavfi",
            "-i", "color=c=blue:s=192x108:r=30:d=1", "-filter_complex", "[0:v][1:v]concat=n=2:v=1[v]", "-map", "[v]", "-pix_fmt", "yuv420p"])
            .arg(&speed_source).output()).unwrap();
        let outline = folder.path().join("outline.png");
        lavfi(&ffmpeg, "color=c=black@0:s=1280x720", "format=rgba", &outline, "1");
        let image = |id: &str, path: &Path| serde_json::json!({
            "id": id, "name": id, "path": path, "kind": "image", "frames": 150, "audio": false, "width": 192, "height": 108
        });
        let clip = |id: &str, media: &str, track: u32, start: u32, length: u32| serde_json::json!({
            "id": id, "mediaId": media, "track": track, "start": start, "sourceIn": 0, "length": length, "volume": 100
        });
        // Zoom region: a 96×54 frame centred on the right half (scale 0.075 of the 1280×720 graphic), 2× zoom.
        let mut zoom_clip = clip("zoom", "zoomer", 0, 30, 60);
        zoom_clip["transform"] = serde_json::json!({
            "x": {"initial": 48, "steps": []}, "y": {"initial": 0, "steps": []},
            "sx": {"initial": 0.075, "steps": []}, "sy": {"initial": 0.075, "steps": []}
        });
        // Blur region: a 64×54 frame across the white/black edge.
        let mut blur_clip = clip("blur", "blurrer", 0, 0, 30);
        blur_clip["transform"] = serde_json::json!({
            "x": {"initial": 0, "steps": []}, "y": {"initial": 0, "steps": []},
            "sx": {"initial": 0.05, "steps": []}, "sy": {"initial": 0.075, "steps": []}
        });
        let project: Project = serde_json::from_value(serde_json::json!({
            "version": 1, "title": "Regions", "size": "720", "canvas": [192, 108], "muted": [false, false],
            "media": [image("halves", &halves), image("edge", &edge), region_object("zoomer", "zoom", &outline), region_object("blurrer", "blur", &outline)],
            "clips": [clip("a", "edge", 1, 0, 30), clip("b", "halves", 1, 30, 60), zoom_clip, blur_clip]
        })).unwrap();
        project.validate().unwrap();
        let output = folder.path().join("regions.mp4");
        render(&ffmpeg, &project, &output).unwrap();
        let near_edge = rgb_at(&ffmpeg, &output, "0.5", 92, 54);
        assert!((40..=215).contains(&near_edge[0]), "blurred edge {near_edge:?}");
        let outside = rgb_at(&ffmpeg, &output, "0.5", 10, 10);
        assert!(outside[0] > 230, "unblurred corner {outside:?}");
        let zoomed = rgb_at(&ffmpeg, &output, "2.0", 20, 54);
        assert!(zoomed[2] > 180 && zoomed[0] < 80, "zoomed left side shows the blue half {zoomed:?}");
        let before = rgb_at(&ffmpeg, &output, "1.02", 20, 54);
        assert!(before[0] > 180, "zoom eases in from the full view {before:?}");

        let mut fast = clip("fast", "speed", 0, 0, 30);
        fast["speed"] = serde_json::json!(2.0);
        let speed_project: Project = serde_json::from_value(serde_json::json!({
            "version": 1, "title": "Speed", "size": "720", "canvas": [192, 108], "muted": [false],
            "media": [{"id": "speed", "name": "speed", "path": speed_source, "kind": "video", "frames": 60, "audio": false, "width": 192, "height": 108}],
            "clips": [fast]
        })).unwrap();
        speed_project.validate().unwrap();
        let output = folder.path().join("speed-out.mp4");
        render(&ffmpeg, &speed_project, &output).unwrap();
        let late = rgb_at(&ffmpeg, &output, "0.75", 96, 54);
        assert!(late[2] > 180 && late[0] < 80, "2× reads source second 1.5 {late:?}");
        let early = rgb_at(&ffmpeg, &output, "0.25", 96, 54);
        assert!(early[0] > 180, "2× reads source second 0.5 {early:?}");
        let mut too_long = speed_project.clone();
        too_long.clips[0].length = 31;
        assert!(too_long.validate().is_err(), "61 source frames exceed the media");
        let mut still = speed_project.clone();
        still.clips[0].speed = Some(5.0);
        assert!(still.validate().is_err());
    }

    #[test]
    fn ffmpeg_draws_cursor_highlight_and_click_ring() {
        let Some(ffmpeg) = test_ffmpeg() else { return };
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("cursor.jsonl");
        std::fs::write(&file, concat!(
            "{\"version\":1,\"units\":\"normalized\"}\n",
            "{\"ns\":0,\"x\":0.25,\"y\":0.5,\"visible\":true,\"buttons\":0}\n",
            "{\"ns\":500000000,\"x\":0.75,\"y\":0.5,\"visible\":true,\"buttons\":1}\n",
            "{\"ns\":600000000,\"x\":0.75,\"y\":0.5,\"visible\":true,\"buttons\":0}\n",
        )).unwrap();
        let project: Project = serde_json::from_value(serde_json::json!({
            "version": 1, "title": "Cursor effects", "size": "720", "canvas": [192, 108], "muted": [false],
            "media": [{"id": "arrow", "name": "Cursor", "path": file, "kind": "cursor", "frames": 45, "audio": false, "width": 32, "height": 32}],
            "clips": [{"id": "clip", "mediaId": "arrow", "track": 0, "start": 0, "sourceIn": 0, "length": 45, "volume": 100,
                "cursorFx": {"highlight": true, "click": true}}]
        })).unwrap();
        project.validate().unwrap();
        let output = folder.path().join("fx.mp4");
        render(&ffmpeg, &project, &output).unwrap();
        // Left of the hot spot at (48, 54): inside the highlight disc, away from the arrow.
        let halo = rgb_at(&ffmpeg, &output, "0.2", 30, 54);
        assert!(halo[0] > 60 && halo[1] > 40 && halo[2] < 30, "highlight {halo:?}");
        // On the click ring around (144, 54) shortly after the press, gone a second later.
        let ring = rgb_at(&ffmpeg, &output, "0.6", 144, 24);
        assert!(ring[0] > 150 && ring[1] < 120, "click ring {ring:?}");
        let later = rgb_at(&ffmpeg, &output, "1.3", 144, 24);
        assert!(later[0] < 120, "ring hidden {later:?}");
        let still = save_frame_image(&ffmpeg, &project, 6, folder.path()).unwrap();
        assert!(still.is_file(), "snapshot with cursor effects");
        let mut non_fx = project.clone();
        non_fx.clips[0].cursor_fx = Some(CursorFx { scale: Some(2.0), ..Default::default() });
        let larger = folder.path().join("large.mp4");
        render(&ffmpeg, &non_fx, &larger).unwrap();
        let arrow = rgb_at(&ffmpeg, &larger, "0.2", 62, 70);
        assert!(arrow[0] > 100 && arrow[1] > 100 && arrow[2] > 100, "scaled pointer {arrow:?}");
        let mut hidden = non_fx.clone();
        hidden.clips[0].cursor_fx.as_mut().unwrap().hidden = true;
        let invisible = folder.path().join("hidden.mp4");
        render(&ffmpeg, &hidden, &invisible).unwrap();
        assert!(rgb_at(&ffmpeg, &invisible, "0.2", 62, 70).iter().all(|channel| *channel < 10));
        non_fx.media[0].kind = Kind::Image;
        assert!(non_fx.validate().is_err(), "cursor effects belong to cursor clips");
    }

    #[test]
    fn layer_mask_roundtrips_and_validates() {
        for (raw, expected) in [
            ("alpha", MaskMode::Alpha),
            ("alphaInvert", MaskMode::AlphaInvert),
            ("luminosity", MaskMode::Luminosity),
            ("luminosityInvert", MaskMode::LuminosityInvert),
        ] {
            let project: Project = serde_json::from_value(serde_json::json!({
                "version": 1, "title": "Layer Mask", "size": "720", "canvas": [192, 108], "muted": [false, false],
                "media": [
                    {"id": "bg", "name": "BG", "path": "/tmp/bg.png", "kind": "image", "frames": 30, "audio": false, "width": 192, "height": 108},
                    {"id": "m", "name": "Mask", "path": "/tmp/m.png", "kind": "image", "frames": 30, "audio": false, "width": 192, "height": 108}
                ],
                "clips": [
                    {"id": "c0", "mediaId": "m", "track": 0, "start": 0, "sourceIn": 0, "length": 30, "volume": 100, "mask": raw},
                    {"id": "c1", "mediaId": "bg", "track": 1, "start": 0, "sourceIn": 0, "length": 30, "volume": 100}
                ]
            })).unwrap();
            assert_eq!(project.clips[0].mask, Some(expected));
            project.validate().unwrap();
            let serialized = serde_json::to_value(&project).unwrap();
            assert_eq!(serialized["clips"][0]["mask"], raw);
        }
        let invalid_audio: Project = serde_json::from_value(serde_json::json!({
            "version": 1, "title": "Invalid Mask", "size": "720", "muted": [false],
            "media": [{"id": "a", "name": "Audio", "path": "/tmp/a.wav", "kind": "audio", "frames": 30, "audio": true, "width": 0, "height": 0}],
            "clips": [{"id": "c0", "mediaId": "a", "track": 0, "start": 0, "sourceIn": 0, "length": 30, "volume": 100, "mask": "alpha"}]
        })).unwrap();
        assert!(invalid_audio.validate().is_err(), "audio clips cannot carry a layer mask");
    }
}
