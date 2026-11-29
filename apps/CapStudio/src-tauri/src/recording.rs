use crate::{error, render};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde::{Deserialize, Serialize};
use std::{
    io::{Read, Seek, Write},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::atomic::{AtomicU32, Ordering},
    time::Duration,
};
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};
use tempfile::{Builder, TempPath};

const PAD: &str = "pad=ceil(iw/2)*2:ceil(ih/2)*2";

#[derive(Clone, Deserialize, Serialize)]
struct Display {
    id: String,
    x: i32,
    y: i32,
    width: u32,
    height: u32,
}

#[derive(Deserialize, Serialize)]
struct Window {
    id: String,
    title: String,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Sources {
    displays: Vec<Display>,
    windows: Vec<Window>,
    window_supported: bool,
}

#[derive(Clone, Deserialize)]
pub struct Region {
    x: u32,
    y: u32,
    width: u32,
    height: u32,
}

impl Region {
    fn fits(&self, display: &Display) -> bool {
        self.width >= 16
            && self.height >= 16
            && self
                .x
                .checked_add(self.width)
                .is_some_and(|right| right <= display.width)
            && self
                .y
                .checked_add(self.height)
                .is_some_and(|bottom| bottom <= display.height)
    }
}

#[derive(Clone, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Target {
    Monitor { display: String },
    Window { window: String },
    All,
    Region { display: String, region: Region },
}

impl Sources {
    fn display(&self, id: &str) -> Result<&Display, String> {
        self.displays
            .iter()
            .find(|item| item.id == id)
            .ok_or_else(|| "The selected monitor is no longer available.".into())
    }

    fn window(&self, id: String) -> Result<Window, String> {
        self.windows
            .iter()
            .find(|item| item.id == id)
            .map(|item| Window {
                id: item.id.clone(),
                title: item.title.clone(),
            })
            .ok_or_else(|| "The selected app window is no longer available.".into())
    }
}

pub fn sources(app: &AppHandle, include_windows: bool) -> Result<Sources, String> {
    platform::sources(app, include_windows)
}

pub fn cursor_area(
    app: &AppHandle,
    target: &Target,
) -> Result<crate::capture_bundle::Area, String> {
    use crate::capture_bundle::{Area, Bounds};
    let current = sources(app, false)?;
    let rect = match target {
        Target::Window { window } => return Ok(Area::Window(window.parse().map_err(error)?)),
        Target::Monitor { display } => {
            let d = current.display(display)?;
            Bounds {
                x: f64::from(d.x),
                y: f64::from(d.y),
                width: f64::from(d.width),
                height: f64::from(d.height),
            }
        }
        Target::Region { display, region } => {
            let d = current.display(display)?;
            if !region.fits(d) {
                return Err("Invalid recording region.".into());
            }
            Bounds {
                x: f64::from(d.x) + f64::from(region.x),
                y: f64::from(d.y) + f64::from(region.y),
                width: f64::from(region.width),
                height: f64::from(region.height),
            }
        }
        Target::All => {
            let x = current
                .displays
                .iter()
                .map(|d| d.x)
                .min()
                .ok_or("No displays are available.")?;
            let y = current
                .displays
                .iter()
                .map(|d| d.y)
                .min()
                .ok_or("No displays are available.")?;
            let w = current
                .displays
                .iter()
                .map(|d| f64::from(d.x) + f64::from(d.width))
                .fold(f64::from(x), f64::max);
            let h = current
                .displays
                .iter()
                .map(|d| f64::from(d.y) + f64::from(d.height))
                .fold(f64::from(y), f64::max);
            Bounds {
                x: f64::from(x),
                y: f64::from(y),
                width: w - f64::from(x),
                height: h - f64::from(y),
            }
        }
    };
    Ok(Area::Rectangle(rect))
}

pub fn check_permission() -> Result<(), String> {
    platform::permission()
}

pub fn preview(app: &AppHandle, binary: &Path, id: String) -> Result<String, String> {
    let current = sources(app, false)?;
    let mut command = render::command(binary);
    command.args(["-hide_banner", "-loglevel", "error", "-nostdin"]);
    platform::monitor_input(&mut command, binary, &current, &id, None)?;
    let output = render::checked(
        command
            .args([
                "-an",
                "-frames:v",
                "1",
                "-vf",
                "scale=960:960:force_original_aspect_ratio=decrease",
                "-f",
                "image2pipe",
                "-c:v",
                "mjpeg",
                "pipe:1",
            ])
            .output(),
    )?;
    if output.stdout.is_empty() {
        return Err("Could not preview the monitor.".into());
    }
    Ok(format!(
        "data:image/jpeg;base64,{}",
        STANDARD.encode(output.stdout)
    ))
}

pub fn hide_identifiers(app: &AppHandle) {
    for (label, window) in app.webview_windows() {
        if label.starts_with("monitor-id-") {
            let _ = window.hide();
        }
    }
}

pub fn identify(app: &AppHandle, korean: bool) -> Result<(), String> {
    static ID: AtomicU32 = AtomicU32::new(0);
    hide_identifiers(app);
    let displays = sources(app, false)?.displays;
    let name = if korean { "모니터" } else { "Monitor" };
    for (index, display) in displays.iter().enumerate() {
        let title = format!("{name} {}", index + 1);
        let script = format!(
            "document.addEventListener('DOMContentLoaded', () => {{ document.body.textContent = {title:?}; }});"
        );
        let mut builder = WebviewWindowBuilder::new(
            app,
            format!("monitor-id-{}", ID.fetch_add(1, Ordering::Relaxed)),
            WebviewUrl::App("monitor.html".into()),
        )
        .title(&title)
        .inner_size(180.0, 72.0)
        .decorations(false)
        .resizable(false)
        .always_on_top(true)
        .focusable(false)
        .skip_taskbar(true)
        .visible(false)
        .initialization_script(script);
        if cfg!(target_os = "macos") {
            builder = builder.position(
                f64::from(display.x) + f64::from(display.width) / 2.0 - 90.0,
                f64::from(display.y) + f64::from(display.height) / 2.0 - 36.0,
            );
        }
        let window = builder.build().map_err(error)?;
        if cfg!(windows) {
            window
                .set_position(tauri::PhysicalPosition::new(
                    display.x + display.width as i32 / 2 - 90,
                    display.y + display.height as i32 / 2 - 36,
                ))
                .map_err(error)?;
        }
        let handle = window.clone();
        tauri::async_runtime::spawn_blocking(move || {
            std::thread::sleep(Duration::from_millis(1800));
            let _ = handle.destroy();
        });
        window.show().map_err(error)?;
    }
    Ok(())
}

enum Encoder {
    Ffmpeg {
        child: Child,
        log: std::fs::File,
    },
    #[cfg(target_os = "macos")]
    Window(platform::WindowRecording),
}

impl Encoder {
    fn stop(&mut self) -> Result<(), String> {
        match self {
            Self::Ffmpeg { child, log } => {
                if let Some(mut input) = child.stdin.take() {
                    let _ = input.write_all(b"q\n");
                }
                if child.wait().map_err(error)?.success() {
                    Ok(())
                } else {
                    Err(read_error(log))
                }
            }
            #[cfg(target_os = "macos")]
            Self::Window(window) => window.stop(),
        }
    }
}

pub struct Recording {
    encoder: Option<Encoder>,
    path: PathBuf,
    started_ns: u64,
}

impl Recording {
    pub fn start(
        app: &AppHandle,
        binary: &Path,
        folder: &Path,
        target: Target,
    ) -> Result<Self, String> {
        check_permission()?;
        let window = matches!(target, Target::Window { .. });
        let current = sources(app, window)?;
        let path = Builder::new()
            .prefix("Screen-")
            .suffix(".mp4")
            .tempfile_in(folder)
            .map_err(error)?
            .into_temp_path();
        let mut command = render::command(binary);
        command.args(["-hide_banner", "-loglevel", "error", "-y"]);
        match target {
            Target::Monitor { display } => {
                platform::monitor_input(&mut command, binary, &current, &display, None)?
            }
            Target::Region { display, region } => {
                if !region.fits(current.display(&display)?) {
                    return Err("Select a region within the monitor, at least 16 × 16.".into());
                }
                platform::monitor_input(&mut command, binary, &current, &display, Some(&region))?;
            }
            Target::All => platform::all_inputs(&mut command, binary, &current)?,
            Target::Window { window } => {
                let window = current.window(window)?;
                #[cfg(target_os = "macos")]
                {
                    std::fs::remove_file(&path).map_err(error)?;
                    let encoder = Encoder::Window(platform::WindowRecording::start(window, &path)?);
                    return Self::keep(encoder, path, crate::capture_bundle::clock_ns());
                }
                #[cfg(not(target_os = "macos"))]
                platform::window_input(&mut command, window)?;
            }
        }
        let mut log = tempfile::tempfile().map_err(error)?;
        // shortcut: uses the encoder launch clock. Calibrate first-frame timing on hardware before sample-accurate sync.
        let started_ns = crate::capture_bundle::clock_ns();
        let mut child = command
            .args([
                "-an",
                "-c:v",
                "libx264",
                "-preset",
                "ultrafast",
                "-crf",
                "20",
                "-pix_fmt",
                "yuv420p",
                "-movflags",
                "+faststart",
            ])
            .arg(&path)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(log.try_clone().map_err(error)?)
            .spawn()
            .map_err(error)?;
        std::thread::sleep(Duration::from_millis(350));
        match child.try_wait() {
            Ok(None) => Self::keep(Encoder::Ffmpeg { child, log }, path, started_ns),
            Ok(Some(_)) => Err(read_error(&mut log)),
            Err(err) => {
                let _ = child.kill();
                let _ = child.wait();
                Err(error(err))
            }
        }
    }

    fn keep(encoder: Encoder, temporary: TempPath, started_ns: u64) -> Result<Self, String> {
        let recording = Self {
            encoder: Some(encoder),
            path: temporary.to_path_buf(),
            started_ns,
        };
        temporary.keep().map_err(error)?;
        Ok(recording)
    }

    pub fn started_ns(&self) -> u64 {
        self.started_ns
    }

    pub fn finish(mut self) -> Result<PathBuf, String> {
        if let Some(mut encoder) = self.encoder.take() {
            encoder.stop()?;
        }
        Ok(std::mem::take(&mut self.path))
    }
}

impl Drop for Recording {
    fn drop(&mut self) {
        if let Some(mut encoder) = self.encoder.take() {
            let _ = encoder.stop();
        }
    }
}

fn read_error(log: &mut std::fs::File) -> String {
    let mut output = Vec::new();
    if log.rewind().is_ok() {
        let _ = log.take(32_000).read_to_end(&mut output);
    }
    let output = String::from_utf8_lossy(&output).trim().to_owned();
    if output.is_empty() {
        "Screen recording failed.".into()
    } else {
        output
    }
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
        fn capstudio_capture_sources(include_windows: bool) -> *mut c_char;
        fn capstudio_screen_permission() -> bool;
        fn capstudio_start_window(
            id: u32,
            path: *const c_char,
            message: *mut *mut c_char,
        ) -> *mut c_void;
        fn capstudio_stop_window(handle: *mut c_void) -> *mut c_char;
        fn free(ptr: *mut c_void);
    }

    fn owned_string(ptr: *mut c_char) -> Option<String> {
        let ptr = NonNull::new(ptr)?;
        // The bridge transfers a NUL-terminated string allocated with strdup.
        unsafe {
            let text = CStr::from_ptr(ptr.as_ptr()).to_string_lossy().into_owned();
            free(ptr.as_ptr().cast());
            Some(text)
        }
    }

    pub fn sources(_: &AppHandle, include_windows: bool) -> Result<Sources, String> {
        let json = owned_string(unsafe { capstudio_capture_sources(include_windows) })
            .ok_or("Could not list the available monitors.")?;
        serde_json::from_str(&json).map_err(error)
    }

    pub fn permission() -> Result<(), String> {
        if unsafe { capstudio_screen_permission() } {
            Ok(())
        } else {
            Err(
                "Allow CapStudio to record the screen in System Settings, then reopen CapStudio."
                    .into(),
            )
        }
    }

    pub struct WindowRecording(Option<NonNull<c_void>>);

    // The retained bridge session is used one command at a time under the recorder mutex.
    unsafe impl Send for WindowRecording {}

    impl WindowRecording {
        pub fn start(window: Window, path: &Path) -> Result<Self, String> {
            let id = window.id.parse().map_err(error)?;
            let path = CString::new(path.as_os_str().as_bytes()).map_err(error)?;
            let mut message = ptr::null_mut();
            let session = unsafe { capstudio_start_window(id, path.as_ptr(), &mut message) };
            NonNull::new(session)
                .map(|session| Self(Some(session)))
                .ok_or_else(|| {
                    owned_string(message).unwrap_or_else(|| "Window recording failed.".into())
                })
        }

        pub fn stop(&mut self) -> Result<(), String> {
            let Some(session) = self.0.take() else {
                return Ok(());
            };
            match owned_string(unsafe { capstudio_stop_window(session.as_ptr()) }) {
                Some(message) => Err(message),
                None => Ok(()),
            }
        }
    }

    impl Drop for WindowRecording {
        fn drop(&mut self) {
            let _ = self.stop();
        }
    }

    fn device_ids(binary: &Path) -> Result<Vec<(usize, u32)>, String> {
        let output = render::command(binary)
            .args([
                "-hide_banner",
                "-f",
                "avfoundation",
                "-list_devices",
                "true",
                "-i",
                "",
            ])
            .output()
            .map_err(error)?;
        let stderr = String::from_utf8_lossy(&output.stderr);
        let ids: Vec<_> = stderr
            .lines()
            .filter_map(|row| {
                let (prefix, suffix) = row.split_once("Capture screen ")?;
                let index = prefix
                    .trim_end()
                    .strip_suffix(']')?
                    .rsplit_once('[')?
                    .1
                    .parse()
                    .ok()?;
                Some((suffix.trim().parse().ok()?, index))
            })
            .collect();
        if ids.is_empty() {
            Err("FFmpeg could not find an AVFoundation screen input.".into())
        } else {
            Ok(ids)
        }
    }

    fn input(command: &mut Command, id: u32) {
        command.args([
            "-thread_queue_size",
            "32",
            "-f",
            "avfoundation",
            "-framerate",
            "30",
            "-capture_cursor",
            "0",
            "-i",
            &format!("{id}:none"),
        ]);
    }

    pub fn monitor_input(
        command: &mut Command,
        binary: &Path,
        current: &Sources,
        id: &str,
        region: Option<&Region>,
    ) -> Result<(), String> {
        let display = current.display(id)?;
        let index = current
            .displays
            .iter()
            .position(|item| item.id == id)
            .unwrap();
        let id = device_ids(binary)?
            .into_iter()
            .find(|(i, _)| *i == index)
            .ok_or("FFmpeg could not find the selected monitor.")?
            .1;
        input(command, id);
        if let Some(region) = region {
            command.args(["-vf", &format!(
                "crop=w=floor(iw*{}/{}):h=floor(ih*{}/{}):x=floor(iw*{}/{}):y=floor(ih*{}/{}):exact=1,{PAD}",
                region.width, display.width, region.height, display.height, region.x, display.width,
                region.y, display.height)]);
        } else {
            command.args(["-vf", PAD]);
        }
        Ok(())
    }

    fn composite(displays: &[Display]) -> String {
        let left = displays.iter().map(|d| d.x).min().unwrap_or(0);
        let top = displays.iter().map(|d| d.y).min().unwrap_or(0);
        let mut inputs = String::new();
        let mut layout = Vec::new();
        let mut labels = String::new();
        for (i, d) in displays.iter().enumerate() {
            use std::fmt::Write as _;
            let _ = write!(
                inputs,
                "[{i}:v]setpts=PTS-STARTPTS,scale={}:{},setsar=1,format=yuv444p[s{i}];",
                d.width, d.height
            );
            let _ = write!(labels, "[s{i}]");
            layout.push(format!("{}_{}", d.x - left, d.y - top));
        }
        format!(
            "{inputs}{labels}xstack=inputs={}:layout={}:fill=black,{PAD}[screen]",
            displays.len(),
            layout.join("|")
        )
    }

    pub fn all_inputs(
        command: &mut Command,
        binary: &Path,
        current: &Sources,
    ) -> Result<(), String> {
        let first = current.displays.first().ok_or("No monitors available.")?;
        if current.displays.len() == 1 {
            return monitor_input(command, binary, current, &first.id, None);
        }
        let ids = device_ids(binary)?;
        for index in 0..current.displays.len() {
            let id = ids
                .iter()
                .find(|(i, _)| *i == index)
                .ok_or("FFmpeg could not find every monitor.")?
                .1;
            input(command, id);
        }
        command.args([
            "-filter_complex_threads",
            "2",
            "-filter_complex",
            &composite(&current.displays),
            "-map",
            "[screen]",
        ]);
        Ok(())
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        #[test]
        fn composite_preserves_negative_and_offset_monitor_origins() {
            let first = Display {
                id: "1".into(),
                x: 0,
                y: 0,
                width: 1920,
                height: 1080,
            };
            let second = Display {
                id: "2".into(),
                x: -1280,
                y: 240,
                width: 1280,
                height: 720,
            };
            let filter = composite(&[first, second]);
            assert!(filter.contains("layout=1280_0|0_240:fill=black"));
            assert!(filter.ends_with("[screen]"));
        }
    }
}

#[cfg(windows)]
mod platform {
    use super::*;
    use windows_sys::Win32::{
        Foundation::{HWND, LPARAM},
        UI::WindowsAndMessaging::{
            EnumWindows, GetShellWindow, GetWindowTextW, GetWindowThreadProcessId, IsIconic,
            IsWindowVisible,
        },
    };

    unsafe extern "system" fn collect_window(hwnd: HWND, context: LPARAM) -> i32 {
        let mut pid = 0;
        let mut text = [0; 512];
        // EnumWindows calls synchronously with the Vec pointer provided below.
        unsafe {
            GetWindowThreadProcessId(hwnd, &mut pid);
            if pid == std::process::id()
                || hwnd == GetShellWindow()
                || IsWindowVisible(hwnd) == 0
                || IsIconic(hwnd) != 0
            {
                return 1;
            }
            let length = GetWindowTextW(hwnd, text.as_mut_ptr(), text.len() as i32);
            if length > 0 {
                let windows = &mut *(context as *mut Vec<Window>);
                windows.push(Window {
                    id: (hwnd as usize).to_string(),
                    title: String::from_utf16_lossy(&text[..length as usize]),
                });
            }
        }
        1
    }

    pub fn sources(app: &AppHandle, include_windows: bool) -> Result<Sources, String> {
        let mut displays: Vec<Display> = app
            .available_monitors()
            .map_err(error)?
            .into_iter()
            .map(|monitor| {
                let (x, y) = (monitor.position().x, monitor.position().y);
                let (width, height) = (monitor.size().width, monitor.size().height);
                Display {
                    id: format!("{x}:{y}:{width}:{height}"),
                    x,
                    y,
                    width,
                    height,
                }
            })
            .collect();
        displays.sort_by_key(|d| ((d.x, d.y) != (0, 0), d.x, d.y));
        let mut windows = Vec::new();
        if include_windows {
            unsafe {
                EnumWindows(
                    Some(collect_window),
                    &mut windows as *mut Vec<Window> as LPARAM,
                );
            }
        }
        Ok(Sources {
            displays,
            windows,
            window_supported: true,
        })
    }

    pub fn permission() -> Result<(), String> {
        Ok(())
    }

    fn input(command: &mut Command) {
        command.args(["-f", "gdigrab", "-framerate", "30", "-draw_mouse", "0"]);
    }

    pub fn monitor_input(
        command: &mut Command,
        _: &Path,
        current: &Sources,
        id: &str,
        region: Option<&Region>,
    ) -> Result<(), String> {
        let display = current.display(id)?;
        let (x, y, width, height) = region.map_or((0, 0, display.width, display.height), |r| {
            (r.x, r.y, r.width, r.height)
        });
        input(command);
        command.args([
            "-video_size",
            &format!("{width}x{height}"),
            "-offset_x",
            &(i64::from(display.x) + i64::from(x)).to_string(),
            "-offset_y",
            &(i64::from(display.y) + i64::from(y)).to_string(),
            "-i",
            "desktop",
            "-vf",
            PAD,
        ]);
        Ok(())
    }

    pub fn all_inputs(command: &mut Command, _: &Path, _: &Sources) -> Result<(), String> {
        input(command);
        command.args(["-i", "desktop", "-vf", PAD]);
        Ok(())
    }

    pub fn window_input(command: &mut Command, window: Window) -> Result<(), String> {
        input(command);
        command.args(["-i", &format!("hwnd={}", window.id), "-vf", PAD]);
        Ok(())
    }
}

#[cfg(not(any(target_os = "macos", windows)))]
mod platform {
    use super::*;
    pub fn sources(_: &AppHandle, _: bool) -> Result<Sources, String> {
        Err(unsupported())
    }
    pub fn permission() -> Result<(), String> {
        Err(unsupported())
    }
    pub fn monitor_input(
        _: &mut Command,
        _: &Path,
        _: &Sources,
        _: &str,
        _: Option<&Region>,
    ) -> Result<(), String> {
        Err(unsupported())
    }
    pub fn all_inputs(_: &mut Command, _: &Path, _: &Sources) -> Result<(), String> {
        Err(unsupported())
    }
    pub fn window_input(_: &mut Command, _: Window) -> Result<(), String> {
        Err(unsupported())
    }
    fn unsupported() -> String {
        "Screen recording requires macOS or Windows.".into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn region_rejects_tiny_overflowing_and_outside_rectangles() {
        let display = Display {
            id: "1".into(),
            x: -1280,
            y: 0,
            width: 1280,
            height: 720,
        };
        assert!(
            Region {
                x: 10,
                y: 10,
                width: 1270,
                height: 710
            }
            .fits(&display)
        );
        assert!(
            !Region {
                x: 10,
                y: 10,
                width: 1271,
                height: 710
            }
            .fits(&display)
        );
        assert!(
            !Region {
                x: 10,
                y: 10,
                width: 15,
                height: 710
            }
            .fits(&display)
        );
        assert!(
            !Region {
                x: u32::MAX,
                y: 0,
                width: 32,
                height: 32
            }
            .fits(&display)
        );
    }
}
