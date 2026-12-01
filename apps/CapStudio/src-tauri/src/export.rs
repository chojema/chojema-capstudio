//! Export settings: output size, frame rate, quality, audio bitrate, an optional size budget and the encoder.
use crate::render::{FPS, Project, checked, command, render_with};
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
        args.extend(["-b:v".into(), rate(kbps), "-maxrate".into(), rate(kbps * 3 / 2), "-bufsize".into(), rate(kbps * 2)]);
        let format = if self.encoder == "h264_qsv" { "nv12" } else { "yuv420p" };
        args.extend(["-pix_fmt".into(), format.into()]);
        args
    }
}

/// Lowest bits per pixel per frame accepted before the frame rate is lowered to protect picture quality.
const MIN_BITS_PER_PIXEL: f64 = 0.045;
/// Share of the size budget given to audio and video streams; the rest covers MP4 overhead and rate overshoot.
const BUDGET_SHARE: f64 = 0.985;
const CLOSE_SHARE: f64 = 0.95;
const MAX_VIDEO_KBPS: u32 = 800_000;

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
    /// The hardware encoder could not hold the size budget, so libx264 produced the file.
    pub cpu_fallback: bool,
}

#[derive(Serialize)]
#[serde(tag = "phase", rename_all = "camelCase")]
pub enum Progress<'a> {
    Rendering { attempt: u32, percent: u8, encoder: &'a str },
    Checking { attempt: u32 },
    Saving,
}

fn encode(
    binary: &Path, project: &Project, output: &Path, encoding: &Encoding,
    attempt: u32, notify: &mut impl FnMut(Progress<'_>),
) -> Result<u64, String> {
    let mut report = |percent| notify(Progress::Rendering { attempt, percent, encoder: &encoding.encoder });
    report(0);
    render_with(binary, project, output, encoding, &mut report)?;
    notify(Progress::Checking { attempt });
    std::fs::metadata(output).map(|metadata| metadata.len()).map_err(crate::error)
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
    let (Some(target), Rate::Kbps(initial)) = (options.target_mb, encoding.video) else {
        let bytes = encode(binary, project, output.path(), &encoding, 1, &mut notify)?;
        return Ok(outcome(&encoding, bytes, 1, false));
    };
    let limit = (target * 1_000_000.0) as u64;
    let aim = limit as f64 * BUDGET_SHARE;
    let close = (limit as f64 * CLOSE_SHARE) as u64;
    let folder = output.path().parent().ok_or("Missing output folder.")?;
    let mut candidate = tempfile::Builder::new().suffix(".mp4").tempfile_in(folder).map_err(crate::error)?;
    let mut best: Option<Outcome> = None;
    let mut attempts = 0;
    let mut error = "The export could not be kept within the target size.".to_string();
    let hardware = encoding.encoder != "libx264";
    let preferred = encoding.encoder.clone();
    let encoders = if hardware { vec![preferred.as_str(), "libx264"] } else { vec!["libx264"] };
    for encoder in encoders {
        encoding.encoder = encoder.into();
        let mut kbps = initial;
        let mut min = 100;
        let mut max = MAX_VIDEO_KBPS;
        let mut previous = None;
        for _ in 0..if encoder == "libx264" { 4 } else { 3 } {
            encoding.video = Rate::Kbps(kbps);
            attempts += 1;
            let bytes = match encode(binary, project, candidate.path(), &encoding, attempts, &mut notify) {
                Ok(bytes) if bytes > 0 => bytes,
                Ok(_) => { error = "The encoder produced an empty file.".into(); break; }
                Err(reason) if reason == crate::render::CANCELLED => return Err(reason),
                Err(reason) => { error = reason; break; }
            };
            if bytes <= limit && best.as_ref().is_none_or(|saved| bytes > saved.bytes) {
                std::mem::swap(output, &mut candidate);
                best = Some(outcome(&encoding, bytes, attempts, hardware && encoder == "libx264"));
                if bytes >= close { return Ok(best.unwrap()); }
            }
            if bytes > limit {
                max = max.min(kbps.saturating_sub(1));
            } else {
                min = min.max(kbps + 1);
                // Very simple frames can saturate at the encoder's best quality.
                if previous.is_some_and(|(rate, size)| kbps >= rate * 3 / 2 && bytes as f64 <= size as f64 * 1.02) {
                    break;
                }
            }
            if min > max { break; }
            previous = Some((kbps, bytes));
            kbps = ((f64::from(kbps) * aim / bytes as f64).round() as u32).clamp(min, max);
        }
    }
    let mut best = best.ok_or(error)?;
    best.attempts = attempts;
    Ok(best)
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
        assert!((950_000..=1_000_000).contains(&outcome.bytes), "{} bytes after {} encodes", outcome.bytes, outcome.attempts);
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
            assert!((1_900_000..=2_000_000).contains(&outcome.bytes) && probe(file.path())["streams"][0]["codec_name"] == "h264", "{encoder}: {}", outcome.bytes);
            eprintln!("{encoder}: {} bytes, {} encodes, cpu fallback {}", outcome.bytes, outcome.attempts, outcome.cpu_fallback);
        }
    }

    #[test]
    fn ffmpeg_exports_near_100mb_when_the_source_can_use_the_budget() {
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
        assert!((95_000_000..=100_000_000).contains(&result.bytes));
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
