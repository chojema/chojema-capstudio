//! Downloads FFmpeg and FFprobe into the app data folder when the user asks, so the installers carry no
//! GPL binaries. Uses the system curl and tar (Windows 10 1803+ and macOS ship both) and checks each
//! archive against the SHA-256 its publisher lists beside it (`<final url>.sha256`).
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    time::Duration,
};

use serde::Serialize;
use sha2::{Digest, Sha256};

use crate::render::{CANCELLED, cancelled, command};

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    pub file: usize,
    pub files: usize,
    pub bytes: u64,
    pub total: Option<u64>,
}

const EXE: &str = std::env::consts::EXE_SUFFIX;

/// Archives holding `ffmpeg` and `ffprobe` builds with libx264 for the running platform.
pub fn sources() -> Option<&'static [&'static str]> {
    if cfg!(all(windows, target_arch = "x86_64")) {
        Some(&["https://www.gyan.dev/ffmpeg/builds/ffmpeg-release-essentials.zip"])
    } else if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        Some(&[
            "https://ffmpeg.martin-riedl.de/redirect/latest/macos/arm64/release/ffmpeg.zip",
            "https://ffmpeg.martin-riedl.de/redirect/latest/macos/arm64/release/ffprobe.zip",
        ])
    } else if cfg!(all(target_os = "macos", target_arch = "x86_64")) {
        Some(&[
            "https://ffmpeg.martin-riedl.de/redirect/latest/macos/amd64/release/ffmpeg.zip",
            "https://ffmpeg.martin-riedl.de/redirect/latest/macos/amd64/release/ffprobe.zip",
        ])
    } else {
        None
    }
}

fn curl() -> PathBuf {
    #[cfg(windows)]
    {
        let root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
        PathBuf::from(root).join("System32").join("curl.exe")
    }
    #[cfg(not(windows))]
    {
        PathBuf::from("/usr/bin/curl")
    }
}

fn curl_text(args: &[&str]) -> Result<String, String> {
    let output = command(&curl())
        .args(["-sSfL", "--proto", "=https", "--max-time", "60"])
        .args(args)
        .output()
        .map_err(|e| format!("curl: {e}"))?;
    if !output.status.success() {
        return Err(format!("Download failed: {}", String::from_utf8_lossy(&output.stderr).trim()));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// The archive size from the last response's headers; only for the progress bar, so failures are ignored.
fn size(url: &str) -> Option<u64> {
    content_length(&curl_text(&["-I", url]).ok()?)
}

pub fn content_length(headers: &str) -> Option<u64> {
    headers.lines().filter_map(|line| {
        let (name, value) = line.split_once(':')?;
        name.trim().eq_ignore_ascii_case("content-length").then(|| value.trim().parse().ok())?
    }).last()
}

pub fn expected_hash(listing: &str) -> Option<String> {
    let hash = listing.split_whitespace().next()?.to_ascii_lowercase();
    (hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit())).then_some(hash)
}

pub fn sha256(path: &Path) -> Result<String, String> {
    let mut file = fs::File::open(path).map_err(crate::error)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0; 1 << 20];
    loop {
        let read = file.read(&mut buffer).map_err(crate::error)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(format!("{:x}", hasher.finalize()))
}

fn fetch(url: &str, path: &Path, mut report: impl FnMut(u64, Option<u64>)) -> Result<(), String> {
    let total = size(url);
    let mut child = command(&curl())
        .args(["-sSfL", "--proto", "=https", "--retry", "2", "-w", "%{url_effective}", "-o"])
        .arg(path)
        .arg(url)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .map_err(|e| format!("curl: {e}"))?;
    let status = loop {
        if cancelled() {
            let _ = child.kill();
            let _ = child.wait();
            return Err(CANCELLED.into());
        }
        if let Some(status) = child.try_wait().map_err(crate::error)? {
            break status;
        }
        report(fs::metadata(path).map(|m| m.len()).unwrap_or(0), total);
        std::thread::sleep(Duration::from_millis(250));
    };
    if !status.success() {
        let mut message = String::new();
        if let Some(mut stderr) = child.stderr.take() {
            let _ = stderr.read_to_string(&mut message);
        }
        return Err(format!("Download failed: {}", message.trim()));
    }
    let mut url = String::new();
    child.stdout.take().ok_or("Download failed.")?.read_to_string(&mut url).map_err(crate::error)?;
    let expected = expected_hash(&curl_text(&[&format!("{}.sha256", url.trim())])?)
        .ok_or("The download checksum could not be read.")?;
    if sha256(path)? != expected {
        return Err("The downloaded file did not match its published checksum.".into());
    }
    Ok(())
}

fn find(folder: &Path, name: &str) -> Option<PathBuf> {
    for entry in fs::read_dir(folder).ok()?.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if let Some(found) = find(&path, name) {
                return Some(found);
            }
        } else if path.file_name().is_some_and(|file| file.eq_ignore_ascii_case(name)) {
            return Some(path);
        }
    }
    None
}

/// Downloads, verifies and unpacks both tools into `<app local data>/ffmpeg` and returns that folder.
pub fn install(target: &Path, mut notify: impl FnMut(Progress)) -> Result<PathBuf, String> {
    let urls = sources().ok_or("Automatic download is not available on this system. Choose the FFmpeg folder instead.")?;
    let parent = target.parent().ok_or("Missing data folder.")?;
    fs::create_dir_all(parent).map_err(crate::error)?;
    let work = tempfile::tempdir_in(parent).map_err(crate::error)?;
    let unpacked = work.path().join("unpacked");
    fs::create_dir(&unpacked).map_err(crate::error)?;
    for (index, url) in urls.iter().enumerate() {
        let archive = work.path().join(format!("{index}.zip"));
        fetch(url, &archive, |bytes, total| notify(Progress { file: index + 1, files: urls.len(), bytes, total }))?;
        crate::render::checked(
            command(&crate::recording_archive::tar()).arg("-xf").arg(&archive).arg("-C").arg(&unpacked).output(),
        )?;
        fs::remove_file(&archive).map_err(crate::error)?;
    }
    let staged = work.path().join("ffmpeg");
    fs::create_dir(&staged).map_err(crate::error)?;
    for name in ["ffmpeg", "ffprobe"] {
        let file = format!("{name}{EXE}");
        let found = find(&unpacked, &file).ok_or_else(|| format!("{file} was not found in the download."))?;
        fs::rename(found, staged.join(&file)).map_err(crate::error)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(staged.join(&file), fs::Permissions::from_mode(0o755)).map_err(crate::error)?;
        }
    }
    if target.exists() {
        fs::remove_dir_all(target).map_err(crate::error)?;
    }
    fs::rename(&staged, target).map_err(crate::error)?;
    Ok(target.to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_published_checksums() {
        let hash = "b9bbbb3acece000cbeec994f856649354e52c773807841e78908374b24d658fd";
        assert_eq!(expected_hash(hash).as_deref(), Some(hash));
        assert_eq!(expected_hash(&format!("{}  ffmpeg.zip\n", hash.to_uppercase())).as_deref(), Some(hash));
        assert_eq!(expected_hash("<html>404</html>"), None);
        assert_eq!(expected_hash(""), None);
        let headers = "HTTP/1.1 303 See Other\r\nContent-Length: 10\r\n\r\nHTTP/1.1 200 OK\r\ncontent-length: 119467219\r\n\r\n";
        assert_eq!(content_length(headers), Some(119_467_219));
        assert_eq!(content_length("HTTP/2 200\r\n"), None);
    }

    // Network and the shared cancel flag: run alone with `cargo test downloads_ -- --ignored`.
    #[test]
    #[ignore]
    fn downloads_verifies_and_cancels() {
        use std::sync::atomic::Ordering;
        let folder = tempfile::tempdir().unwrap();
        let target = folder.path().join("ffmpeg");
        crate::render::CANCEL.store(false, Ordering::SeqCst);
        let worker = { let target = target.clone(); std::thread::spawn(move || install(&target, |_| {})) };
        std::thread::sleep(Duration::from_secs(3));
        crate::render::CANCEL.store(true, Ordering::SeqCst);
        assert_eq!(worker.join().unwrap().unwrap_err(), CANCELLED);
        assert!(!target.exists());
        crate::render::CANCEL.store(false, Ordering::SeqCst);
        let mut last = None;
        let installed = install(&target, |event| last = Some(event)).unwrap();
        let last = last.unwrap();
        assert_eq!(last.file, last.files);
        for name in ["ffmpeg", "ffprobe"] {
            let output = command(&installed.join(format!("{name}{EXE}"))).arg("-version").output().unwrap();
            assert!(output.status.success());
            if name == "ffmpeg" { assert!(String::from_utf8_lossy(&output.stdout).contains("--enable-libx264")); }
        }
    }

    #[test]
    fn hashes_files_and_finds_nested_tools() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("a");
        fs::write(&file, b"abc").unwrap();
        assert_eq!(sha256(&file).unwrap(), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        let nested = folder.path().join("ffmpeg-9.1-essentials_build").join("bin");
        fs::create_dir_all(&nested).unwrap();
        fs::write(nested.join(format!("ffprobe{EXE}")), b"").unwrap();
        assert_eq!(find(folder.path(), &format!("ffprobe{EXE}")), Some(nested.join(format!("ffprobe{EXE}"))));
        assert_eq!(find(folder.path(), "missing"), None);
    }
}
