<p align="center"><img src="apps/CapStudio/src-tauri/icons/128x128@2x.png" width="112" height="112" alt="CapStudio app icon"></p>

<h1 align="center">Chojema CapStudio</h1>

[한국어](README.md) | **English**

CapStudio is a screen recorder and video editor for Windows and macOS. Record your screen or import video, photos, and audio, edit them on the timeline, and export an MP4.

![The CapStudio editor with source media on the left, the program monitor in the center, clip properties on the right, and a timeline with title, screen, and narration tracks below.](docs/images/editor-en.png)

## Editing

- Use the tabs on the left for Source media, Personal Library, Shapes, Transitions, Animation, and Effects. You can also drop files from File Explorer or Finder straight onto Source media or the timeline. **Remove unused** in Source media (also in its context menu) removes media not used on the timeline from the list.
- Tracks are unlimited. Rename each track, set it to active, audio off, audio only, or off, and move, duplicate, or delete it from the track header menu.
- Drag clips to move them, drag a clip's left or right edge to change its length, and split at the playhead (`S`). Select several clips with `Ctrl/Cmd`+click, `Shift`+click, dragging across empty space, or `Ctrl/Cmd+A` to move or delete them together. Drop media from the library or another timeline clip onto an existing clip to replace it from the start, from the end, or with ripple replace at full length, with an option to keep existing transforms, transitions, and effects. Copy, cut, and paste (`Ctrl/Cmd+C·X·V`) and undo (`Ctrl/Cmd+Z`, add `Shift` to redo) are supported. Set a range with the `[ ]` handles beside the playhead, then press `Del` to delete it and leave a gap or `Alt+X` to delete it and close the gap. Clips and the playhead snap to clip edges; hold `Alt` to turn snapping off.
- Select video, images, and shapes directly in the program monitor to move, resize, crop, and rotate them. Multi-select canvas objects with `Shift`+click or `Ctrl/Cmd`+click to align them (left, horizontal center, right, top, vertical middle, bottom) or distribute horizontal and vertical spacing evenly (3+ objects). Choose a `2×2`, `3×3`, `4×4`, or `5×5` canvas snap grid (always keeping the center line) with a toggleable dashed overlay; moving, resizing, and cropping all snap to the grid (hold `Alt` to disable temporarily). Position and scale keyframes, Morph (smooth interpolation between start and end states), fade in and out, and Reset Transform are available.
- Insert rectangles, ellipses, triangles, arrows, multi-line text boxes, and callouts with a click or drag and adjust them in the right panel.
- Zoom and pan and Blur in the Shapes tab are areas you place and size in the program monitor. Zoom and pan smoothly zooms so the area fills the screen for that stretch, and back-to-back areas pan between them. Blur hides the picture on the tracks below.
- Apply **Layer Mask** from the Effects tab or Clip Properties to use an upper-track video, image, or shape clip as an Alpha, Alpha invert, Luminosity, or Luminosity invert mask over lower tracks. Works with position, scale, rotation, and morph animations in both preview and MP4 exports.
- Drop one of seven transitions (fade, fade through black, wipe, push, circle, dissolve, zoom) across two touching clips or on the front or back of a single clip.
- Change the speed of video and audio clips from 0.25× to 4×. Audio keeps its pitch.
- Audio clips and video with sound show waveforms. Apply volume, audio fade in and out, and noise reduction, and separate a video's audio onto its own track.
- The program monitor can be landscape 720p, 1080p, or 4K, vertical 1080p, square 1080p, or a custom size. The camera button saves the current frame as a PNG. Zoom the monitor view from 10% to 1600% with its `−` and `+` buttons, `Ctrl/Cmd`+wheel, or a pinch, and move the view by turning on **Pan** or dragging with the middle button. With Pan off, dragging only moves objects.

## Export

Exports H.264/AAC MP4. Pick a built-in preset (Original high quality, 1080p standard, 720p light, Up to 100 MB, 480p smallest) or one you saved to fill in the settings at once; the last preset used is selected next time. Choose the resolution, frame rate (30, 25, 24, or 15 fps), video quality, audio quality (or no audio), a maximum file size, and GPU encoding. Press **Stop** during an export to cancel it; no partial file is left behind.

## Screen recording

Choose an app window, a single monitor, all monitors, or a custom region under **Record screen**. CapStudio records the screen (without the cursor), system audio, microphone, and cursor position and clicks separately, keeps them together in one `.caprec` file in the recording folder, and adds the recording to Source media as a group when it ends. Change the recording folder in the recording settings.

- When another app has focus, press `F9` to pause or resume and `F10` to stop recording on Windows. On macOS, use `Cmd+Shift+2` and `Cmd+Option+2`. Paused time is excluded from the recording bundle.
- Recording runs at 30 fps. The cursor is redrawn as a standard arrow. Split the cursor track and set size, visibility, smoothing, highlight, and click effects for each clip.
- On macOS, screen recording requires Screen Recording permission, system audio requires macOS 13 or later, and microphone and app-window recording require macOS 15 or later.
- App-window recording on Windows requires an FFmpeg build with HWND capture.

## Projects and recovery

Projects are saved in a `.capstudio` folder. Saving copies the video, images, and audio the project uses into the folder's `media` subfolder and records them with relative paths, so you can move the folder or copy it to another computer and it still opens.

Unsaved changes are written to a recovery copy in the app data folder every minute. If CapStudio closes unexpectedly, it offers to recover them on the next launch. The recovery copy is removed when you save, start a new project, open a project, or quit normally.

## Camtasia project interchange

Use **Interchange** to import Camtasia projects (`.tscproj` or macOS `.cmproj`) and export them as `.tscproj`. Media, tracks, cuts, volume, position, scale, linear keyframes, clip speed, crop, and rotation are exchanged. Missing clips keep their positions on the timeline. Choose **Relink Camtasia media** and select a folder to reconnect sources by filename. If a name matches more than one file, select the subfolder containing the correct one.

Imported text and callouts are editable and use CapStudio styling. Supported Windows `.trec` screen clips can restore pointer positions using the standard arrow. Original cursor shapes and clicks are omitted. Groups expand into tracks and nonlinear keyframes become linear. Import warns about unsupported items. Fades, transitions, and zoom and blur regions are omitted on export. Keep the exported media folder next to the project when moving it.

## Subtitles

Importing an SRT file from **Interchange** adds a text clip for each subtitle on a new top Subtitles track. UTF-8 and CP949 (EUC-KR) files are read. Exporting subtitles saves the track of the selected text clip (or the top track with text clips) as SRT. Very long files are imported up to the project's image budget.

## Installation

Get the installer for your operating system from [Releases](../../releases).

The installers are not code-signed yet. Allow CapStudio on first launch as follows.

- Windows: in the "Windows protected your PC" window, select **More info**, then **Run anyway**.
- macOS: if macOS says the app cannot be opened, go to **System Settings > Privacy & Security** and select **Open Anyway** for CapStudio.

## Media engine (FFmpeg)

Importing, recording, and exporting need `ffmpeg` and `ffprobe` from an [FFmpeg](https://ffmpeg.org/) build with `libx264`. FFmpeg is distributed separately from CapStudio under the GPL and is not included in the installers.

If FFmpeg is not found, a setup window opens at launch. **Media engine** in the status bar opens the same window.

- **Download** fetches a public build from [gyan.dev](https://www.gyan.dev/ffmpeg/builds/) on Windows x64 or [martin-riedl.de](https://ffmpeg.martin-riedl.de/) on macOS, checks its published SHA-256 checksum, and installs it in the app data folder.
- **Choose folder** selects an FFmpeg you already installed, for example with `brew install ffmpeg` on macOS or `winget install Gyan.FFmpeg` on Windows.
- FFmpeg on `PATH` or in the folder named by the `CAPSTUDIO_FFMPEG_DIR` environment variable is also used.

Preview uses codecs provided by the operating system's webview. Convert unsupported preview files to H.264/AAC MP4.

## Build from source

Requires [Rust](https://www.rust-lang.org/tools/install), [Node.js](https://nodejs.org/), and the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/).

```sh
npm ci
npm run tauri --workspace apps/CapStudio -- build
```

## License

[MIT](LICENSE)
