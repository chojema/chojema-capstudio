mod asset_library;
mod camtasia;
mod export;
mod capture_bundle;
mod engine_download;
mod project_media;
mod subtitles;
mod recording;
mod recording_archive;
mod render;
mod transitions;
mod trec_cursor;

use recording::Target;
use render::{Kind, Media, Project};
use std::{
    collections::hash_map::DefaultHasher,
    fs,
    hash::{Hash, Hasher},
    path::{Path, PathBuf},
    sync::{
        Mutex,
        atomic::{AtomicBool, AtomicU32, Ordering},
    },
};
use tauri::{AppHandle, DragDropEvent, Emitter, Manager, RunEvent, State, WindowEvent};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind, MessageDialogResult};
#[cfg(any(windows, target_os = "macos"))]
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};

#[derive(Default)]
struct Session {
    project: Mutex<Option<PathBuf>>,
    recorder: Mutex<Option<ActiveRecording>>,
    exporting: Mutex<()>,
    dropped_media: Mutex<Option<(u32, Vec<PathBuf>)>>,
    drop_id: AtomicU32,
    // Set once the editor has agreed to quit; until then close and quit requests go to the editor.
    quitting: AtomicBool,
}

struct ActiveRecording {
    bundle: Option<capture_bundle::Bundle>,
    segments: Vec<capture_bundle::Completed>,
    warnings: Vec<String>,
    target: Target,
    options: capture_bundle::Options,
    folder: PathBuf,
    destination: PathBuf,
}

impl ActiveRecording {
    fn start_segment(&self, app: &AppHandle) -> Result<capture_bundle::Bundle, String> {
        capture_bundle::Bundle::start(app, &tool(app, "ffmpeg"), &tool(app, "ffprobe"),
            &self.folder, self.target.clone(), self.options)
    }
}

fn error(e: impl std::fmt::Display) -> String {
    e.to_string()
}

fn tool(app: &AppHandle, name: &str) -> PathBuf {
    let filename = format!("{name}{}", std::env::consts::EXE_SUFFIX);
    let dirs = [
        std::env::var_os("CAPSTUDIO_FFMPEG_DIR").map(PathBuf::from),
        stored_engine(app),
        app.path().resource_dir().ok(),
        #[cfg(target_os = "macos")]
        Some(PathBuf::from("/opt/homebrew/bin")),
        #[cfg(target_os = "macos")]
        Some(PathBuf::from("/usr/local/bin")),
        #[cfg(windows)]
        Some(PathBuf::from("C:/ffmpeg/bin")),
    ];
    dirs.into_iter()
        .flatten()
        .map(|dir| dir.join(&filename))
        .find(|path| path.is_file())
        .unwrap_or_else(|| PathBuf::from(filename))
}

fn engine_settings(app: &AppHandle) -> Option<PathBuf> {
    Some(app.path().app_config_dir().ok()?.join("media-engine.json"))
}

fn stored_engine(app: &AppHandle) -> Option<PathBuf> {
    let path = engine_settings(app)?;
    serde_json::from_slice(&fs::read(path).ok()?).ok()
}

fn available(binary: &Path) -> bool {
    render::command(binary)
        .arg("-version")
        .output()
        .is_ok_and(|output| output.status.success())
}

#[tauri::command]
async fn media_engine_ready(app: AppHandle) -> bool {
    ["ffmpeg", "ffprobe"]
        .iter()
        .all(|name| available(&tool(&app, name)))
}

#[tauri::command]
async fn set_media_engine(app: AppHandle) -> Result<bool, String> {
    let Some(entry) = app
        .dialog()
        .file()
        .set_title("Choose the folder containing FFmpeg and FFprobe")
        .blocking_pick_folder()
    else {
        return Ok(false);
    };
    let folder = local_path(&entry.into_path().map_err(error)?)?;
    for name in ["ffmpeg", "ffprobe"] {
        let binary = folder.join(format!("{name}{}", std::env::consts::EXE_SUFFIX));
        if !binary.is_file() || !available(&binary) {
            return Err(format!("Could not run {}.", binary.display()));
        }
    }
    store_engine(&app, &folder)?;
    Ok(true)
}

fn store_engine(app: &AppHandle, folder: &Path) -> Result<(), String> {
    let path = engine_settings(app).ok_or("Could not find the CapStudio settings folder.")?;
    let parent = path.parent().ok_or("Could not find the settings folder.")?;
    fs::create_dir_all(parent).map_err(error)?;
    let mut output = tempfile::NamedTempFile::new_in(parent).map_err(error)?;
    serde_json::to_writer(&mut output, folder).map_err(error)?;
    output.persist(path).map_err(error)?;
    Ok(())
}

/// Raw bytes of a chosen .srt file (base64); the editor decodes UTF-8 or legacy Korean text itself.
#[tauri::command]
async fn pick_subtitles(app: AppHandle) -> Result<Option<String>, String> {
    use base64::Engine;
    let Some(file) = app
        .dialog()
        .file()
        .set_title("Import subtitles")
        .add_filter("SubRip subtitles", &["srt"])
        .blocking_pick_file()
    else {
        return Ok(None);
    };
    let path = local_path(&file.into_path().map_err(error)?)?;
    if fs::metadata(&path).map_err(error)?.len() > 4_000_000 {
        return Err("The subtitle file is too large.".into());
    }
    Ok(Some(base64::engine::general_purpose::STANDARD.encode(fs::read(&path).map_err(error)?)))
}

#[tauri::command]
fn parse_subtitles(text: String) -> Vec<subtitles::Cue> {
    subtitles::parse(&text)
}

#[tauri::command]
async fn export_subtitles(app: AppHandle, cues: Vec<subtitles::Cue>) -> Result<Option<PathBuf>, String> {
    if cues.is_empty() || cues.len() > subtitles::MAX_CUES {
        return Err("There are no text clips to export as subtitles.".into());
    }
    let Some(file) = app
        .dialog()
        .file()
        .set_title("Export subtitles")
        .add_filter("SubRip subtitles", &["srt"])
        .set_file_name("CapStudio.srt")
        .blocking_save_file()
    else {
        return Ok(None);
    };
    let selected = file.into_path().map_err(error)?.with_extension("srt");
    let parent = local_path(selected.parent().ok_or("Choose a subtitle location.")?)?;
    let path = parent.join(selected.file_name().ok_or("Choose a subtitle file name.")?);
    let mut output = tempfile::NamedTempFile::new_in(&parent).map_err(error)?;
    // The byte order mark helps Windows players detect UTF-8.
    std::io::Write::write_all(&mut output, format!("\u{feff}{}", subtitles::format(&cues)).as_bytes()).map_err(error)?;
    output.persist(&path).map_err(error)?;
    Ok(Some(path))
}

#[tauri::command]
fn engine_download_supported() -> bool {
    engine_download::sources().is_some()
}

#[tauri::command]
async fn download_media_engine(
    app: AppHandle,
    state: State<'_, Session>,
    progress: tauri::ipc::Channel<engine_download::Progress>,
) -> Result<(), String> {
    let _busy = state.exporting.try_lock().map_err(|_| "Another task is in progress.")?;
    render::CANCEL.store(false, Ordering::SeqCst);
    let target = app.path().app_local_data_dir().map_err(error)?.join("ffmpeg");
    let folder = engine_download::install(&target, |event| { let _ = progress.send(event); })?;
    for name in ["ffmpeg", "ffprobe"] {
        if !available(&folder.join(format!("{name}{}", std::env::consts::EXE_SUFFIX))) {
            return Err(format!("The downloaded {name} could not run."));
        }
    }
    store_engine(&app, &folder)
}

#[tauri::command]
fn cancel_task() {
    render::CANCEL.store(true, Ordering::SeqCst);
}

const RECOVERY_LIMIT: u64 = 12_000_000;

fn recovery_file(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(app.path().app_data_dir().map_err(error)?.join("recovery.json"))
}

fn clear_recovery(app: &AppHandle) {
    if let Ok(path) = recovery_file(app) {
        let _ = fs::remove_file(path);
    }
}

#[derive(serde::Serialize, serde::Deserialize)]
struct Recovery {
    folder: Option<PathBuf>,
    project: Project,
}

/// Keeps a copy of unsaved edits so they survive a crash; removed on save, new, open and a confirmed quit.
#[tauri::command]
async fn write_recovery(app: AppHandle, state: State<'_, Session>, mut project: Project) -> Result<(), String> {
    project.validate()?;
    for entry in &mut project.media {
        entry.waveform = None;
        if entry.kind == Kind::Cursor {
            entry.cursor_events = None;
            entry.object_png = None;
        }
    }
    let folder = state.project.lock().map_err(error)?.clone();
    let path = recovery_file(&app)?;
    let parent = path.parent().ok_or("Missing data folder.")?;
    fs::create_dir_all(parent).map_err(error)?;
    let mut output = tempfile::NamedTempFile::new_in(parent).map_err(error)?;
    serde_json::to_writer(&mut output, &Recovery { folder, project }).map_err(error)?;
    if output.as_file().metadata().map_err(error)?.len() > RECOVERY_LIMIT {
        return Err("Project file is too large.".into());
    }
    output.persist(path).map_err(error)?;
    Ok(())
}

fn load_recovery(app: &AppHandle) -> Option<Recovery> {
    let path = recovery_file(app).ok()?;
    let recovery = (fs::metadata(&path).ok()?.len() <= RECOVERY_LIMIT)
        .then(|| serde_json::from_slice::<Recovery>(&fs::read(&path).ok()?).ok())
        .flatten()
        .filter(|recovery| recovery.project.validate().is_ok());
    if recovery.is_none() {
        clear_recovery(app);
    }
    recovery
}

/// Unsaved work left by a crash, prepared like an opened project; nothing changes until `accept_recovery`.
#[tauri::command]
async fn read_recovery(app: AppHandle) -> Result<Option<Project>, String> {
    let Some(mut recovery) = load_recovery(&app) else { return Ok(None); };
    prepare_media(&app, &mut recovery.project)?;
    Ok(Some(recovery.project))
}

#[tauri::command]
fn accept_recovery(app: AppHandle, state: State<'_, Session>) -> Result<(), String> {
    let folder = load_recovery(&app).and_then(|recovery| recovery.folder);
    // Saving goes back to the original project folder only while it still holds a project.
    *state.project.lock().map_err(error)? = folder.filter(|folder| folder.join("edit.json").is_file());
    Ok(())
}

#[tauri::command]
async fn confirm_choice(window: tauri::WebviewWindow, message: String, ok: String, cancel: String) -> bool {
    let choice = window
        .dialog()
        .message(message)
        .kind(MessageDialogKind::Warning)
        .parent(&window)
        .buttons(MessageDialogButtons::OkCancelCustom(ok.clone(), cancel))
        .blocking_show_with_result();
    matches!(choice, MessageDialogResult::Ok) || matches!(choice, MessageDialogResult::Custom(label) if label == ok)
}

#[tauri::command]
fn discard_recovery(app: AppHandle) {
    clear_recovery(&app);
}

fn asset(app: &AppHandle, path: &Path) -> Result<(), String> {
    app.asset_protocol_scope().allow_file(path).map_err(error)
}

fn media_id(path: &Path) -> String {
    let mut hasher = DefaultHasher::new();
    path.hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}

fn inspect_media(app: &AppHandle, path: &Path) -> Result<Media, String> {
    let path = media_path(path)?;
    let mut media = render::probe(&tool(app, "ffprobe"), &path, media_id(&path))?;
    asset(app, &path)?;
    prepare_previews(app, &mut media);
    Ok(media)
}

fn media_path(path: &Path) -> Result<PathBuf, String> {
    let resolved = local_path(path)?;
    if !resolved.is_file() || render::kind(&resolved).is_none() {
        return Err(format!("Unsupported local media file: {}", path.display()));
    }
    Ok(resolved)
}

fn local_path(path: &Path) -> Result<PathBuf, String> {
    if !path.is_absolute() {
        return Err("An absolute local path is required.".into());
    }
    #[cfg(windows)]
    if matches!(path.components().next(), Some(std::path::Component::Prefix(prefix))
        if !matches!(prefix.kind(), std::path::Prefix::Disk(_) | std::path::Prefix::VerbatimDisk(_)))
    {
        return Err("Only local drives are supported.".into());
    }
    let resolved = fs::canonicalize(path).map_err(error)?;
    #[cfg(windows)]
    if matches!(resolved.components().next(), Some(std::path::Component::Prefix(prefix))
        if !matches!(prefix.kind(), std::path::Prefix::Disk(_) | std::path::Prefix::VerbatimDisk(_)))
    {
        return Err("Only local drives are supported.".into());
    }
    Ok(resolved)
}

fn prepare_previews(app: &AppHandle, media: &mut Media) {
    // The waveform reads the whole source (slow for large or cloud-only files), so the editor requests it after import.
    media.thumbnail = match media.kind {
        Kind::Image => Some(media.path.clone()),
        Kind::Audio => None,
        _ => preview_cache_image(app, &media.path, &media.id, media.frames, false, false),
    };
}

fn preview_cache_image(
    app: &AppHandle, media_path: &Path, id: &str, frames: u32, audio: bool, denoise: bool,
) -> Option<PathBuf> {
    let folder = app.path().app_cache_dir().ok()?.join("thumbnails");
    fs::create_dir_all(&folder).ok()?;
    let mut hasher = DefaultHasher::new();
    fs::metadata(media_path)
        .ok()?
        .modified()
        .ok()?
        .hash(&mut hasher);
    let suffix = match (audio, denoise) {
        (true, true) => "-denoise-peaks.png",
        (true, false) => "-peaks.png",
        (false, _) => ".jpg",
    };
    let path = folder.join(format!("{}-{:x}{suffix}", id, hasher.finish()));
    if !path.is_file() {
        let temp = tempfile::Builder::new()
            .suffix(suffix)
            .tempfile_in(&folder)
            .ok()?;
        let mut command = render::command(&tool(app, "ffmpeg"));
        command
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
            .arg(media_path);
        if audio {
            command.args(["-filter_complex", &render::waveform_filter(frames, denoise)]);
        } else {
            command.args(["-an", "-vf", "scale=320:-2"]);
        }
        render::checked(
            command
                .args(["-frames:v", "1", "-update", "1"])
                .arg(temp.path())
                .output(),
        )
        .ok()?;
        temp.persist(&path).ok()?;
    }
    asset(app, &path).ok()?;
    Some(path)
}

fn allowed_audio_media(app: &AppHandle, path: &Path) -> Result<PathBuf, String> {
    let path = media_path(path)?;
    if !matches!(render::kind(&path), Some(Kind::Audio | Kind::Video))
        || !app.asset_protocol_scope().is_allowed(&path)
    {
        return Err("Open this audio or video in CapStudio first.".into());
    }
    Ok(path)
}

#[tauri::command]
async fn read_waveform(
    app: AppHandle, path: PathBuf, start: u32, frames: u32, columns: u32, denoise: Option<bool>,
) -> Result<Vec<u8>, String> {
    let path = allowed_audio_media(&app, &path)?;
    render::read_audio_peaks(&tool(&app, "ffmpeg"), &path, start, frames, columns, denoise.unwrap_or(false))
}

#[tauri::command]
async fn waveform_preview(
    app: AppHandle, path: PathBuf, frames: u32, denoise: Option<bool>,
) -> Result<Option<PathBuf>, String> {
    let path = allowed_audio_media(&app, &path)?;
    if !(1..=render::MAX_FRAMES).contains(&frames) {
        return Err("Invalid waveform range.".into());
    }
    // Off the async workers: a large or cloud-only source can take minutes to read.
    tauri::async_runtime::spawn_blocking(move || {
        preview_cache_image(&app, &path, &media_id(&path), frames, true, denoise.unwrap_or(false))
    })
    .await
    .map_err(error)
}

/// Ends this app's ffmpeg and ffprobe children (waveforms, previews, exports) so they do not outlive it.
fn stop_media_tools() {
    #[cfg(unix)]
    for name in ["ffmpeg", "ffprobe"] {
        let _ = std::process::Command::new("pkill")
            .args(["-P", &std::process::id().to_string(), "-x", name])
            .status();
    }
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
        use windows_sys::Win32::System::Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
        };
        use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_TERMINATE, TerminateProcess};
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot == INVALID_HANDLE_VALUE {
            return;
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let me = std::process::id();
        let mut more = Process32FirstW(snapshot, &mut entry) != 0;
        while more {
            let len = entry.szExeFile.iter().position(|&c| c == 0).unwrap_or(entry.szExeFile.len());
            let name = String::from_utf16_lossy(&entry.szExeFile[..len]).to_ascii_lowercase();
            if entry.th32ParentProcessID == me && (name == "ffmpeg.exe" || name == "ffprobe.exe") {
                let process = OpenProcess(PROCESS_TERMINATE, 0, entry.th32ProcessID);
                if !process.is_null() {
                    TerminateProcess(process, 1);
                    CloseHandle(process);
                }
            }
            more = Process32NextW(snapshot, &mut entry) != 0;
        }
        CloseHandle(snapshot);
    }
}

#[derive(serde::Serialize)]
struct ImportResult {
    media: Vec<Media>,
    errors: Vec<String>,
}

#[tauri::command]
async fn import_media(app: AppHandle) -> Result<ImportResult, String> {
    let extensions: Vec<_> = render::VIDEO
        .iter()
        .chain(render::IMAGE)
        .chain(render::AUDIO)
        .copied()
        .collect();
    let files = app
        .dialog()
        .file()
        .set_title("Import media")
        .add_filter("Video, image, audio, recording", &[&extensions[..], &[recording_archive::EXTENSION]].concat())
        .blocking_pick_files();
    let paths = files
        .unwrap_or_default()
        .into_iter()
        .map(|item| item.into_path().map_err(error))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(inspect_files(&app, paths))
}

fn inspect_files(app: &AppHandle, paths: Vec<PathBuf>) -> ImportResult {
    let mut result = ImportResult {
        media: Vec::new(),
        errors: Vec::new(),
    };
    for path in paths {
        let is_archive = path
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case(recording_archive::EXTENSION));
        let inspected = if is_archive {
            open_archive(app, &path)
        } else {
            inspect_media(app, &path).map(|media| vec![media])
        };
        match inspected {
            Ok(media) => result.media.extend(media),
            Err(report) => result.errors.push(format!("{}: {report}", path.display())),
        }
    }
    result
}

fn open_archive(app: &AppHandle, archive: &Path) -> Result<Vec<Media>, String> {
    let archive = local_path(archive)?;
    if !archive.is_file() {
        return Err("The recording archive was not found.".into());
    }
    let folder = recording_archive::ensure_extracted(app, &archive)?;
    capture_bundle::open_group(app, &folder, &archive)
}

#[tauri::command]
async fn import_dropped_media(
    app: AppHandle,
    state: State<'_, Session>,
    id: u32,
) -> Result<ImportResult, String> {
    Ok(inspect_files(&app, dropped_paths(&state, id)?))
}

fn dropped_paths(state: &Session, id: u32) -> Result<Vec<PathBuf>, String> {
    let mut drop = state.dropped_media.lock().map_err(error)?;
    if drop.as_ref().is_none_or(|(expected, _)| *expected != id) {
        return Err("The file drop is no longer available.".into());
    }
    Ok(drop.take().unwrap().1)
}

#[derive(Clone, Default, serde::Serialize)]
struct MediaDrop {
    #[serde(skip_serializing_if = "Option::is_none")]
    id: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    x: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    y: Option<f64>,
}

fn file_drop(window: &tauri::Window, event: &WindowEvent) {
    if window.label() != "main" {
        return;
    }
    let WindowEvent::DragDrop(event) = event else {
        return;
    };
    let mut payload = MediaDrop::default();
    let position = match event {
        DragDropEvent::Enter { paths, position } if !paths.is_empty() => Some(position),
        DragDropEvent::Over { position } => Some(position),
        DragDropEvent::Drop { paths, position } if !paths.is_empty() => {
            let state = window.state::<Session>();
            let id = state.drop_id.fetch_add(1, Ordering::Relaxed);
            if let Ok(mut dropped) = state.dropped_media.lock() {
                *dropped = Some((id, paths.clone()));
                payload.id = Some(id);
            }
            Some(position)
        }
        _ => None,
    };
    if let Some(position) = position {
        // Wry reports Cocoa points on macOS and client pixels on Windows.
        let scale = if cfg!(windows) {
            window.scale_factor().unwrap_or(1.0)
        } else {
            1.0
        };
        payload.x = Some(position.x / scale);
        payload.y = Some(position.y / scale);
    }
    let _ = window.emit_to("main", "capstudio://media-drop", payload);
}

#[tauri::command]
fn new_project(app: AppHandle, state: State<'_, Session>) -> Result<(), String> {
    *state.project.lock().map_err(error)? = None;
    clear_recovery(&app);
    Ok(())
}

#[tauri::command]
async fn open_project(
    app: AppHandle,
    state: State<'_, Session>,
) -> Result<Option<Project>, String> {
    let Some(folder) = app
        .dialog()
        .file()
        .set_title("Open .capstudio project folder")
        .blocking_pick_folder()
    else {
        return Ok(None);
    };
    let folder = local_path(&folder.into_path().map_err(error)?)?;
    let path = folder.join("edit.json");
    if !path.is_file()
        && folder
            .join(capstudio_core::manifest::MANIFEST_FILE)
            .is_file()
    {
        let project = capture_bundle::open(&app, &folder)?;
        *state.project.lock().map_err(error)? = Some(folder);
        clear_recovery(&app);
        return Ok(Some(project));
    }
    if fs::metadata(&path).map_err(error)?.len() > 12_000_000 {
        return Err("Project file is too large.".into());
    }
    let mut project: Project =
        serde_json::from_slice(&fs::read(path).map_err(error)?).map_err(error)?;
    project_media::resolve(&mut project, &folder);
    project.validate()?;
    prepare_media(&app, &mut project)?;
    *state.project.lock().map_err(error)? = Some(folder);
    clear_recovery(&app);
    Ok(Some(project))
}

/// Authorizes and previews a loaded project's media, marking files that are no longer reachable.
fn prepare_media(app: &AppHandle, project: &mut Project) -> Result<(), String> {
    for entry in &project.media {
        // Recreate a recording's working copy from its archive when the copy was removed.
        if let Some(group) = &entry.group
            && !entry.path.is_file()
            && group.archive.is_file()
        {
            let _ = recording_archive::ensure_extracted(app, &group.archive);
        }
    }
    for entry in &mut project.media {
        if entry.kind == Kind::Object || entry.camtasia_stream.is_some() {
            continue;
        }
        entry.thumbnail = None;
        entry.waveform = None;
        entry.missing = true;
        if let Ok(path) = media_path(&entry.path) {
            entry.path = path;
            if asset(app, &entry.path).is_ok() {
                entry.missing = false;
                if entry.kind == Kind::Cursor {
                    render::load_cursor(entry)?;
                } else {
                    prepare_previews(app, entry);
                }
            }
        }
    }
    Ok(())
}

#[tauri::command]
async fn import_camtasia(
    app: AppHandle,
    state: State<'_, Session>,
) -> Result<Option<camtasia::Imported>, String> {
    let Some(file) = app
        .dialog()
        .file()
        .set_title("Import Camtasia project")
        .add_filter("Camtasia project", &["tscproj", "cmproj"])
        .blocking_pick_file()
    else {
        return Ok(None);
    };
    let path = local_path(&file.into_path().map_err(error)?)?;
    let imported = camtasia::import(&app, &path)?;
    *state.project.lock().map_err(error)? = None;
    Ok(Some(imported))
}

#[tauri::command]
async fn relink_camtasia(app: AppHandle, project: Project) -> Result<Option<camtasia::Relinked>, String> {
    project.validate()?;
    let Some(folder) = app.dialog().file().set_title("Locate Camtasia media folder").blocking_pick_folder() else {
        return Ok(None);
    };
    let folder = local_path(&folder.into_path().map_err(error)?)?;
    camtasia::relink(&app, &folder, project).map(Some)
}

#[tauri::command]
async fn export_camtasia(app: AppHandle, project: Project) -> Result<Option<PathBuf>, String> {
    let Some(file) = app
        .dialog()
        .file()
        .set_title("Export editable Camtasia project")
        .add_filter("Camtasia project", &["tscproj"])
        .set_file_name("CapStudio.tscproj")
        .blocking_save_file()
    else {
        return Ok(None);
    };
    let path = file.into_path().map_err(error)?;
    camtasia::export(&app, &project, &path)?;
    Ok(Some(path))
}

/// Where a project was saved and which media entries now point at copies inside its folder.
#[derive(serde::Serialize)]
struct Saved {
    folder: PathBuf,
    media: Vec<(String, PathBuf)>,
}

#[tauri::command]
async fn save_project(
    app: AppHandle,
    state: State<'_, Session>,
    mut project: Project,
) -> Result<Option<Saved>, String> {
    project.validate()?;
    for entry in &mut project.media {
        entry.waveform = None;
        if entry.kind == Kind::Cursor {
            entry.cursor_events = None;
            entry.object_png = None;
        }
    }
    let current = state.project.lock().map_err(error)?.clone();
    let folder = if let Some(folder) = current {
        folder
    } else {
        let Some(entry) = app
            .dialog()
            .file()
            .set_title("Save .capstudio project folder")
            .set_file_name("Project.capstudio")
            .blocking_save_file()
        else {
            return Ok(None);
        };
        let new_path = entry
            .into_path()
            .map_err(error)?
            .with_extension("capstudio");
        let parent = local_path(new_path.parent().ok_or("Choose a project location.")?)?;
        let folder = parent.join(new_path.file_name().ok_or("Choose a project name.")?);
        match fs::create_dir(&folder) {
            Ok(()) => {}
            Err(e)
                if e.kind() == std::io::ErrorKind::AlreadyExists
                    && folder.is_dir()
                    && !folder.is_symlink() =>
            {
                if fs::read_dir(&folder).map_err(error)?.next().is_some() {
                    return Err("Choose an empty folder or a new project name.".into());
                }
            }
            Err(e) => return Err(error(e)),
        }
        folder
    };
    let moved = project_media::collect(&mut project, &folder)?;
    for (_, path) in &moved {
        asset(&app, path)?;
    }
    let mut output = tempfile::NamedTempFile::new_in(&folder).map_err(error)?;
    serde_json::to_writer_pretty(&mut output, &project_media::portable(&project, &folder)).map_err(error)?;
    if output.as_file().metadata().map_err(error)?.len() > 12_000_000 {
        return Err("Project file is too large.".into());
    }
    output.as_file().sync_all().map_err(error)?;
    output.persist(folder.join("edit.json")).map_err(error)?;
    *state.project.lock().map_err(error)? = Some(folder.clone());
    clear_recovery(&app);
    Ok(Some(Saved { folder, media: moved }))
}

#[tauri::command]
async fn export_project(
    app: AppHandle,
    state: State<'_, Session>,
    mut project: Project,
    options: export::Options,
    progress: tauri::ipc::Channel<serde_json::Value>,
) -> Result<Option<ExportResult>, String> {
    let _exporting = state
        .exporting
        .try_lock()
        .map_err(|_| "An export is already in progress.")?;
    project.validate()?;
    let active_tracks: Vec<_> = (0..project.muted.len())
        .map(|track| project.track_mode(track) != render::TrackMode::Off)
        .collect();
    for media in &mut project.media {
        let used = project
            .clips
            .iter()
            .any(|clip| clip.media_id == media.id && active_tracks[clip.track as usize]);
        if used && media.kind != Kind::Object {
            media.path =
                media_path(&media.path).map_err(|_| format!("Missing media: {}", media.name))?;
            if !app.asset_protocol_scope().is_allowed(&media.path) {
                return Err(format!(
                    "Reopen the project to authorize access to {}.",
                    media.name
                ));
            }
            media.missing = false;
        }
    }
    let Some(entry) = app
        .dialog()
        .file()
        .set_title("Export MP4")
        .add_filter("MP4", &["mp4"])
        .set_file_name("CapStudio.mp4")
        .blocking_save_file()
    else {
        return Ok(None);
    };
    let selected = entry.into_path().map_err(error)?;
    if !selected
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("mp4"))
    {
        return Err("Choose a file name ending in .mp4.".into());
    }
    let parent = local_path(selected.parent().ok_or("Choose an export location.")?)?;
    let path = parent.join(selected.file_name().ok_or("Choose an export file name.")?);
    let existing = fs::canonicalize(&path).ok();
    if project.media.iter().any(|media| {
        fs::canonicalize(&media.path)
            .ok()
            .is_some_and(|input| Some(&input) == existing.as_ref())
    }) {
        return Err("The export location points to a source media file.".into());
    }
    let mut temporary = tempfile::Builder::new()
        .suffix(".mp4")
        .tempfile_in(parent)
        .map_err(error)?;
    let notify = |event: export::Progress<'_>| {
        if let Ok(message) = serde_json::to_value(event) {
            let _ = progress.send(message);
        }
    };
    render::CANCEL.store(false, Ordering::SeqCst);
    let outcome = export::export(&tool(&app, "ffmpeg"), &project, &mut temporary, &options, notify)?;
    notify(export::Progress::Saving);
    temporary.as_file().sync_all().map_err(error)?;
    temporary.persist(&path).map_err(error)?;
    Ok(Some(ExportResult { path, outcome }))
}

#[tauri::command]
async fn save_frame(app: AppHandle, state: State<'_, Session>, mut project: Project, frame: u32) -> Result<Option<PathBuf>, String> {
    let _exporting = state.exporting.try_lock().map_err(|_| "An export is already in progress.")?;
    let Some(folder) = state.project.lock().map_err(error)?.clone() else { return Ok(None); };
    project.validate()?;
    for media in &mut project.media {
        if media.kind != Kind::Object {
            media.missing = true;
            if let Ok(path) = media_path(&media.path)
                && app.asset_protocol_scope().is_allowed(&path)
            {
                media.path = path;
                media.missing = false;
            }
        }
    }
    render::save_frame_image(&tool(&app, "ffmpeg"), &project, frame, &folder).map(Some)
}

#[derive(serde::Serialize)]
struct ExportResult {
    path: PathBuf,
    #[serde(flatten)]
    outcome: export::Outcome,
}

/// Hardware H.264 encoders that work on this machine with the configured FFmpeg.
#[tauri::command]
async fn hardware_encoders(app: AppHandle) -> Vec<String> {
    export::hardware_encoders(&tool(&app, "ffmpeg"))
}

#[tauri::command]
fn capture_sources(app: AppHandle, include_windows: bool) -> Result<recording::Sources, String> {
    recording::sources(&app, include_windows)
}

#[tauri::command]
async fn capture_preview(app: AppHandle, display: String) -> Result<String, String> {
    recording::check_permission()?;
    recording::hide_identifiers(&app);
    let binary = tool(&app, "ffmpeg");
    let window = app
        .get_webview_window("main")
        .ok_or("CapStudio window unavailable.")?;
    window.hide().map_err(error)?;
    let result = recording::preview(&app, &binary, display);
    window.show().map_err(error)?;
    let _ = window.set_focus();
    result
}

#[tauri::command]
async fn identify_monitors(app: AppHandle, korean: bool) -> Result<(), String> {
    recording::identify(&app, korean)
}

#[tauri::command]
fn recording_location(app: AppHandle) -> Result<recording_archive::Location, String> {
    recording_archive::location(&app)
}

#[tauri::command]
async fn change_recording_location(app: AppHandle, reset: bool) -> Result<Option<recording_archive::Location>, String> {
    if reset {
        return recording_archive::set_location(&app, None).map(Some);
    }
    let mut dialog = app.dialog().file().set_title("Choose the recording folder");
    if let Ok(current) = recording_archive::location(&app)
        && current.path.is_dir()
    {
        dialog = dialog.set_directory(current.path);
    }
    let Some(folder) = dialog.blocking_pick_folder() else { return Ok(None); };
    recording_archive::set_location(&app, Some(&folder.into_path().map_err(error)?)).map(Some)
}

#[tauri::command]
async fn open_recording_folder(app: AppHandle) -> Result<(), String> {
    let folder = recording_archive::location(&app)?.path;
    if !folder.is_dir() || !open_in_system(folder.as_os_str())? {
        return Err(format!("Could not open the recording folder: {}", folder.display()));
    }
    Ok(())
}

#[cfg(any(windows, target_os = "macos"))]
fn recording_shortcuts() -> [Shortcut; 2] {
    if cfg!(target_os = "macos") {
        [Shortcut::new(Some(Modifiers::META | Modifiers::SHIFT), Code::Digit2),
            Shortcut::new(Some(Modifiers::META | Modifiers::ALT), Code::Digit2)]
    } else {
        [Shortcut::new(None, Code::F9), Shortcut::new(None, Code::F10)]
    }
}

#[tauri::command]
async fn start_recording(
    app: AppHandle,
    state: State<'_, Session>,
    target: Target,
    options: capture_bundle::Options,
) -> Result<Vec<String>, String> {
    let mut recording = state.recorder.lock().map_err(error)?;
    if recording.is_some() {
        return Err("A recording is already running.".into());
    }
    let destination = recording_archive::recordings_dir(&app)?;
    recording::hide_identifiers(&app);
    let folder = app.path().app_data_dir().map_err(error)?.join("recordings");
    fs::create_dir_all(&folder).map_err(error)?;
    let mut active = ActiveRecording { bundle: None, segments: Vec::new(), warnings: Vec::new(),
        target, options, folder, destination };
    active.bundle = Some(active.start_segment(&app)?);
    *recording = Some(active);
    #[cfg(any(windows, target_os = "macos"))]
    {
        let [pause, stop] = recording_shortcuts();
        let manager = app.global_shortcut();
        let mut warnings = Vec::new();
        for (shortcut, event) in [(pause, "recording-toggle-pause"), (stop, "recording-stop")] {
            if manager.on_shortcut(shortcut, move |app, _, key| {
                if key.state() == ShortcutState::Released {
                    let _ = app.emit(event, ());
                }
            }).is_err() {
                warnings.push(shortcut.to_string());
            }
        }
        return Ok(warnings);
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    Ok(Vec::new())
}

#[derive(serde::Serialize)]
struct RecordingPause {
    paused: bool,
    warning: Option<String>,
}

#[tauri::command]
async fn toggle_recording_pause(app: AppHandle, state: State<'_, Session>) -> Result<RecordingPause, String> {
    let mut recording = state.recorder.lock().map_err(error)?;
    let active = recording.as_mut().ok_or("A recording is not running.")?;
    if active.bundle.is_none() {
        active.bundle = Some(active.start_segment(&app)?);
        return Ok(RecordingPause { paused: false, warning: None });
    }
    // shortcut: bounds FFmpeg inputs when joining many segments; batch the join if longer sessions need more pauses.
    if active.segments.len() + 1 >= capture_bundle::MAX_SEGMENTS {
        return Err("The recording has reached its pause limit. Stop it to save the current recording.".into());
    }
    let bundle = active.bundle.take().unwrap();
    let warning = match bundle.finish() {
        Ok(segment) => { active.segments.push(segment); None }
        Err(reason) => { active.warnings.push(reason.clone()); Some(reason) }
    };
    Ok(RecordingPause { paused: true, warning })
}

#[derive(serde::Serialize)]
struct RecordingResult {
    archive: PathBuf,
    media: Vec<Media>,
    warnings: Vec<String>,
}

/// Packs the finished tracks into `<Recordings>/<name>.caprec` and opens them as one group.
#[tauri::command]
async fn stop_recording(
    app: AppHandle,
    state: State<'_, Session>,
    name: String,
) -> Result<RecordingResult, String> {
    if !recording_archive::valid_name(&name) {
        return Err("Invalid recording name.".into());
    }
    let mut active = {
        let mut active = state.recorder.lock().map_err(error)?;
        active.take().ok_or("A recording is not running.")?
    };
    #[cfg(any(windows, target_os = "macos"))]
    for shortcut in recording_shortcuts() {
        if app.global_shortcut().is_registered(shortcut) {
            let _ = app.global_shortcut().unregister(shortcut);
        }
    }
    if let Some(bundle) = active.bundle.take() {
        match bundle.finish() {
            Ok(segment) => active.segments.push(segment),
            Err(reason) => active.warnings.push(reason),
        }
    }
    let destination = active.destination;
    let mut completed = match active.segments.len() {
        0 => return Err(active.warnings.join("\n")),
        1 => active.segments.pop().unwrap(),
        _ => capture_bundle::stitch(&tool(&app, "ffmpeg"), &tool(&app, "ffprobe"), &active.segments)
            .map_err(|reason| format!("{reason}\n{}", active.segments.iter()
                .map(|segment| segment.folder.display().to_string()).collect::<Vec<_>>().join("\n")))?,
    };
    completed.warnings.extend(active.warnings);
    let keep = |reason: String| format!("{reason}\n{}", completed.folder.display());
    let mut archive = recording_archive::free_path(&destination, &name);
    if let Err(reason) = recording_archive::create(&completed.folder, &completed.files, &archive) {
        let fallback = recording_archive::default_dir(&app).map_err(|err| keep(format!("{reason}\n{err}")))?;
        if fallback == destination { return Err(keep(reason)); }
        archive = recording_archive::free_path(&fallback, &name);
        recording_archive::create(&completed.folder, &completed.files, &archive)
            .map_err(|err| keep(format!("{reason}\n{err}")))?;
        completed.warnings.push(format!("The selected recording folder could not be used. Saved in {} instead.", fallback.display()));
    }
    // The finished capture folder becomes the archive's working copy.
    let folder = recording_archive::working_dir(&app, &archive)?;
    fs::create_dir_all(folder.parent().ok_or("Invalid recording cache.")?).map_err(error)?;
    let _ = fs::remove_dir_all(&folder);
    let folder = match fs::rename(&completed.folder, &folder) {
        Ok(()) => folder,
        Err(_) => recording_archive::ensure_extracted(&app, &archive)?,
    };
    let media = capture_bundle::open_group(&app, &folder, &archive)?;
    for segment in active.segments {
        let _ = fs::remove_dir_all(segment.folder);
    }
    Ok(RecordingResult { archive, media, warnings: completed.warnings })
}

#[tauri::command]
async fn confirm_unsaved(
    window: tauri::WebviewWindow,
    message: String,
    save: String,
    discard: String,
    cancel: String,
) -> String {
    let choice = window
        .dialog()
        .message(message)
        .kind(MessageDialogKind::Warning)
        .parent(&window)
        .buttons(MessageDialogButtons::YesNoCancelCustom(save.clone(), discard.clone(), cancel))
        .blocking_show_with_result();
    match choice {
        MessageDialogResult::Yes => "save",
        MessageDialogResult::No => "discard",
        MessageDialogResult::Custom(label) if label == save => "save",
        MessageDialogResult::Custom(label) if label == discard => "discard",
        _ => "cancel",
    }
    .into()
}

#[tauri::command]
fn quit_app(app: AppHandle, state: State<'_, Session>) {
    state.quitting.store(true, Ordering::SeqCst);
    clear_recovery(&app);
    app.exit(0);
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "lowercase")]
enum AboutLink {
    Github,
    Apppark,
}

#[tauri::command]
async fn open_about_link(link: AboutLink) -> Result<(), String> {
    let url = match link {
        AboutLink::Github => "https://github.com/chojema/chojema-capstudio",
        AboutLink::Apppark => "https://cantips.com/apppark",
    };
    if open_in_system(url.as_ref())? { Ok(()) } else { Err("Could not open the website.".into()) }
}

fn open_in_system(target: &std::ffi::OsStr) -> Result<bool, String> {
    #[cfg(windows)]
    let opened = {
        use std::{os::windows::ffi::OsStrExt, ptr::null};
        use windows_sys::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
        let target: Vec<u16> = target.encode_wide().chain(std::iter::once(0)).collect();
        let target = target.strip_prefix(&[92, 92, 63, 92]).unwrap_or(&target);
        unsafe {
            ShellExecuteW(std::ptr::null_mut(), null(), target.as_ptr(), null(), null(), SW_SHOWNORMAL)
                as isize > 32
        }
    };
    #[cfg(not(windows))]
    let opened = std::process::Command::new(if cfg!(target_os = "macos") { "/usr/bin/open" } else { "xdg-open" })
        .arg(target)
        .status()
        .map_err(error)?
        .success();
    Ok(opened)
}

fn close_guard(window: &tauri::Window, event: &WindowEvent) {
    if let WindowEvent::CloseRequested { api, .. } = event
        && window.label() == "main"
        && !window.state::<Session>().quitting.load(Ordering::SeqCst)
    {
        api.prevent_close();
        let _ = window.emit("close-requested", ());
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default();
    #[cfg(any(windows, target_os = "macos"))]
    let builder = builder.plugin(tauri_plugin_global_shortcut::Builder::new().build());
    builder
        .manage(Session::default())
        .plugin(tauri_plugin_dialog::init())
        .menu(|app| {
            let menu = tauri::menu::Menu::default(app)?;
            // tao has no applicationShouldTerminate, so the predefined Quit (terminate:) skips ExitRequested.
            // Replace it with a Cmd+Q item that asks the editor first.
            #[cfg(target_os = "macos")]
            if let Some(tauri::menu::MenuItemKind::Submenu(app_menu)) = menu.items()?.first() {
                let items = app_menu.items()?;
                if let Some(tauri::menu::MenuItemKind::Predefined(_)) = items.last() {
                    app_menu.remove_at(items.len() - 1)?;
                    let label = format!("Quit {}", app.package_info().name);
                    app_menu.append(&tauri::menu::MenuItem::with_id(app, "quit", label, true, Some("CmdOrCtrl+Q"))?)?;
                }
            }
            #[cfg(target_os = "macos")]
            let about_menu = menu.items()?.into_iter().next();
            #[cfg(not(target_os = "macos"))]
            let about_menu = menu.get(tauri::menu::HELP_SUBMENU_ID);
            if let Some(tauri::menu::MenuItemKind::Submenu(about_menu)) = about_menu {
                let label = format!("About {}", app.package_info().name);
                about_menu.remove_at(0)?;
                about_menu.insert(&tauri::menu::MenuItem::with_id(app, "about", label, true, None::<&str>)?, 0)?;
            }
            Ok(menu)
        })
        .on_menu_event(|app, event| {
            if event.id() == "quit" {
                let _ = app.emit("close-requested", ());
            } else if event.id() == "about" {
                let _ = app.emit("show-about", ());
            }
        })
        .on_window_event(|window, event| {
            file_drop(window, event);
            close_guard(window, event);
        })
        .invoke_handler(tauri::generate_handler![
            media_engine_ready,
            set_media_engine,
            engine_download_supported,
            pick_subtitles,
            parse_subtitles,
            export_subtitles,
            download_media_engine,
            cancel_task,
            write_recovery,
            read_recovery,
            accept_recovery,
            confirm_choice,
            discard_recovery,
            import_media,
            import_dropped_media,
            read_waveform,
            waveform_preview,
            asset_library::list_personal_media,
            asset_library::import_personal_media,
            asset_library::save_personal_copy,
            asset_library::save_personal_png,
            new_project,
            open_project,
            import_camtasia,
            relink_camtasia,
            export_camtasia,
            save_project,
            export_project,
            save_frame,
            capture_sources,
            capture_preview,
            identify_monitors,
            recording_location,
            change_recording_location,
            open_recording_folder,
            start_recording,
            toggle_recording_pause,
            stop_recording,
            confirm_unsaved,
            quit_app,
            hardware_encoders,
            open_about_link
        ])
        .build(tauri::generate_context!())
        .expect("error while running CapStudio")
        .run(|app, event| {
            // Cmd+Q and other app-level quits skip CloseRequested, so route them to the editor too.
            if let RunEvent::ExitRequested { api, code: None, .. } = &event
                && !app.state::<Session>().quitting.load(Ordering::SeqCst)
            {
                api.prevent_exit();
                let _ = app.emit("close-requested", ());
            }
            if let RunEvent::Exit = event {
                stop_media_tools();
            }
        });
}
