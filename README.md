# Chojema CapStudio

Screen recording and editing for Windows and macOS.

- **CapStudioRecorder**: records the screen
- **CapStudioEditor**: edits recordings

## Download

Get the installer for your system from the [Releases](../../releases) page.

## Build from source

Requires [Rust](https://www.rust-lang.org/tools/install), [Node.js](https://nodejs.org/) and the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/).

```sh
npm install
npm run tauri --workspace apps/CapStudioRecorder -- build
npm run tauri --workspace apps/CapStudioEditor -- build
```

## License

[MIT](LICENSE)
