//! Recording archives: one `.caprec` (zip) file per recording holding the manifest and every track,
//! plus an extracted working copy that the editor previews and exports from.
use crate::error;
use std::{
    collections::hash_map::DefaultHasher,
    fs,
    hash::{Hash, Hasher},
    path::{Path, PathBuf},
};
use tauri::{AppHandle, Manager};

pub const EXTENSION: &str = "caprec";

/// `YYYY-MM-DD_HH-MM`, the only base name the editor sends for new recordings.
pub fn valid_name(name: &str) -> bool {
    let bytes = name.as_bytes();
    bytes.len() == 16
        && bytes.iter().enumerate().all(|(i, b)| match i {
            4 | 7 | 13 => *b == b'-',
            10 => *b == b'_',
            _ => b.is_ascii_digit(),
        })
}

#[derive(serde::Serialize)]
pub struct Location {
    pub path: PathBuf,
    pub custom: bool,
}

fn location_file(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(app.path().app_config_dir().map_err(error)?.join("recordings-directory.json"))
}

fn read_location(file: &Path) -> Result<Option<PathBuf>, String> {
    match fs::read(file) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(error),
        Err(reason) if reason.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(reason) => Err(error(reason)),
    }
}

fn write_location(file: &Path, folder: Option<&Path>) -> Result<(), String> {
    let parent = file.parent().ok_or("Invalid settings folder.")?;
    fs::create_dir_all(parent).map_err(error)?;
    let mut temp = tempfile::NamedTempFile::new_in(parent).map_err(error)?;
    serde_json::to_writer(&mut temp, &folder).map_err(error)?;
    temp.as_file().sync_all().map_err(error)?;
    temp.persist(file).map_err(error)?;
    Ok(())
}

pub fn location(app: &AppHandle) -> Result<Location, String> {
    if let Some(path) = read_location(&location_file(app)?)? {
        Ok(Location { path, custom: true })
    } else {
        Ok(Location { path: default_dir(app)?, custom: false })
    }
}

pub fn set_location(app: &AppHandle, folder: Option<&Path>) -> Result<Location, String> {
    let chosen = match folder {
        Some(path) => Location { path: writable_location(path)?, custom: true },
        None => Location { path: default_dir(app)?, custom: false },
    };
    write_location(&location_file(app)?, chosen.custom.then_some(chosen.path.as_path()))?;
    Ok(chosen)
}

fn writable_location(path: &Path) -> Result<PathBuf, String> {
    let folder = crate::local_path(path).map_err(|reason| format!("{}: {reason}", path.display()))?;
    if !folder.is_dir() || tempfile::NamedTempFile::new_in(&folder).is_err() {
        return Err(format!("Cannot write recordings to {}", folder.display()));
    }
    Ok(folder)
}

pub fn recordings_dir(app: &AppHandle) -> Result<PathBuf, String> {
    let chosen = location(app)?;
    if chosen.custom { writable_location(&chosen.path) } else { Ok(chosen.path) }
}

fn writable(folder: &Path) -> bool {
    fs::create_dir_all(folder).is_ok() && tempfile::NamedTempFile::new_in(folder).is_ok()
}

/// `Recordings` beside the installed executable. A macOS app bundle must stay unmodified to keep its
/// signature, and a read-only install location cannot hold files, so those fall back to app data.
pub fn default_dir(app: &AppHandle) -> Result<PathBuf, String> {
    #[cfg(not(target_os = "macos"))]
    if let Some(folder) = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.join("Recordings")))
        .filter(|folder| writable(folder))
    {
        return crate::local_path(&folder);
    }
    let folder = app.path().app_data_dir().map_err(error)?.join("Recordings");
    if !writable(&folder) {
        return Err(format!("Cannot write recordings to {}", folder.display()));
    }
    crate::local_path(&folder)
}

pub(crate) fn tar() -> PathBuf {
    #[cfg(windows)]
    {
        let root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
        PathBuf::from(root).join("System32").join("tar.exe")
    }
    #[cfg(not(windows))]
    {
        PathBuf::from("/usr/bin/tar")
    }
}

fn run(command: &mut std::process::Command, action: &str) -> Result<(), String> {
    let output = command.output().map_err(|e| format!("{action}: {e}"))?;
    if output.status.success() {
        return Ok(());
    }
    Err(format!("{action}: {}", String::from_utf8_lossy(&output.stderr).trim()))
}

/// First free `<name>.caprec`, then `<name>_2.caprec`, ...
pub fn free_path(folder: &Path, name: &str) -> PathBuf {
    (1..)
        .map(|n| {
            let stem = if n == 1 { name.to_string() } else { format!("{name}_{n}") };
            folder.join(format!("{stem}.{EXTENSION}"))
        })
        .find(|path| !path.exists())
        .unwrap()
}

/// Zips `files` (relative to `folder`) into `archive`, writing beside it first so a failure leaves no partial file.
pub fn create(folder: &Path, files: &[String], archive: &Path) -> Result<(), String> {
    let parent = archive.parent().ok_or("Invalid recording folder.")?;
    let partial = tempfile::Builder::new().prefix(".recording-").tempfile_in(parent).map_err(error)?;
    let mut command = crate::render::command(&tar());
    command.args(["--format", "zip", "-cf"]).arg(partial.path()).arg("-C").arg(folder).args(files);
    run(&mut command, "Recording archive")?;
    partial.as_file().sync_all().map_err(error)?;
    partial.persist_noclobber(archive).map_err(error)?;
    Ok(())
}

/// Where the working copy of `archive` lives; stable for the same archive path.
pub fn working_dir(app: &AppHandle, archive: &Path) -> Result<PathBuf, String> {
    let mut hasher = DefaultHasher::new();
    archive.hash(&mut hasher);
    let stem = archive.file_stem().and_then(|s| s.to_str()).unwrap_or("Recording");
    Ok(app
        .path()
        .app_data_dir()
        .map_err(error)?
        .join("recording-cache")
        .join(format!("{stem}-{:08x}", hasher.finish() as u32)))
}

/// Returns the extracted working copy, extracting the archive when it is missing.
pub fn ensure_extracted(app: &AppHandle, archive: &Path) -> Result<PathBuf, String> {
    let folder = working_dir(app, archive)?;
    if folder.join(capstudio_core::manifest::MANIFEST_FILE).is_file() {
        return Ok(folder);
    }
    let parent = folder.parent().ok_or("Invalid recording cache.")?;
    fs::create_dir_all(parent).map_err(error)?;
    let staging = tempfile::tempdir_in(parent).map_err(error)?;
    // bsdtar refuses absolute and `..` member paths unless asked otherwise.
    let mut command = crate::render::command(&tar());
    command.arg("-xf").arg(archive).arg("-C").arg(staging.path());
    run(&mut command, "Recording archive")?;
    if !staging.path().join(capstudio_core::manifest::MANIFEST_FILE).is_file() {
        return Err("The recording archive has no manifest.".into());
    }
    let _ = fs::remove_dir_all(&folder);
    fs::rename(staging.keep(), &folder).map_err(error)?;
    Ok(folder)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_free_paths() {
        assert!(valid_name("2026-11-28_09-41"));
        for bad in ["2026-11-28 09-41", "2026-11-28_09-4", "../../x-11-28_09-41", "2026/11/28_09-41"] {
            assert!(!valid_name(bad), "{bad}");
        }
        let folder = tempfile::tempdir().unwrap();
        let first = free_path(folder.path(), "2026-11-28_09-41");
        assert!(first.ends_with("2026-11-28_09-41.caprec"));
        fs::write(&first, b"").unwrap();
        assert!(free_path(folder.path(), "2026-11-28_09-41").ends_with("2026-11-28_09-41_2.caprec"));
    }

    #[test]
    fn persists_custom_folder_and_can_restore_default() {
        let workspace = tempfile::tempdir().unwrap();
        let config = workspace.path().join("settings/recordings-directory.json");
        let selected = workspace.path().join("My Captures");
        fs::create_dir(&selected).unwrap();
        let selected = writable_location(&selected).unwrap();
        assert!(read_location(&config).unwrap().is_none());
        write_location(&config, Some(&selected)).unwrap();
        assert_eq!(read_location(&config).unwrap(), Some(selected.clone()));
        assert!(writable_location(&config).is_err());
        assert!(writable_location(&workspace.path().join("missing")).is_err());
        write_location(&config, None).unwrap();
        assert!(read_location(&config).unwrap().is_none());
    }

    #[test]
    fn zip_round_trip_with_system_tar() {
        let source = tempfile::tempdir().unwrap();
        fs::write(source.path().join("manifest.json"), b"{}").unwrap();
        fs::write(source.path().join("system.wav"), vec![7u8; 4096]).unwrap();
        fs::write(source.path().join("ignored.tmp"), b"x").unwrap();
        let out = tempfile::tempdir().unwrap();
        let archive = out.path().join("2026-11-28_09-41.caprec");
        create(source.path(), &["manifest.json".into(), "system.wav".into()], &archive).unwrap();
        assert_eq!(fs::read_dir(out.path()).unwrap().count(), 1);
        let saved = fs::read(&archive).unwrap();
        assert_eq!(&saved[..2], b"PK");
        assert!(create(source.path(), &["ignored.tmp".into()], &archive).is_err());
        assert_eq!(fs::read(&archive).unwrap(), saved);
        assert_eq!(fs::read_dir(out.path()).unwrap().count(), 1);
        let back = tempfile::tempdir().unwrap();
        let mut command = crate::render::command(&tar());
        command.arg("-xf").arg(&archive).arg("-C").arg(back.path());
        run(&mut command, "extract").unwrap();
        assert_eq!(fs::read(back.path().join("system.wav")).unwrap(), vec![7u8; 4096]);
        assert!(!back.path().join("ignored.tmp").exists());
    }
}
