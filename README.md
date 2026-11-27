# Chojema CapStudio

**한국어** | [English](README.en.md)

Windows와 macOS용 화면 녹화, 편집 프로그램입니다.

- **CapStudio**: 녹화한 영상을 편집하는 주 프로그램
- **CapStudioRecorder**: 화면 녹화기. CapStudio에서 실행하거나 단독으로 사용

## 내려받기

[릴리스](../../releases) 페이지에서 사용하는 운영체제에 맞는 설치 파일을 받으세요. 버전별 변경 사항은 [변경 기록](CHANGELOG.md)에 있습니다.

## 소스에서 빌드

[Rust](https://www.rust-lang.org/tools/install), [Node.js](https://nodejs.org/), [Tauri 필수 구성 요소](https://v2.tauri.app/start/prerequisites/)가 필요합니다.

```sh
npm install
npm run tauri --workspace apps/CapStudioRecorder -- build
npm run tauri --workspace apps/CapStudio -- build
```

## 라이선스

[MIT](LICENSE)
