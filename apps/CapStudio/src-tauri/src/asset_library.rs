use super::{ImportResult, Session, asset, dropped_paths, error, inspect_media, local_path, media_id, media_path, prepare_previews, tool};
use crate::render::{self, Kind, Media};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use std::{fs, io::{Read, Write}, path::{Path, PathBuf}};
use tauri::{AppHandle, Manager, State};
use tauri_plugin_dialog::DialogExt;
use tempfile::NamedTempFile;

fn folder(app: &AppHandle) -> Result<PathBuf, String> {
    let path = app.path().app_data_dir().map_err(error)?.join("library");
    fs::create_dir_all(&path).map_err(error)?;
    local_path(&path)
}

fn supported(path: &Path) -> bool {
    matches!(render::kind(path), Some(Kind::Video | Kind::Image | Kind::Audio))
}

fn entries(folder: &Path) -> Result<Vec<PathBuf>, String> {
    let mut paths = Vec::new();
    for entry in fs::read_dir(folder).map_err(error)? {
        let entry = entry.map_err(error)?;
        let path = entry.path();
        if entry.file_type().map_err(error)?.is_file()
            && !entry.file_name().to_string_lossy().starts_with(".pending-")
            && supported(&path)
        {
            paths.push(path);
        }
    }
    paths.sort();
    Ok(paths)
}

fn stage(folder: &Path, extension: &str) -> Result<NamedTempFile, String> {
    tempfile::Builder::new().prefix(".pending-").suffix(&format!(".{extension}"))
        .tempfile_in(folder).map_err(error)
}

fn retain(mut file: NamedTempFile, folder: &Path, name: &str, ext: &str) -> Result<PathBuf, String> {
    file.as_file().sync_all().map_err(error)?;
    let safe: String = name.chars().take(60).map(|c| {
        if c.is_control() || "/\\:*?\"<>|".contains(c) { '_' } else { c }
    }).collect();
    let name = safe.trim_matches([' ', '.']);
    let name = if name.is_empty() { "Asset" } else { name };
    let mut index = 1;
    loop {
        let suffix = if index == 1 { String::new() } else { format!(" ({index})") };
        let path = folder.join(format!("{name}{suffix}.{ext}"));
        match file.persist_noclobber(&path) {
            Ok(_) => return Ok(path),
            Err(failure) if failure.error.kind() == std::io::ErrorKind::AlreadyExists => file = failure.file,
            Err(failure) => return Err(error(failure.error)),
        }
        index += 1;
    }
}

fn finish(app: &AppHandle, file: NamedTempFile, folder: &Path, name: &str, ext: &str) -> Result<Media, String> {
    let mut media = render::probe(&tool(app, "ffprobe"), file.path(), "staged".into())?;
    let path = retain(file, folder, name, ext)?;
    media.id = media_id(&path);
    media.name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
    media.path = path;
    asset(app, &media.path)?;
    prepare_previews(app, &mut media);
    Ok(media)
}

fn copy_media(app: &AppHandle, folder: &Path, source: &Path) -> Result<Media, String> {
    let name = source.file_stem().and_then(|name| name.to_str()).unwrap_or("Asset");
    let ext = source.extension().and_then(|ext| ext.to_str()).unwrap_or_default().to_ascii_lowercase();
    if ext == "ico" {
        let temp = stage(folder, "png")?;
        render::checked(render::command(&tool(app, "ffmpeg")).args([
            "-v", "error", "-y", "-protocol_whitelist", "file,pipe", "-i",
        ]).arg(source).args(["-frames:v", "1", "-pix_fmt", "rgba", "-update", "1"])
            .arg(temp.path()).output())?;
        return finish(app, temp, folder, name, "png");
    }
    if !supported(source) { return Err("Unsupported library media.".into()); }
    let mut temp = stage(folder, &ext)?;
    std::io::copy(&mut fs::File::open(source).map_err(error)?, &mut temp).map_err(error)?;
    finish(app, temp, folder, name, &ext)
}

#[derive(serde::Serialize)]
struct SvgIcon {
    name: String,
    svg: String,
}

#[derive(serde::Serialize, Default)]
pub struct LibraryImport {
    media: Vec<Media>,
    icons: Vec<SvgIcon>,
    errors: Vec<String>,
}

#[tauri::command]
pub async fn list_personal_media(app: AppHandle) -> Result<ImportResult, String> {
    let folder = folder(&app)?;
    let mut result = ImportResult { media: Vec::new(), errors: Vec::new() };
    for path in entries(&folder)? {
        match inspect_media(&app, &path) {
            Ok(media) => result.media.push(media),
            Err(report) => result.errors.push(format!("{}: {report}", path.display())),
        }
    }
    Ok(result)
}

#[tauri::command]
pub async fn import_personal_media(app: AppHandle, state: State<'_, Session>, id: Option<u32>) -> Result<LibraryImport, String> {
    let paths = if let Some(id) = id {
        dropped_paths(&state, id)?
    } else {
        let extensions: Vec<_> = render::VIDEO.iter().chain(render::IMAGE).chain(render::AUDIO)
            .copied().chain(["ico", "svg"]).collect();
        app.dialog().file().set_title("Add to personal library").add_filter("Media and icons", &extensions)
            .blocking_pick_files().unwrap_or_default().into_iter()
            .map(|item| item.into_path().map_err(error)).collect::<Result<Vec<_>, _>>()?
    };
    let folder = folder(&app)?;
    let mut result = LibraryImport::default();
    for file in paths {
        let added = (|| {
            let path = local_path(&file)?;
            if !path.is_file() { return Err("Choose a media file.".into()); }
            if path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("svg")) {
                const LIMIT: u64 = 2_000_000;
                let mut svg = String::new();
                fs::File::open(&path).map_err(error)?.take(LIMIT + 1).read_to_string(&mut svg).map_err(error)?;
                if svg.len() as u64 > LIMIT { return Err("SVG icon exceeds 2 MB.".into()); }
                let name = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
                result.icons.push(SvgIcon { name, svg });
            } else {
                result.media.push(copy_media(&app, &folder, &path)?);
            }
            Ok::<_, String>(())
        })();
        if let Err(report) = added { result.errors.push(format!("{}: {report}", file.display())); }
    }
    Ok(result)
}

#[tauri::command]
pub async fn save_personal_copy(app: AppHandle, path: PathBuf) -> Result<Media, String> {
    let path = media_path(&path)?;
    if !app.asset_protocol_scope().is_allowed(&path) {
        return Err("The media has not been opened in CapStudio.".into());
    }
    let folder = folder(&app)?;
    if path.parent() == Some(folder.as_path()) { return inspect_media(&app, &path); }
    copy_media(&app, &folder, &path)
}

#[tauri::command]
pub async fn save_personal_png(app: AppHandle, name: String, png: String) -> Result<Media, String> {
    if png.len() > 6_000_000 { return Err("The PNG icon is too large.".into()); }
    let bytes = STANDARD.decode(png).map_err(error)?;
    if !bytes.starts_with(b"\x89PNG\r\n\x1a\n\x00\x00\x00\x0dIHDR") {
        return Err("Invalid PNG icon.".into());
    }
    let folder = folder(&app)?;
    let mut temp = stage(&folder, "png")?;
    temp.write_all(&bytes).map_err(error)?;
    finish(&app, temp, &folder, &name, "png")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn library_retains_independent_files_without_overwriting() {
        let source = tempfile::NamedTempFile::new().unwrap();
        fs::write(source.path(), b"original").unwrap();
        let folder = tempfile::tempdir().unwrap();
        let mut first = stage(folder.path(), "png").unwrap();
        std::io::copy(&mut fs::File::open(source.path()).unwrap(), &mut first).unwrap();
        assert!(entries(folder.path()).unwrap().is_empty());
        let first = retain(first, folder.path(), "My icon", "png").unwrap();
        let mut second = stage(folder.path(), "png").unwrap();
        second.write_all(b"another").unwrap();
        let second = retain(second, folder.path(), "My icon", "png").unwrap();
        assert_ne!(first, second);
        drop(source);
        assert_eq!(fs::read(first).unwrap(), b"original");
        assert_eq!(fs::read(second).unwrap(), b"another");
        assert_eq!(entries(folder.path()).unwrap().len(), 2);
    }
}
