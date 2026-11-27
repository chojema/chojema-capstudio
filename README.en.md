# Chojema CapStudio

[한국어](README.md) | **English**

Screen recording and editing for Windows and macOS.

- **CapStudio**: the main app for editing recordings
- **CapStudioRecorder**: the screen recorder, launched from CapStudio or used on its own

## Download

Get the installer for your system from the [Releases](../../releases) page. See the [changelog](CHANGELOG.en.md) for changes in each version.

## Build from source

Requires [Rust](https://www.rust-lang.org/tools/install), [Node.js](https://nodejs.org/) and the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/).

```sh
npm install
npm run tauri --workspace apps/CapStudioRecorder -- build
npm run tauri --workspace apps/CapStudio -- build
```

## License

[MIT](LICENSE)
