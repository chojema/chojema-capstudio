//! Recording manifest: describes the independent tracks of one recording.
//!
//! A recording is a `.capstudio` folder holding `manifest.json` and one file per track.
//! All track times share one monotonic clock; `start_offset_ns` is the time
//! of a track's first sample relative to the start of the recording.

use serde::{Deserialize, Serialize};
use std::fmt;

/// Extension of a CapStudio project folder, e.g. `Demo.capstudio/`.
pub const PROJECT_EXTENSION: &str = "capstudio";

pub const MANIFEST_FILE: &str = "manifest.json";

/// Newest manifest format this build can read and the one it writes.
pub const FORMAT_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Manifest {
    pub format_version: u32,
    /// Version of the app that wrote the recording.
    pub app_version: String,
    pub tracks: Vec<Track>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Track {
    /// Path relative to the recording folder, `/`-separated.
    pub file: String,
    pub start_offset_ns: i64,
    #[serde(flatten)]
    pub media: Media,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Media {
    /// Screen video, captured without the cursor.
    Screen { width: u32, height: u32, fps: u32 },
    /// Sound played by the computer.
    SystemAudio { sample_rate: u32, channels: u16 },
    Microphone { sample_rate: u32, channels: u16 },
    /// Cursor positions, clicks and shape changes in screen pixels;
    /// shape images live in `images_dir`.
    Cursor { images_dir: String },
}

impl Media {
    fn kind(&self) -> &'static str {
        match self {
            Media::Screen { .. } => "screen",
            Media::SystemAudio { .. } => "system_audio",
            Media::Microphone { .. } => "microphone",
            Media::Cursor { .. } => "cursor",
        }
    }
}

#[derive(Debug)]
pub enum ManifestError {
    Json(serde_json::Error),
    UnsupportedVersion(u32),
    InvalidPath(String),
    DuplicateTrack(&'static str),
    InvalidValue(&'static str),
}

impl fmt::Display for ManifestError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Json(e) => write!(f, "invalid manifest: {e}"),
            Self::UnsupportedVersion(v) => write!(f, "unsupported manifest version {v}"),
            Self::InvalidPath(p) => write!(f, "invalid track path: {p}"),
            Self::DuplicateTrack(k) => write!(f, "more than one {k} track"),
            Self::InvalidValue(what) => write!(f, "invalid value: {what}"),
        }
    }
}

impl std::error::Error for ManifestError {}

impl Manifest {
    pub fn from_json(text: &str) -> Result<Self, ManifestError> {
        let manifest: Self = serde_json::from_str(text).map_err(ManifestError::Json)?;
        manifest.validate()?;
        Ok(manifest)
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).expect("manifest is always serializable")
    }

    /// Manifests come from files users share, so every path and value is checked.
    pub fn validate(&self) -> Result<(), ManifestError> {
        if self.format_version == 0 || self.format_version > FORMAT_VERSION {
            return Err(ManifestError::UnsupportedVersion(self.format_version));
        }
        let mut seen = Vec::new();
        for track in &self.tracks {
            let kind = track.media.kind();
            if seen.contains(&kind) {
                return Err(ManifestError::DuplicateTrack(kind));
            }
            seen.push(kind);
            check_relative_path(&track.file)?;
            match &track.media {
                Media::Screen { width, height, fps } => {
                    if *width == 0 || *height == 0 || *fps == 0 {
                        return Err(ManifestError::InvalidValue("screen size and fps must be positive"));
                    }
                }
                Media::SystemAudio { sample_rate, channels }
                | Media::Microphone { sample_rate, channels } => {
                    if *sample_rate == 0 || *channels == 0 {
                        return Err(ManifestError::InvalidValue("sample rate and channels must be positive"));
                    }
                }
                Media::Cursor { images_dir } => check_relative_path(images_dir)?,
            }
        }
        Ok(())
    }
}

/// Accepts only portable paths that stay inside the recording folder.
fn check_relative_path(path: &str) -> Result<(), ManifestError> {
    let bad = path.is_empty()
        || path.starts_with('/')
        || path.contains(['\\', ':', '\0'])
        || path.split('/').any(|part| part.is_empty() || part == "." || part == "..");
    if bad {
        Err(ManifestError::InvalidPath(path.to_owned()))
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Manifest {
        Manifest {
            format_version: FORMAT_VERSION,
            app_version: "0.1.0".into(),
            tracks: vec![
                Track {
                    file: "screen.mp4".into(),
                    start_offset_ns: 0,
                    media: Media::Screen { width: 1920, height: 1080, fps: 30 },
                },
                Track {
                    file: "system.wav".into(),
                    start_offset_ns: 12_500_000,
                    media: Media::SystemAudio { sample_rate: 48_000, channels: 2 },
                },
                Track {
                    file: "mic.wav".into(),
                    start_offset_ns: 8_000_000,
                    media: Media::Microphone { sample_rate: 48_000, channels: 1 },
                },
                Track {
                    file: "cursor.bin".into(),
                    start_offset_ns: 0,
                    media: Media::Cursor { images_dir: "cursors".into() },
                },
            ],
        }
    }

    #[test]
    fn round_trips_through_json() {
        let m = sample();
        let json = m.to_json();
        assert!(json.contains(r#""kind": "system_audio""#));
        assert_eq!(Manifest::from_json(&json).unwrap(), m);
    }

    #[test]
    fn rejects_paths_outside_the_folder() {
        for bad in ["", "/etc/passwd", "../x.wav", "a/../../x", "C:/x.wav", r"a\b.wav", "a//b", "./a"] {
            let mut m = sample();
            m.tracks[0].file = bad.into();
            assert!(matches!(m.validate(), Err(ManifestError::InvalidPath(_))), "{bad:?}");
        }
        let mut m = sample();
        m.tracks[3].media = Media::Cursor { images_dir: "../cursors".into() };
        assert!(matches!(m.validate(), Err(ManifestError::InvalidPath(_))));
    }

    #[test]
    fn rejects_newer_version_duplicates_and_zero_values() {
        let mut m = sample();
        m.format_version = FORMAT_VERSION + 1;
        assert!(matches!(m.validate(), Err(ManifestError::UnsupportedVersion(_))));

        let mut m = sample();
        m.tracks.push(m.tracks[2].clone());
        assert!(matches!(m.validate(), Err(ManifestError::DuplicateTrack("microphone"))));

        let mut m = sample();
        m.tracks[1].media = Media::SystemAudio { sample_rate: 0, channels: 2 };
        assert!(matches!(m.validate(), Err(ManifestError::InvalidValue(_))));
    }

    #[test]
    fn rejects_unknown_track_kind() {
        let json = r#"{"format_version":1,"app_version":"0.1.0","tracks":[{"file":"a","start_offset_ns":0,"kind":"webcam"}]}"#;
        assert!(matches!(Manifest::from_json(json), Err(ManifestError::Json(_))));
    }

    #[test]
    fn tracks_are_optional() {
        let mut m = sample();
        m.tracks.retain(|t| matches!(t.media, Media::Screen { .. }));
        assert!(m.validate().is_ok());
    }
}
