import { getVersion } from "@tauri-apps/api/app";
import { Channel, convertFileSrc, invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { currentLang, defineMessages, setupLanguage } from "../../../shared/i18n/i18n";
import { FPS, LIMIT, MAX_KEYFRAMES, MAX_SCALE, MAX_TRANSITION, DEFAULT_MORPH, audioFade, cleanAudioEffects, clipAudio, clipKind, clipOpacity, curveValue, cropSides, cutTransitionSplit, defaultClipVolume, duration, emptyCrop, getTrackMode, maskModes, morphOffset, morphPose, morphSpan, motionAxes, motionTime, fadeFrames, fadeKeys, isStill, newProject, outputSizes, placement, replaceClipInTimeline, splitClip, timecode, trackModes, validClip, withKeyframe, withMorphKey, transitionKinds } from "./project";
import type { AudioEffectKind, MaskMode, ReplaceMode, Transition, TransitionKind, Clip, CropSide, CursorFx, Kind, Media, MorphPose, Project, TrackMode, Transform } from "./project";
import { MAX_SPEED, MIN_SPEED, clipSpeed, cursorSample, regionRect, sourceSpan, speedable, trimClip, zoomKeys, zoomView } from "./project";
import { calloutTail, drawGraphic, graphicWidth, graphicHeight } from "./graphics";
import type { Graphic, GraphicKind, TextAlignment } from "./graphics";
import { isRegionKind, isTextKind } from "./graphics";
import { SNAP_GRID_OPTIONS, angleAt, canvasPoint, computeAlignDeltas, contains, cropBounds, cssTransform, fullBounds, intersect, limitedPose, normalizeRotation, objectAlpha, poseBox, resizeFactor, scalePose, setCrop, snapLines, snapOffset, sourcePoint } from "./canvas-geometry";
import type { AlignAction, Bounds, Point, Pose, SnapGrid } from "./canvas-geometry";
import { previewTransition, randomTransition, resetTransitionStyle, transitionCatalog, transitionInfo, transitionOption } from "./transitions";
import { clearWaveformCache, drawTimelineWaveforms, setWaveformVolume, sourceOverview, timelineWaveform } from "./waveform";

const messages = defineMessages({
  ko: {
    record: "화면 녹화", newProject: "새 프로젝트", openProject: "열기", saveProject: "저장", export: "내보내기",
    projectOptions: "호환", importCamtasia: "Camtasia 프로젝트 가져오기", exportCamtasia: "Camtasia 프로젝트 내보내기",
    relinkCamtasia: "Camtasia 원본 다시 연결", relinkPrompt: "찾지 못한 원본 클립은 타임라인에 남겨 두었습니다. 원본이 있는 폴더를 지정하시겠습니까?", relinkDone: "원본 {count}개를 다시 연결했습니다.",
    untitled: "제목 없는 프로젝트", media: "미디어", import: "가져오기", all: "전체", video: "영상", image: "이미지",
    audio: "오디오", object: "도형", cursor: "커서", addObject: "도형 추가", objectType: "도형 유형",
    textObject: "텍스트 상자", rectangleObject: "사각형", ellipseObject: "타원", triangleObject: "삼각형", arrowObject: "화살표",
    calloutObject: "말풍선", zoomObject: "확대·패닝", blurObject: "흐림",
    regionHelp: "확대·패닝과 흐림은 프로그램 모니터에서 영역을 옮기고 크기를 바꿔 정합니다. 확대·패닝은 영역이 화면을 채우도록 확대하고, 이어 붙인 확대는 화면을 옮겨 갑니다.",
    cursorHighlight: "커서 강조", cursorClick: "클릭 효과", cursorEffects: "커서 효과", effectNeedsCursor: "커서 클립에 적용하세요.",
    cursorSize: "크기(배율)", cursorHide: "이 구간에서 숨기기", cursorSmooth: "이동 부드럽게",
    speed: "속도(배)",
    importSubtitles: "자막 가져오기(SRT)", exportSubtitles: "자막 내보내기(SRT)", subtitleTrack: "자막",
    subtitlesImported: "자막 {count}개를 가져왔습니다.", subtitlesLimited: "자막이 많아 처음 {count}개만 가져왔습니다.",
    subtitleNone: "파일에서 자막을 찾지 못했습니다.", subtitlesExported: "자막을 내보냈습니다.", noSubtitles: "내보낼 텍스트 클립이 없습니다.",
    objectText: "내용", color: "색상", fontSize: "글자 크기", alignment: "정렬", alignLeft: "왼쪽", alignCenter: "가운데", alignRight: "오른쪽",
    editObject: "도형 편집", apply: "적용", graphicTooLarge: "도형 이미지의 저장 크기 한도를 초과했습니다.", mediaEmpty: "미디어를 가져오세요", mediaHelp: "영상, 이미지, 오디오 파일을 이곳이나 타임라인에 끌어 놓으세요.",
    noMatches: "이 유형의 파일이 없습니다.", program: "프로그램 모니터", sourceMonitor: "소스 모니터",
    backTimeline: "타임라인 보기", viewerEmpty: "타임라인에 클립을 추가하세요", format: "출력 크기", volume: "볼륨",
    inspector: "클립 속성", noSelection: "선택된 클립이 없습니다", selectionHelp: "타임라인에서 클립을 선택하세요.",
    source: "원본 미디어", trim: "위치와 트림", track: "트랙", start: "타임라인 위치(초)", sourceIn: "원본 시작(초)",
    length: "길이(초)", timeline: "타임라인", addTrack: "트랙 추가", split: "분할", delete: "삭제", undo: "실행 취소", redo: "다시 실행",
    playhead: "재생 헤드", rangeStart: "시작", rangeEnd: "종료",
    cropMode: "자르기", framing: "자르기와 회전", rotation: "회전(°)",
    cropLeft: "왼쪽(%)", cropTop: "위쪽(%)", cropRight: "오른쪽(%)", cropBottom: "아래쪽(%)",
    camtasiaFraming: "자르기·회전은 MP4 내보내기에 적용됩니다.", cutRange: "범위 삭제(공간 남김)", rippleRange: "범위 삭제 후 당기기", noRange: "재생 헤드 좌우 핸들로 범위를 먼저 지정하세요.", rangeCut: "범위를 삭제했습니다.",
    motion: "위치와 애니메이션", motionX: "가로 위치(px)", motionY: "세로 위치(px)", motionWidth: "가로 배율(%)", motionHeight: "세로 배율(%)",
    jumpKeyframe: "키프레임으로 이동", setKeyframe: "키프레임 저장", resetMotion: "초기화", moveHeadIntoClip: "재생 헤드를 클립 안으로 옮기세요.",
    keyframeLimit: "이 클립에 키프레임을 더 추가할 수 없습니다.", keyframeSaved: "키프레임을 저장했습니다.",
    transitions: "화면 전환", shapeSettings: "도형 설정", defaultText: "텍스트", transitionSettings: "전환 설정", transitionOutSettings: "종료 전환 설정", removeTransition: "전환 제거", secondsShort: "초", resizeTimeline: "작업 영역과 타임라인 높이 조절", shapesHelp: "도형을 타임라인이나 화면으로 끌어 놓거나 눌러서 재생 헤드 위치에 넣으세요. 설정은 오른쪽 패널에서 바꿉니다.", transitionsHelp: "전환을 맞닿은 두 클립 사이로 끌거나, 단일 클립의 앞부분 또는 뒷부분에 놓으세요. 클립을 선택한 뒤 눌러도 적용됩니다.", transitionKind: "전환 효과", transitionNone: "없음", transitionLength: "전환 길이(초)", transitionHint: "전환은 맞닿은 두 클립 사이나 단일 클립의 앞·뒤쪽에 놓으세요.", transitionApplied: "{name} 전환을 적용했습니다({length}). 길이는 전환 표시를 눌러 오른쪽 패널에서 바꿀 수 있습니다.", transition_fade: "페이드", transition_fadeblack: "검은 화면 페이드", transition_wipeleft: "닦아내기", transition_slideleft: "밀어내기", transition_circleopen: "모양", transition_dissolve: "디졸브", transition_zoomin: "확대",
    transition_split: "나누기", transition_reveal: "드러내기", transition_cut: "잘라내기", transition_randomBar: "임의 막대", transition_uncover: "걷어내기", transition_cover: "덮기", transition_flash: "섬광", transition_fallOver: "넘어지기", transition_drape: "휘장", transition_curtains: "커튼", transition_wind: "바람", transition_prestige: "프레스티지", transition_fracture: "깨뜨리기", transition_crush: "구기기", transition_peelOff: "벗겨내기", transition_pageCurlDouble: "페이지 넘기기", transition_airplane: "종이비행기", transition_origami: "종이접기", transition_checker: "바둑판", transition_blinds: "블라인드", transition_clock: "시계", transition_ripple: "물결", transition_honeycomb: "벌집", transition_glitter: "반짝이", transition_vortex: "소용돌이", transition_shred: "조각내기", transition_switch: "바꾸기", transition_flip: "뒤집기", transition_gallery: "갤러리", transition_cube: "큐브", transition_doors: "문", transition_box: "상자", transition_comb: "빗살", transition_random: "임의", transition_pan: "이동", transition_ferris: "회전 관람차", transition_conveyor: "컨베이어", transition_rotate: "회전", transition_window: "창", transition_orbit: "궤도", transition_flythrough: "날아 지나가기", transitionOption_l: "왼쪽으로", transitionOption_r: "오른쪽으로", transitionOption_u: "위로", transitionOption_d: "아래로", transitionOption_lu: "왼쪽 위로", transitionOption_ru: "오른쪽 위로", transitionOption_ld: "왼쪽 아래로", transitionOption_rd: "오른쪽 아래로", transitionOption_vertOut: "세로 바깥쪽", transitionOption_vertIn: "세로 안쪽", transitionOption_horzOut: "가로 바깥쪽", transitionOption_horzIn: "가로 안쪽", transitionOption_smoothlyLeft: "부드럽게 왼쪽으로", transitionOption_smoothlyRight: "부드럽게 오른쪽으로", transitionOption_blackLeft: "검은 화면 거쳐 왼쪽으로", transitionOption_blackRight: "검은 화면 거쳐 오른쪽으로", transitionOption_plain: "바로", transitionOption_throughBlack: "검은 화면 거쳐", transitionOption_vert: "세로", transitionOption_horz: "가로", transitionOption_circle: "원", transitionOption_diamond: "마름모", transitionOption_plus: "십자", transitionOption_in: "안으로", transitionOption_out: "밖으로", transitionOption_singleL: "한 장 왼쪽으로", transitionOption_singleR: "한 장 오른쪽으로", transitionOption_clockwise: "시계 방향", transitionOption_counterClockwise: "시계 반대 방향", transitionOption_wedge: "부채꼴", transitionOption_center: "가운데", transitionOption_hexL: "육각형 왼쪽으로", transitionOption_hexR: "육각형 오른쪽으로", transitionOption_hexU: "육각형 위로", transitionOption_hexD: "육각형 아래로", transitionOption_stripsIn: "띠 안으로", transitionOption_stripsOut: "띠 밖으로", transitionOption_particlesIn: "입자 안으로", transitionOption_particlesOut: "입자 밖으로", transitionOption_rotate: "회전", transitionOption_inBounce: "안으로 튕기기", transitionOption_outBounce: "밖으로 튕기기", transitionGroup_subtle: "은은한 효과", transitionGroup_exciting: "화려한 효과", transitionGroup_dynamic: "동적 효과", transitionOption: "효과 옵션",
    tabEffects: "효과", effectsHelp: "효과를 타임라인의 클립으로 끌어 놓으세요. 클립을 선택한 뒤 눌러도 적용됩니다.", audioFadeIn: "오디오 페이드 인", audioFadeOut: "오디오 페이드 아웃", denoise: "잡음 제거", audioFadeInSeconds: "오디오 페이드 인(초)", audioFadeOutSeconds: "오디오 페이드 아웃(초)", effectNeedsAudio: "오디오가 있는 클립에만 적용할 수 있습니다.", effectNeedsVisual: "영상, 이미지 또는 도형 클립에 적용하세요.", effectApplied: "효과를 적용했습니다.", effectHint: "효과를 클립으로 끌어 놓거나 클립을 먼저 선택하세요.", denoiseExport: "잡음 제거는 MP4 내보내기에 적용됩니다.", layerMask: "레이어 마스크", maskMode: "마스크 방식", maskNone: "사용 안 함", maskAlpha: "알파", maskAlphaInvert: "알파 반전", maskLuminosity: "밝기", maskLuminosityInvert: "밝기 반전", layerMaskHelp: "이 클립을 마스크로 사용해 아래 트랙을 가려 보이게 합니다. 위치·크기·회전·모핑 애니메이션과 함께 쓸 수 있습니다.", clipHead: "클립 처음으로", clipTail: "클립 끝으로",
    previousClipPoint: "이전 클립 지점으로", nextClipPoint: "다음 클립 지점으로",
    morph: "모핑", morphHint: "모핑을 영상, 이미지 또는 도형 클립 위에 놓으세요.", morphLength: "모핑 길이(초)",
    morphPoint: "변형 지점", removeMorph: "모핑 제거", removeMorphPoint: "변형 지점 제거",
    camtasiaMorph: "모핑은 CapStudio 프로젝트와 MP4에 적용됩니다.",
    tabMedia: "소스 미디어", tabShapes: "도형", tabTransitions: "전환", tabAnimation: "애니메이션",
    selectVisualClip: "타임라인에서 영상이나 이미지 클립을 선택하세요.", fadeIn: "시작 페이드(초)", fadeOut: "종료 페이드(초)", camtasiaFades: "페이드, 클립 전환과 오디오 효과는 MP4 내보내기에 적용됩니다.",
    personalLibrary: "개인 보관함", addPersonal: "파일 추가", savePersonal: "보관함에 저장", personalSaved: "개인 보관함에 저장했습니다.",
    personalHelp: "아이콘, 이미지, 영상이나 오디오를 추가하거나 여기에 끌어 놓으세요.",
    resetTransform: "변형 초기화", transformReset: "위치, 크기, 회전과 자르기를 초기화했습니다.",
    saveFrame: "현재 프레임을 PNG로 저장", frameSaved: "PNG를 저장했습니다.", frameLocation: "프로젝트를 먼저 저장하면 같은 폴더에 PNG를 저장합니다.", frameOutside: "재생 헤드를 타임라인의 편집 구간으로 옮기세요.",
    detachAudio: "영상과 오디오 분리", detachedAudio: "오디오를 아래 트랙에 분리했습니다.",
    appAbout: "앱 정보", githubRepo: "GitHub 저장소", zoomFit: "타임라인 전체 보기", canvasZoomIn: "캔버스 확대", canvasZoomOut: "캔버스 축소", canvasZoomFit: "캔버스를 화면에 맞춤(Ctrl/Cmd+휠로 확대·축소)", canvasGridToggle: "캔버스 점선 격자 표시", canvasGridSize: "캔버스 스냅 격자(정중앙 항상 유지)", alignToolbar: "선택 개체 정렬", alignObjLeft: "왼쪽 맞춤", alignObjCenter: "가운데 맞춤(가로)", alignObjRight: "오른쪽 맞춤", alignObjTop: "위쪽 맞춤", alignObjMiddle: "중간 맞춤(세로)", alignObjBottom: "아래쪽 맞춤", distributeH: "수평 간격 같게(3개 이상)", distributeV: "수직 간격 같게(3개 이상)", panMode: "화면 이동", panModeHelp: "켜면 끌어서 캔버스 화면 전체를 옮겨 봅니다. 개체는 움직이지 않습니다. 가운데 버튼으로 끌어도 옮길 수 있습니다.", zoomOut: "타임라인 축소", zoomIn: "타임라인 확대",
    zoom: "확대", first: "처음으로", back: "이전 프레임", play: "재생", pause: "일시 정지", forward: "다음 프레임", last: "끝으로",
    hideTrack: "끄기", showTrack: "켜기", addToTimeline: "타임라인에 추가",
    trackTitle: "트랙 이름", trackState: "트랙 상태", trackActive: "활성", trackMuteAudio: "오디오 끔", trackMuteVideo: "오디오만", trackOff: "비활성",
    trackActions: "트랙 메뉴", trackMoveUp: "위로 이동", trackMoveDown: "아래로 이동", trackDuplicate: "트랙 복사", trackDelete: "트랙 삭제", trackCopySuffix: "복사", removeUnused: "미사용 제거", removeUnusedMedia: "사용하지 않는 미디어 제거", unusedRemoved: "사용하지 않는 미디어 {count}개를 제거했습니다.", noUnusedMedia: "사용하지 않는 미디어가 없습니다.",
    copyClip: "클립 복사", cutClip: "클립 오려두기", pasteClip: "클립 붙여넣기", clipCopied: "클립을 복사했습니다.", clipCut: "클립을 오려두었습니다.", clipPasted: "클립을 붙여넣었습니다.", clipsSelected: "클립 {count}개를 선택했습니다.",
    replaceClipTitle: "클립 대체 방식", replaceFromStart: "처음 위치 기준 대체", replaceFromStartDesc: "기존 시작 위치와 길이에 맞춰 앞부분부터 채웁니다.", replaceFromEnd: "마지막 위치 기준 대체", replaceFromEndDesc: "기존 끝 위치에 맞춰 뒷부분부터 채웁니다.", replaceRipple: "새 클립 길이 그대로 대체", replaceRippleDesc: "새 길이를 반영하고 뒤쪽 클립을 자동으로 밀거나 당깁니다.", replaceKeepEffects: "기존 변형·전환·효과 유지", clipReplaced: "클립을 대체했습니다.",
    ready: "준비", importing: "미디어를 분석하는 중…", saved: "프로젝트 저장 완료", exporting: "MP4를 렌더링하는 중…",
    exportChoosePath: "저장 위치를 선택하세요.", exportPass: "{attempt}회차 렌더링 중", exportRecompressing: "영상 재압축 중({attempt}회차)", exportVerifying: "파일 크기를 확인하는 중…", exportWriting: "파일을 저장하는 중…",
    exported: "내보내기 완료", exportPreset: "프리셋", presetManual: "직접 설정", preset_original: "원본 고화질", preset_1080: "1080p 표준", preset_720: "720p 가볍게", preset_limit100: "100 MB 이하", preset_small: "480p 최소 용량", presetName: "새 프리셋 이름", presetSave: "현재 설정 저장", presetDelete: "삭제", presetSaved: "프리셋을 저장했습니다.", exportTitle: "MP4 내보내기", exportResolution: "해상도", exportOriginal: "원본", exportFps: "초당 프레임 수", exportQuality: "화질", qualityHigh: "높음", qualityMedium: "보통", qualityLow: "낮음", exportAudio: "음질(AAC)", exportMute: "소리 없음", exportLimit: "최대 파일 크기 지정", exportSize: "최대 크기(MB)", exportLimitHelp: "해상도를 유지하며 한도 안에 들어온 첫 결과를 저장합니다. 필요한 경우 초당 프레임 수와 음질을 조정합니다.", exportGpu: "GPU 가속 사용", exportGpuChecking: "GPU 가속 사용(확인 중)", exportGpuNone: "GPU 가속 사용(사용 가능한 GPU 인코더 없음)", exportAdjusted: "크기에 맞추려고 {fps} fps, 음질 {audio} kbps로 조정했습니다.", exportFallback: "지정 용량에 맞추기 위해 CPU로 다시 인코딩했습니다.", invalid: "다른 클립과 겹치거나 원본 범위를 벗어났습니다.", opened: "프로젝트를 열었습니다.",
    discard: "저장하지 않은 변경 사항이 있습니다. 저장하시겠습니까?", dontSave: "저장 안 함", cancel: "취소", missing: "원본 파일을 찾을 수 없습니다.",
    previewFailed: "이 파일은 시스템 미리보기에서 재생할 수 없습니다.", previewCutTimeout: "다음 클립을 불러오지 못해 재생을 멈췄습니다.", recorderTitle: "화면 녹화",
    recordHelp: "화면과 선택한 항목을 별도 트랙으로 기록해 하나의 녹화 묶음으로 저장합니다.",
    systemAudio: "시스템 오디오", microphone: "마이크", cursorEvents: "커서 움직임과 클릭",
    captureTarget: "녹화 범위", captureWindow: "앱 창", monitor: "모니터", captureAll: "모든 모니터",
    captureRegion: "사용자 지정 영역", capturePreview: "미리보기에서 영역 선택", captureWidth: "너비", captureHeight: "높이",
    identifyMonitors: "모니터 번호 표시", captureWindowUnavailable: "녹화할 수 있는 앱 창이 없습니다.",
    captureWindowRequiresOS: "앱 창 녹화는 macOS 15 이상에서 지원합니다.",
    close: "닫기", startRecord: "녹화 시작", stopRecord: "녹화 중지", recording: "화면 녹화 중", recordSaving: "녹화 저장 중…",
    recordPause: "일시정지", recordResume: "녹화 재개", recordingPaused: "녹화 일시정지 중", recordingHotkeyUnavailable: "사용할 수 없는 녹화 단축키",
    recordingFolder: "녹화 저장 폴더", recordChangeFolder: "폴더 변경", recordDefaultFolder: "기본 위치", recordOpenFolder: "녹화 폴더 열기",
    recordingSaved: "녹화 파일을 저장하고 소스 미디어에 추가했습니다.", groupCount: "개 요소", addGroup: "그룹을 타임라인에 추가", showGroupItems: "그룹 구성 요소 보기", hideGroupItems: "그룹 구성 요소 숨기기", recordingExit: "녹화를 먼저 종료하세요.",
    mediaCount: "미디어", clipCount: "클립", working: "처리 중…",
    engine: "미디어 엔진", needEngine: "미디어 엔진에서 FFmpeg와 FFprobe 폴더를 지정하세요.", engineReady: "FFmpeg 미디어 엔진 연결 완료",
    engineIntro: "가져오기, 녹화, 내보내기에는 FFmpeg가 필요합니다. ‘내려받기’를 누르면 공개 빌드(Windows는 gyan.dev, macOS는 martin-riedl.de)를 받아 게시된 체크섬을 확인한 뒤 앱 데이터 폴더에 설치합니다. FFmpeg는 GPL 라이선스로 배포됩니다. 이미 설치했다면 ‘폴더 지정’을 누르세요.",
    engineManualOnly: "가져오기, 녹화, 내보내기에는 FFmpeg가 필요합니다. 이 시스템에서는 자동 내려받기를 지원하지 않으니 FFmpeg를 설치한 뒤 ‘폴더 지정’에서 ffmpeg와 ffprobe가 있는 폴더를 선택하세요.",
    engineDownload: "내려받기", engineFolder: "폴더 지정", later: "나중에", stop: "중지",
    engineDownloading: "FFmpeg 내려받는 중 ({file}/{files}) · {mb} MB", engineInstalling: "체크섬 확인 및 설치 중…",
    cancelled: "작업을 취소했습니다.",
    recoverAsk: "저장하지 않고 종료된 작업이 있습니다. 복구하시겠습니까?", recover: "복구", discardRecovery: "버리기",
    recovered: "저장하지 않은 작업을 복구했습니다. 저장해야 프로젝트에 반영됩니다.",
  },
  en: {
    record: "Record screen", newProject: "New project", openProject: "Open", saveProject: "Save", export: "Export",
    projectOptions: "Interchange", importCamtasia: "Import Camtasia project", exportCamtasia: "Export Camtasia project",
    relinkCamtasia: "Relink Camtasia media", relinkPrompt: "Missing clips are still on the timeline. Choose the folder containing the original media?", relinkDone: "Relinked {count} media sources.",
    untitled: "Untitled project", media: "Media", import: "Import", all: "All", video: "Video", image: "Image",
    audio: "Audio", object: "Shapes", cursor: "Cursor", addObject: "Add shape", objectType: "Shape type",
    textObject: "Text box", rectangleObject: "Rectangle", ellipseObject: "Ellipse", triangleObject: "Triangle", arrowObject: "Arrow",
    calloutObject: "Callout", zoomObject: "Zoom and pan", blurObject: "Blur",
    regionHelp: "Set the area of Zoom and pan or Blur by moving and resizing it in the program monitor. Zoom and pan fills the screen with the area, and back-to-back zooms pan between areas.",
    cursorHighlight: "Cursor highlight", cursorClick: "Click effect", cursorEffects: "Cursor effects", effectNeedsCursor: "Apply this to a cursor clip.",
    cursorSize: "Scale", cursorHide: "Hide in this clip", cursorSmooth: "Smooth movement",
    speed: "Speed (×)",
    importSubtitles: "Import subtitles (SRT)", exportSubtitles: "Export subtitles (SRT)", subtitleTrack: "Subtitles",
    subtitlesImported: "Imported {count} subtitles.", subtitlesLimited: "Only the first {count} subtitles were imported because the file is large.",
    subtitleNone: "No subtitles were found in the file.", subtitlesExported: "Subtitles exported.", noSubtitles: "There are no text clips to export.",
    objectText: "Text", color: "Color", fontSize: "Font size", alignment: "Alignment", alignLeft: "Left", alignCenter: "Center", alignRight: "Right",
    editObject: "Edit shape", apply: "Apply", graphicTooLarge: "The shape image exceeds the project storage limit.", mediaEmpty: "Import your media", mediaHelp: "Drop video, image, or audio files here or on the timeline.",
    noMatches: "No media of this type.", program: "Program monitor", sourceMonitor: "Source monitor",
    backTimeline: "Show timeline", viewerEmpty: "Add a clip to the timeline", format: "Output size", volume: "Volume",
    inspector: "Clip properties", noSelection: "No clip selected", selectionHelp: "Select a clip on the timeline.",
    source: "Source media", trim: "Position and trim", track: "Track", start: "Timeline position (s)", sourceIn: "Source in (s)",
    length: "Duration (s)", timeline: "Timeline", addTrack: "Add track", split: "Split", delete: "Delete", undo: "Undo", redo: "Redo",
    playhead: "Playhead", rangeStart: "Start", rangeEnd: "End",
    cropMode: "Crop", framing: "Crop and rotation", rotation: "Rotation (°)",
    cropLeft: "Left (%)", cropTop: "Top (%)", cropRight: "Right (%)", cropBottom: "Bottom (%)",
    camtasiaFraming: "Crop and rotation are applied to MP4 exports.", cutRange: "Delete range (leave gap)", rippleRange: "Delete range and close gap", noRange: "Set a range with the handles beside the playhead first.", rangeCut: "Range deleted.",
    motion: "Position and animation", motionX: "Position X (px)", motionY: "Position Y (px)", motionWidth: "Scale X (%)", motionHeight: "Scale Y (%)",
    jumpKeyframe: "Go to keyframe", setKeyframe: "Save keyframe", resetMotion: "Reset", moveHeadIntoClip: "Move the playhead into the clip.",
    keyframeLimit: "This clip has reached the keyframe limit.", keyframeSaved: "Keyframe saved.",
    transitions: "Transitions", shapeSettings: "Shape settings", defaultText: "Text", transitionSettings: "Transition settings", transitionOutSettings: "Ending transition settings", removeTransition: "Remove transition", secondsShort: "s", resizeTimeline: "Resize workspace and timeline", shapesHelp: "Drag a shape onto the timeline or the canvas, or press it to add it at the playhead. Change it in the right panel.", transitionsHelp: "Drag a transition across two touching clips, or onto the front or back of a single clip. You can also select a clip and click a transition.", transitionKind: "Transition", transitionNone: "None", transitionLength: "Transition length (s)", transitionHint: "Drop a transition across two touching clips or on the front or back of a clip.", transitionApplied: "{name} transition applied ({length}). Select the transition marker to change it in the right panel.", transition_fade: "Fade", transition_fadeblack: "Fade through black", transition_wipeleft: "Wipe", transition_slideleft: "Push", transition_circleopen: "Shape", transition_dissolve: "Dissolve", transition_zoomin: "Zoom",
    transition_split: "Split", transition_reveal: "Reveal", transition_cut: "Cut", transition_randomBar: "Random Bars", transition_uncover: "Uncover", transition_cover: "Cover", transition_flash: "Flash", transition_fallOver: "Fall Over", transition_drape: "Drape", transition_curtains: "Curtains", transition_wind: "Wind", transition_prestige: "Prestige", transition_fracture: "Fracture", transition_crush: "Crush", transition_peelOff: "Peel Off", transition_pageCurlDouble: "Page Curl", transition_airplane: "Airplane", transition_origami: "Origami", transition_checker: "Checkerboard", transition_blinds: "Blinds", transition_clock: "Clock", transition_ripple: "Ripple", transition_honeycomb: "Honeycomb", transition_glitter: "Glitter", transition_vortex: "Vortex", transition_shred: "Shred", transition_switch: "Switch", transition_flip: "Flip", transition_gallery: "Gallery", transition_cube: "Cube", transition_doors: "Doors", transition_box: "Box", transition_comb: "Comb", transition_random: "Random", transition_pan: "Pan", transition_ferris: "Ferris Wheel", transition_conveyor: "Conveyor", transition_rotate: "Rotate", transition_window: "Window", transition_orbit: "Orbit", transition_flythrough: "Fly Through", transitionOption_l: "To left", transitionOption_r: "To right", transitionOption_u: "Up", transitionOption_d: "Down", transitionOption_lu: "Up-left", transitionOption_ru: "Up-right", transitionOption_ld: "Down-left", transitionOption_rd: "Down-right", transitionOption_vertOut: "Vertical out", transitionOption_vertIn: "Vertical in", transitionOption_horzOut: "Horizontal out", transitionOption_horzIn: "Horizontal in", transitionOption_smoothlyLeft: "Smoothly left", transitionOption_smoothlyRight: "Smoothly right", transitionOption_blackLeft: "Through black, left", transitionOption_blackRight: "Through black, right", transitionOption_plain: "Instant", transitionOption_throughBlack: "Through black", transitionOption_vert: "Vertical", transitionOption_horz: "Horizontal", transitionOption_circle: "Circle", transitionOption_diamond: "Diamond", transitionOption_plus: "Plus", transitionOption_in: "In", transitionOption_out: "Out", transitionOption_singleL: "Single left", transitionOption_singleR: "Single right", transitionOption_clockwise: "Clockwise", transitionOption_counterClockwise: "Counterclockwise", transitionOption_wedge: "Wedge", transitionOption_center: "Center", transitionOption_hexL: "Hexagons left", transitionOption_hexR: "Hexagons right", transitionOption_hexU: "Hexagons up", transitionOption_hexD: "Hexagons down", transitionOption_stripsIn: "Strips in", transitionOption_stripsOut: "Strips out", transitionOption_particlesIn: "Particles in", transitionOption_particlesOut: "Particles out", transitionOption_rotate: "Rotate", transitionOption_inBounce: "In with bounce", transitionOption_outBounce: "Out with bounce", transitionGroup_subtle: "Subtle", transitionGroup_exciting: "Exciting", transitionGroup_dynamic: "Dynamic content", transitionOption: "Effect option",
    tabEffects: "Effects", effectsHelp: "Drag an effect onto a timeline clip, or select a clip and press the effect.", audioFadeIn: "Audio fade in", audioFadeOut: "Audio fade out", denoise: "Noise reduction", audioFadeInSeconds: "Audio fade in (s)", audioFadeOutSeconds: "Audio fade out (s)", effectNeedsAudio: "This effect needs a clip with audio.", effectNeedsVisual: "Apply this to a video, image, or shape clip.", effectApplied: "Effect applied.", effectHint: "Drag the effect onto a clip, or select a clip first.", denoiseExport: "Noise reduction is applied to MP4 exports.", layerMask: "Layer Mask", maskMode: "Mask mode", maskNone: "Off", maskAlpha: "Alpha", maskAlphaInvert: "Alpha invert", maskLuminosity: "Luminosity", maskLuminosityInvert: "Luminosity invert", layerMaskHelp: "Uses this clip as a mask for lower tracks. Works with position, scale, rotation, and morph animations.", clipHead: "Go to clip start", clipTail: "Go to clip end",
    previousClipPoint: "Go to previous clip point", nextClipPoint: "Go to next clip point",
    morph: "Morph", morphHint: "Drop Morph on a video, image, or shape clip.", morphLength: "Morph duration (s)",
    morphPoint: "Morph point", removeMorph: "Remove morph", removeMorphPoint: "Remove point",
    camtasiaMorph: "Morph is applied to CapStudio projects and MP4 exports.",
    tabMedia: "Source media", tabShapes: "Shapes", tabTransitions: "Transitions", tabAnimation: "Animation",
    selectVisualClip: "Select a video or image clip in the timeline.", fadeIn: "Fade in (s)", fadeOut: "Fade out (s)", camtasiaFades: "Fades, clip transitions, and audio effects are applied to MP4 exports.",
    personalLibrary: "Personal Library", addPersonal: "Add Files", savePersonal: "Save to Library", personalSaved: "Saved to the personal library.",
    personalHelp: "Add or drop icons, images, video, or audio here.",
    resetTransform: "Reset Transform", transformReset: "Position, scale, rotation, and crop reset.",
    saveFrame: "Save Current Frame as PNG", frameSaved: "PNG saved.", frameLocation: "Save the project first to place the PNG in its folder.", frameOutside: "Move the playhead inside the edited timeline.",
    detachAudio: "Separate video and audio", detachedAudio: "Audio moved to a separate track below the video.",
    appAbout: "About", githubRepo: "GitHub repository", zoomFit: "Fit timeline", canvasZoomIn: "Zoom in canvas", canvasZoomOut: "Zoom out canvas", canvasZoomFit: "Fit canvas to view (Ctrl/Cmd+wheel to zoom)", canvasGridToggle: "Show canvas dashed grid", canvasGridSize: "Canvas snap grid (center line always kept)", alignToolbar: "Align selected objects", alignObjLeft: "Align left", alignObjCenter: "Align horizontal center", alignObjRight: "Align right", alignObjTop: "Align top", alignObjMiddle: "Align vertical middle", alignObjBottom: "Align bottom", distributeH: "Distribute horizontally (3+ objects)", distributeV: "Distribute vertically (3+ objects)", panMode: "Pan", panModeHelp: "When on, dragging moves the whole canvas view instead of objects. You can also drag with the middle button.", zoomOut: "Zoom out", zoomIn: "Zoom in",
    zoom: "Zoom", first: "Go to start", back: "Previous frame", play: "Play", pause: "Pause", forward: "Next frame", last: "Go to end",
    hideTrack: "Disable", showTrack: "Enable", addToTimeline: "Add to timeline",
    trackTitle: "Track name", trackState: "Track state", trackActive: "Active", trackMuteAudio: "Mute audio", trackMuteVideo: "Audio only", trackOff: "Off",
    trackActions: "Track actions", trackMoveUp: "Move up", trackMoveDown: "Move down", trackDuplicate: "Duplicate track", trackDelete: "Delete track", trackCopySuffix: "copy", removeUnused: "Remove unused", removeUnusedMedia: "Remove unused media", unusedRemoved: "Removed {count} unused media items.", noUnusedMedia: "No unused media.",
    copyClip: "Copy clip", cutClip: "Cut clip", pasteClip: "Paste clip", clipCopied: "Clip copied.", clipCut: "Clip cut.", clipPasted: "Clip pasted.", clipsSelected: "{count} clips selected.",
    replaceClipTitle: "Replace clip", replaceFromStart: "Replace from start", replaceFromStartDesc: "Match start and duration from the head of the new clip.", replaceFromEnd: "Replace from end", replaceFromEndDesc: "Align the end of the new clip to the existing end.", replaceRipple: "Ripple replace (full length)", replaceRippleDesc: "Use the full new duration and shift later clips on the track.", replaceKeepEffects: "Keep transform, transitions, and effects", clipReplaced: "Clip replaced.",
    ready: "Ready", importing: "Analyzing media…", saved: "Project saved", exporting: "Rendering MP4…",
    exportChoosePath: "Choose where to save the file.", exportPass: "Rendering pass {attempt}", exportRecompressing: "Recompressing video (pass {attempt})", exportVerifying: "Checking file size…", exportWriting: "Saving the file…",
    exported: "Export complete", exportPreset: "Preset", presetManual: "Custom settings", preset_original: "Original, high quality", preset_1080: "1080p standard", preset_720: "720p light", preset_limit100: "Up to 100 MB", preset_small: "480p smallest", presetName: "New preset name", presetSave: "Save current", presetDelete: "Delete", presetSaved: "Preset saved.", exportTitle: "Export MP4", exportResolution: "Resolution", exportOriginal: "original", exportFps: "Frame rate", exportQuality: "Quality", qualityHigh: "High", qualityMedium: "Medium", qualityLow: "Low", exportAudio: "Audio (AAC)", exportMute: "No audio", exportLimit: "Limit file size", exportSize: "Maximum size (MB)", exportLimitHelp: "Saves the first result that fits the limit at the selected resolution. The frame rate and audio bitrate may be adjusted.", exportGpu: "Use GPU acceleration", exportGpuChecking: "Use GPU acceleration (checking)", exportGpuNone: "Use GPU acceleration (no GPU encoder available)", exportAdjusted: "Adjusted to {fps} fps and {audio} kbps audio to fit the size.", exportFallback: "The CPU re-encoded the video to fit the size target.", invalid: "The clip overlaps another clip or exceeds its source bounds.", opened: "Project opened.",
    discard: "You have unsaved changes. Save them?", dontSave: "Don't Save", cancel: "Cancel", missing: "The original file could not be found.",
    previewFailed: "This file cannot be played in the system preview.", previewCutTimeout: "Playback stopped because the next clip could not be loaded.", recorderTitle: "Screen recording",
    recordHelp: "Save the screen and selected tracks in one recording bundle.",
    systemAudio: "System audio", microphone: "Microphone", cursorEvents: "Cursor movement and clicks",
    captureTarget: "Recording area", captureWindow: "App window", monitor: "Monitor", captureAll: "All monitors",
    captureRegion: "Custom region", capturePreview: "Select region in preview", captureWidth: "Width", captureHeight: "Height",
    identifyMonitors: "Identify monitors", captureWindowUnavailable: "No app windows are available to record.",
    captureWindowRequiresOS: "App-window recording requires macOS 15 or later.",
    close: "Close", startRecord: "Start recording", stopRecord: "Stop recording", recording: "Recording screen", recordSaving: "Saving recording…",
    recordPause: "Pause", recordResume: "Resume recording", recordingPaused: "Recording paused", recordingHotkeyUnavailable: "Recording shortcuts unavailable",
    recordingFolder: "Recording folder", recordChangeFolder: "Change Folder", recordDefaultFolder: "Default Location", recordOpenFolder: "Open Recordings",
    recordingSaved: "Recording saved and added to Source Media.", groupCount: " items", addGroup: "Add group to timeline", showGroupItems: "Show group items", hideGroupItems: "Hide group items", recordingExit: "Stop the current recording first.",
    mediaCount: "media", clipCount: "clips", working: "Working…",
    engine: "Media engine", needEngine: "Choose the folder containing FFmpeg and FFprobe under Media engine.", engineReady: "FFmpeg media engine connected",
    engineIntro: "Importing, recording and exporting need FFmpeg. Download fetches a public build (gyan.dev on Windows, martin-riedl.de on macOS), checks its published checksum and installs it in the app data folder. FFmpeg is distributed under the GPL. If FFmpeg is already installed, choose Choose folder.",
    engineManualOnly: "Importing, recording and exporting need FFmpeg. Automatic download is not available on this system, so install FFmpeg and use Choose folder to select the folder with ffmpeg and ffprobe.",
    engineDownload: "Download", engineFolder: "Choose folder", later: "Later", stop: "Stop",
    engineDownloading: "Downloading FFmpeg ({file}/{files}) · {mb} MB", engineInstalling: "Checking and installing…",
    cancelled: "Cancelled.",
    recoverAsk: "CapStudio closed with unsaved work. Recover it?", recover: "Recover", discardRecovery: "Discard",
    recovered: "Unsaved work recovered. Save to keep it in a project.",
  },
});

type Key = keyof typeof messages.ko;
const t = (key: Key) => messages[currentLang()][key];
const el = <T extends HTMLElement = HTMLElement>(id: string) => document.getElementById(id) as T;
const button = (id: string) => el<HTMLButtonElement>(id);
const input = (id: string) => el<HTMLInputElement>(id);
const select = (id: string) => el<HTMLSelectElement>(id);
const element = <K extends keyof HTMLElementTagNameMap>(name: K, className = "") => {
  const node = document.createElement(name);
  node.className = className;
  return node;
};
const clamp = (n: number, min: number, max: number) => Math.min(max, Math.max(min, n));
const url = (path: string) => convertFileSrc(path);
const clipId = () => crypto.randomUUID();
const objectImage = (media: Media) => "data:image/png;base64," + media.objectPng;

let project = newProject();
let personalMedia: Media[] = [];
let personalLoaded = false;
let selection: string | undefined;
// Clips added with Shift/Ctrl/Cmd-click, a marquee or Select All. `selection` stays the primary clip shown in the
// inspector; when it is not in this set (any code that selects another clip), the selection is that clip alone.
let multi = new Set<string>();
let sourcePreview: string | undefined;
let filter: Kind | "all" = "all";
let playhead = 0;
let timelineRange: [start: number, end: number] | undefined;
let sourceHead = 0;
let scale = 48;
let monitorVolume = 1;
let playing = false;
let frameRequest = 0;
let recordStarted = 0;
let recordStopping = false;
let recordPausedAt = 0;
let recordPausedMs = 0;
let recordPausePending = false;
let recordStopQueued = false;
let recordName = "";
type RecordingLocation = { path: string; custom: boolean };
let recordingLocation: RecordingLocation | undefined;
/** Clip transition slot currently shown in the right panel instead of its clip properties. */
let transitionFor: { id: string; edge: "in" | "out" } | undefined;
let morphSelection: { id: string; key?: number } | undefined;
const expandedGroups = new Set<string>();
type Display = { id: string; x: number; y: number; width: number; height: number };
type CaptureWindow = { id: string; title: string };
type Region = { x: number; y: number; width: number; height: number };
type CaptureTarget = { kind: "window"; window: string } | { kind: "all" }
  | { kind: "monitor"; display: string } | { kind: "region"; display: string; region: Region };
type CaptureSources = { displays: Display[]; windows: CaptureWindow[]; windowSupported: boolean };
let captureSources: CaptureSources = { displays: [], windows: [], windowSupported: true };
let regionStart: { x: number; y: number; pointer: number } | undefined;
const regionFields = ["x", "y", "width", "height"] as const;
let dirty = false;
let busy = false;
let clipClipboard: { clip: Clip; media?: Media }[] | undefined;
const past: Project[] = [];
const future: Project[] = [];
type ClipDrag = { type: "clip"; clip: Clip; offset: number; preview?: HTMLElement; group?: Clip[]; previews?: HTMLElement[] };
type TrimDrag = { type: "trim"; clip: Clip; side: "start" | "end" };
type EffectKind = AudioEffectKind | "cursorHighlight" | "cursorClick" | "layerMask";
type Drag = { type: "media"; media: Media } | { type: "group"; id: string } | { type: "effect"; effect: EffectKind } | { type: "morph" } | { type: "transition"; kind: TransitionKind } | { type: "shape"; kind: GraphicKind } | ClipDrag | TrimDrag;
let drag: (Drag & { source: HTMLElement; pointer: number; x: number; y: number; active: boolean }) | undefined;
let suppressDragClick = false;
let rows: HTMLElement[] = [];
type PreparedCut = {
  frame: number;
  media: Media;
  href: string;
  position: number;
  rate: number;
  kind: "video" | "audio" | "image";
  node: HTMLVideoElement | HTMLAudioElement | HTMLImageElement;
  imageState?: "ready" | "failed";
};
type PreviewLayer = {
  video: HTMLVideoElement;
  image: HTMLImageElement;
  audio: HTMLAudioElement;
  fx: HTMLElement;
  ring: HTMLElement;
  cut?: PreparedCut;
};
let layers: PreviewLayer[] = [];
let cutWaitStarted: number | undefined;
let holds: { video: HTMLVideoElement; image: HTMLImageElement }[] = [];
let nativeMedia: HTMLMediaElement[] = [];
function defaultTrack() { return project.muted.length - 1; }
const previewErrors = new Set<string>();

function status(message: string, error = false) {
  const target = el("status");
  target.textContent = message;
  target.title = message;
  target.classList.toggle("error", error);
}

function findMedia(id: string | undefined) { return project.media.find((item) => item.id === id); }
function selectedClip() { return project.clips.find((clip) => clip.id === selection); }
function selectedIds(): Set<string> {
  if (!selection) return new Set();
  return multi.has(selection) ? new Set(project.clips.filter((clip) => multi.has(clip.id)).map((clip) => clip.id)) : new Set([selection]);
}
/** Replaces the selection; the first id becomes the primary clip unless `primary` is given. */
function selectClips(ids: Iterable<string>, primary?: string) {
  multi = new Set(ids);
  selection = primary && multi.has(primary) ? primary : multi.values().next().value;
  transitionFor = undefined;
  morphSelection = undefined;
  if (multi.size > 1) status(t("clipsSelected").replace("{count}", String(multi.size)));
  showProgram();
}
function previewMedia() { return findMedia(sourcePreview) ?? personalMedia.find(item => item.id === sourcePreview); }
function shownDuration() { return previewMedia()?.frames ?? duration(project.clips); }
function currentHead() { return sourcePreview ? sourceHead : playhead; }
function setHead(frame: number) {
  if (sourcePreview) sourceHead = frame;
  else playhead = frame;
}
function updateDirty() { el("dirty").hidden = !dirty; }

function remember() {
  past.push(structuredClone(project));
  if (past.length > 60) past.shift();
  future.length = 0;
  dirty = true;
  updateDirty();
}

function setProject(next: Project) {
  stop();
  project = next;
  clearWaveformCache();
  selection = sourcePreview = undefined;
  morphSelection = undefined;
  playhead = sourceHead = 0;
  timelineRange = undefined;
  cropMode = undefined;
  dirty = false;
  past.length = future.length = 0;
  render();
}

function afterEdit() {
  if (selection && !selectedClip()) selection = undefined;
  render();
}

function undoRedo(reverse: boolean) {
  const from = reverse ? past : future;
  const to = reverse ? future : past;
  const next = from.pop();
  if (!next) return;
  stop();
  to.push(project);
  project = next;
  if (!previewMedia()) sourcePreview = undefined;
  dirty = true;
  afterEdit();
}

// Native Save / Don't Save / Cancel; resolves true when the current project may be replaced or closed.
async function canDiscard(): Promise<boolean> {
  if (recordStarted) {
    status(t(recordStopping ? "recordSaving" : "recordingExit"), !recordStopping);
    return false;
  }
  if (!dirty) return true;
  const choice = await invoke<string>("confirm_unsaved",
    { message: t("discard"), save: t("saveProject"), discard: t("dontSave"), cancel: t("cancel") }).catch(() => "cancel");
  if (choice === "save") await saveProject();
  return choice === "discard" || (choice === "save" && !dirty);
}

async function operation(task: () => Promise<void>, message?: string) {
  if (busy) return;
  busy = true;
  if (message) status(message);
  updateControls();
  try { await task(); }
  catch (error) { status(String(error), true); }
  finally { busy = false; updateControls(); }
}

// Group members are placed together on new tracks with their recorded offsets unless `grouped` is false.
function addMedia(items: Media[], target?: { track?: number; start: number }, grouped = true): boolean {
  const fresh = items.filter((item, index) => !findMedia(item.id) && items.findIndex((other) => other.id === item.id) === index);
  const clips: Clip[] = [];
  const members = grouped ? items.filter((item) => item.group) : [];
  const singles = items.filter((item) => !members.includes(item));
  const groups = [...new Set(members.map((item) => item.group!.id))]
    .map((id) => members.filter((item) => item.group!.id === id));
  if (target) {
    const track = target.track ?? defaultTrack();
    let start = target.start;
    for (const item of singles) {
      const clip = placement(clipId(), item, track, start, [...project.clips, ...clips]);
      if (!clip) continue;
      clips.push(clip);
      start = clip.start + clip.length;
    }
  }
  if (fresh.length || clips.length || (target && groups.length)) {
    remember();
    project.media.push(...fresh);
    project.clips.push(...clips);
    if (target) {
      for (const group of groups) clips.push(...placeGroup(group, target.start, target.track ?? 0));
    }
    filter = "all";
    if (clips.length) {
      selection = clips[0].id;
      showProgram();
    } else render();
  }
  return !target || clips.length === singles.length + groups.reduce((sum, group) => sum + group.length, 0);
}

/** Inserts one new track per member at `track` and adds the members' clips in sync; call after remember(). */
function placeGroup(members: Media[], start: number, track: number): Clip[] {
  const ordered = members.filter((media) => !media.missing && start + media.group!.offset < LIMIT)
    .sort((a, b) => a.group!.order - b.group!.order);
  for (const clip of project.clips) if (clip.track >= track) clip.track += ordered.length;
  insertTrackSlots(track, ordered.map(() => "active"));
  const clips = ordered.map((media, index) => ({ id: clipId(), mediaId: media.id, track: track + index,
    start: start + media.group!.offset, sourceIn: 0, length: Math.min(media.frames, LIMIT - start - media.group!.offset), volume: defaultClipVolume(media) }));
  project.clips.push(...clips);
  return clips;
}

function groupMembers(id: string) { return project.media.filter((media) => media.group?.id === id); }

function insertGroup(id: string) {
  if (!addMedia(groupMembers(id), { track: 0, start: playhead })) status(t("invalid"), true);
}

type ImportResult = { media: Media[]; errors: string[] };
type LibraryImport = ImportResult & { icons: { name: string; svg: string }[] };

function updatePersonalLibrary(items: Media[]) {
  const latest = new Map([...personalMedia, ...items].map(item => [item.id, item]));
  personalMedia = [...latest.values()].sort((a, b) => a.name.localeCompare(b.name, currentLang()));
  renderPersonalLibrary();
}

function renderPersonalLibrary() {
  el("personal-grid").replaceChildren(...personalMedia.map(item => mediaCard(item)));
  el("personal-empty").hidden = personalMedia.length > 0;
}

async function saveIcon(name: string, svg: string) {
  // Loading the SVG as an image keeps its scripts and external resources inactive.
  const source = URL.createObjectURL(new Blob([svg], { type: "image/svg+xml" }));
  try {
    const img = new Image();
    img.src = source;
    await img.decode();
    if (!img.naturalWidth || !img.naturalHeight) throw new Error(t("invalid"));
    const scale = Math.min(1, 1024 / Math.max(img.naturalWidth, img.naturalHeight));
    const canvas = document.createElement("canvas");
    canvas.width = Math.max(1, Math.round(img.naturalWidth * scale));
    canvas.height = Math.max(1, Math.round(img.naturalHeight * scale));
    canvas.getContext("2d")!.drawImage(img, 0, 0, canvas.width, canvas.height);
    const png = canvas.toDataURL("image/png").split(",")[1];
    return await invoke<Media>("save_personal_png", { name, png });
  } finally {
    URL.revokeObjectURL(source);
  }
}

function importPersonal(id?: number) {
  return operation(async () => {
    const result = await invoke<LibraryImport>("import_personal_media", { id });
    for (const icon of result.icons) {
      try {
        result.media.push(await saveIcon(icon.name, icon.svg));
      } catch (error) {
        result.errors.push(icon.name + ": " + String(error));
      }
    }
    updatePersonalLibrary(result.media);
    status(result.errors.join("\n") || t(result.media.length ? "personalSaved" : "ready"), result.errors.length > 0);
  }, t("importing"));
}

function importMedia(drop?: { id: number; target?: { track?: number; start: number } }) {
  return operation(async () => {
    const result = drop
      ? await invoke<ImportResult>("import_dropped_media", { id: drop.id })
      : await invoke<ImportResult>("import_media");
    const placed = addMedia(result.media, drop?.target);
    if (!placed) result.errors.push(t("invalid"));
    status(result.errors.join("\n") || t("ready"), result.errors.length > 0);
  }, t("importing"));
}

function selectSource(media: Media) {
  stop();
  sourcePreview = media.id;
  sourceHead = 0;
  selection = undefined;
  el("monitor-heading").textContent = t("sourceMonitor");
  el("monitor-heading").classList.remove("sr-only");
  button("return-program").hidden = false;
  renderTimeline();
  renderInspector();
  updateControls();
  updateViewer(true);
}

function showProgram() {
  stop();
  sourcePreview = undefined;
  render();
}

function insert(media: Media) {
  const track = selectedClip()?.track ?? defaultTrack();
  if (media.missing) { status(t("missing"), true); return; }
  const clip: Clip = { id: clipId(), mediaId: media.id, track, start: duration(project.clips.filter((item) => item.track === track)),
    sourceIn: 0, length: media.frames, volume: defaultClipVolume(media) };
  if (!validClip(clip, media, project.clips)) { status(t("invalid"), true); return; }
  remember();
  if (!findMedia(media.id)) project.media.push(media);
  project.clips.push(clip);
  selection = clip.id;
  showProgram();
  status(t("ready"));
}

function editClip(change: Partial<Clip>) {
  const clip = selectedClip();
  const media = findMedia(clip?.mediaId);
  if (!clip || !media) return;
  const next = { ...clip, ...change };
  if (!validClip(next, media, project.clips)) {
    status(t("invalid"), true);
    renderInspector();
    return;
  }
  if (next.length !== clip.length) {
    for (const key of fadeKeys) next[key] = fadeFrames(next, key) || undefined;
    next.audioEffects = cleanAudioEffects(next.audioEffects, next.length);
    if (next.transition) next.transition = { ...next.transition, frames: Math.min(next.transition.frames, next.length) };
  }
  if (JSON.stringify(clip) === JSON.stringify(next)) return;
  remember();
  Object.assign(clip, next);
  afterEdit();
  status(t("ready"));
}

function activeRange() {
  return timelineRange && timelineRange[0] < timelineRange[1] ? timelineRange : undefined;
}

/** Removes the range [start, end) from every track; with `ripple` later clips move left to close the gap. */
function cutRange(ripple: boolean) {
  const range = activeRange();
  if (!range) { status(t("noRange"), true); return; }
  const [start, end] = range;
  const span = end - start;
  const next: Clip[] = [];
  for (const clip of project.clips) {
    const media = findMedia(clip.mediaId);
    const stop = clip.start + clip.length;
    if (!media || stop <= start || clip.start >= end) {
      next.push(ripple && clip.start >= end ? { ...clip, start: clip.start - span } : clip);
      continue;
    }
    if (clip.start < start) next.push(splitClip(clip, media, start, clip.id)![0]);
    if (stop > end) {
      const right = splitClip(clip, media, end, clip.start < start ? clipId() : clip.id)![1];
      next.push(ripple ? { ...right, start: right.start - span } : right);
    }
  }
  remember();
  project.clips = next;
  timelineRange = undefined;
  playhead = start;
  afterEdit();
  status(t("rangeCut"));
}

function clearRange() {
  timelineRange = undefined;
  updateTimelineHandles(duration(project.clips));
}

function splitSelected() {
  const clip = selectedClip();
  const media = findMedia(clip?.mediaId);
  if (!clip || !media) return;
  const pair = splitClip(clip, media, playhead, clipId());
  if (!pair) return;
  remember();
  project.clips.splice(project.clips.indexOf(clip), 1, ...pair);
  selection = pair[1].id;
  afterEdit();
}

function deleteSelected() {
  const ids = selectedIds();
  if (!ids.size) return;
  remember();
  project.clips = project.clips.filter((item) => !ids.has(item.id));
  selection = undefined;
  multi.clear();
  afterEdit();
}

/** Clips a copy or cut acts on: the whole selection when `clip` is part of it, otherwise `clip` alone. */
function clipsFor(clip?: Clip) {
  const selected = selectedIds();
  const ids = clip && selected.has(clip.id) ? selected : new Set(clip ? [clip.id] : []);
  return project.clips.filter((item) => ids.has(item.id));
}

function storeClipboard(clips: Clip[]) {
  clipClipboard = clips.map((clip) => {
    const media = findMedia(clip.mediaId);
    return { clip: structuredClone(clip), media: media ? structuredClone(media) : undefined };
  });
}

function copySelected(clip = selectedClip()) {
  const clips = clipsFor(clip);
  if (!clips.length) return;
  storeClipboard(clips);
  status(t("clipCopied"));
}

function cutSelected(clip = selectedClip()) {
  const clips = clipsFor(clip);
  if (busy || !clips.length) return;
  storeClipboard(clips);
  remember();
  project.clips = project.clips.filter((item) => !clips.includes(item));
  if (!selectedClip()) { selection = undefined; transitionFor = undefined; morphSelection = undefined; }
  multi.clear();
  afterEdit();
  status(t("clipCut"));
}

/** Pastes the clipboard keeping the clips' relative times and tracks, at the playhead (or the given spot). */
function pasteClip(targetTrack?: number, targetFrame?: number) {
  if (busy || !clipClipboard?.length) return;
  const items = clipClipboard.map(({ clip, media }) => ({ clip, media: findMedia(clip.mediaId) ?? media }));
  if (items.some((item) => !item.media)) return;
  if (items.some((item) => item.media!.missing)) { status(t("missing"), true); return; }
  const base = Math.min(...items.map(({ clip }) => clip.start));
  const span = Math.max(...items.map(({ clip }) => clip.start + clip.length)) - base;
  const top = Math.min(...items.map(({ clip }) => clip.track));
  const lastTrack = Math.max(0, rows.length - 1 - (Math.max(...items.map(({ clip }) => clip.track)) - top));
  const preferredTrack = clamp(targetTrack ?? selectedClip()?.track ?? top, 0, lastTrack);
  const desiredStart = clamp(Math.round(targetFrame ?? playhead), 0, Math.max(0, LIMIT - span));
  const place = (track: number, start: number): Clip[] => items.map(({ clip }) => ({
    ...structuredClone(clip), id: clipId(), track: track + clip.track - top, start: start + clip.start - base }));
  const fits = (clips: Clip[]) => clips.every((clip, i) => validClip(clip, items[i].media!, [...project.clips, ...clips]));
  let next: Clip[] | undefined;
  const tracks = Array.from({ length: lastTrack + 1 }, (_, i) => i)
    .sort((a, b) => Math.abs(a - preferredTrack) - Math.abs(b - preferredTrack));
  for (const track of tracks) {
    const candidate = place(track, desiredStart);
    if (fits(candidate)) { next = candidate; break; }
  }
  // No free tracks: slide later on the preferred tracks, past whatever blocks the group.
  for (let start = desiredStart; !next && start + span <= LIMIT;) {
    const candidate = place(preferredTrack, start);
    if (fits(candidate)) { next = candidate; break; }
    const blockers = candidate.flatMap((clip) => project.clips
      .filter((other) => other.track === clip.track && other.start < clip.start + clip.length && clip.start < other.start + other.length)
      .map((other) => other.start + other.length - (clip.start - start)));
    if (!blockers.length) break;
    start = Math.max(start + 1, ...blockers);
  }
  if (!next) { status(t("invalid"), true); return; }
  remember();
  for (const { media } of items) if (!findMedia(media!.id)) project.media.push(structuredClone(media!));
  project.clips.push(...next);
  multi = new Set(next.map((clip) => clip.id));
  selection = next[0].id;
  transitionFor = undefined;
  morphSelection = undefined;
  afterEdit();
  status(t("clipPasted"));
}

function renderLibrary() {
  el("filters").querySelectorAll<HTMLButtonElement>("button").forEach((item) => {
    item.setAttribute("aria-pressed", String(item.dataset.type === filter));
  });
  const media = project.media.filter((item) => filter === "all" || item.kind === filter);
  const cards: HTMLElement[] = [];
  const shownGroups = new Set<string>();
  for (const item of media) {
    const group = item.group;
    if (!group) { cards.push(mediaCard(item)); continue; }
    if (shownGroups.has(group.id)) continue;
    shownGroups.add(group.id);
    cards.push(groupCard(group.id));
    if (expandedGroups.has(group.id)) {
      cards.push(...media.filter((member) => member.group?.id === group.id).map((member) => mediaCard(member, true)));
    }
  }
  el("library-empty").hidden = media.length > 0;
  el("library-empty").querySelector("strong")!.textContent = t(project.media.length ? "noMatches" : "mediaEmpty");
  el("library-empty").querySelector("p")!.hidden = project.media.length > 0;
  button("import-empty").hidden = project.media.length > 0;
  el("media-grid").replaceChildren(...cards);
}

function groupCard(id: string) {
  const members = groupMembers(id).sort((a, b) => a.group!.order - b.group!.order);
  const group = members[0].group!;
  const cover = members.find((media) => media.kind === "video") ?? members[0];
  const card = element("article", "media-card group-card");
  card.dataset.group = id;
  card.dataset.kind = cover.kind;
  const expanded = expandedGroups.has(id);
  const hit = element("button", "media-hit");
  hit.type = "button";
  hit.title = group.name + " · " + group.archive;
  hit.setAttribute("aria-expanded", String(expanded));
  hit.setAttribute("aria-label", group.name + " · " + t(expanded ? "hideGroupItems" : "showGroupItems"));
  const art = element("span", "media-art");
  if (cover.thumbnail) {
    const img = element("img");
    img.alt = "";
    img.src = url(cover.thumbnail);
    art.append(img);
  }
  const count = element("span", "group-count");
  count.textContent = members.length + t("groupCount");
  const length = element("time", "media-duration");
  length.textContent = timecode(Math.max(...members.map((media) => media.group!.offset + media.frames)));
  art.append(count, length);
  const name = element("span", "media-name");
  name.textContent = (expanded ? "▾ " : "▸ ") + group.name;
  hit.append(art, name);
  hit.addEventListener("click", () => {
    if (expanded) expandedGroups.delete(id); else expandedGroups.add(id);
    renderLibrary();
  });
  hit.addEventListener("dblclick", () => insertGroup(id));
  hit.addEventListener("pointerdown", (event) => startDrag(event, { type: "group", id }));
  const add = element("button", "media-add");
  add.type = "button";
  add.textContent = "+";
  add.title = t("addGroup");
  add.setAttribute("aria-label", t("addGroup") + " · " + group.name);
  add.disabled = members.every((media) => media.missing);
  add.addEventListener("click", () => insertGroup(id));
  card.append(hit, add);
  return card;
}

function mediaCard(item: Media, member = false) {
  const card = element("article", member ? "media-card group-member" : "media-card");
  card.dataset.kind = item.kind;
  card.dataset.selected = String(item.id === sourcePreview);
  const hit = element("button", "media-hit");
  hit.type = "button";
  hit.title = item.missing ? t("missing") : item.name;
  hit.disabled = item.missing;
  const art = element("span", "media-art");
  const thumbnail = (item.kind === "object" || item.kind === "cursor") ? objectImage(item) : item.thumbnail ? url(item.thumbnail)
    : item.kind === "image" && !item.missing ? url(item.path) : undefined;
  if (thumbnail) {
    const img = element("img");
    img.alt = "";
    img.loading = "lazy";
    img.src = thumbnail;
    art.append(img);
  } else {
    art.append(t(item.kind));
    if (item.kind === "audio" && !item.missing) {
      void sourceOverview(item).then((file) => {
        if (!file || !art.isConnected) return;
        item.thumbnail = file;
        const img = element("img");
        img.alt = "";
        img.src = url(file);
        art.firstChild!.replaceWith(img);
      });
    }
  }
  const label = element("time", "media-duration");
  label.textContent = timecode(item.frames);
  art.append(label);
  const name = element("span", "media-name");
  name.textContent = item.name;
  hit.append(art, name);
  hit.addEventListener("click", () => {
    selectSource(item);
    el("pane-media").parentElement!.querySelectorAll<HTMLElement>(".media-card").forEach((node) => { node.dataset.selected = String(node === card); });
  });
  hit.addEventListener("dblclick", () => insert(item));
  hit.addEventListener("pointerdown", (event) => startDrag(event, { type: "media", media: item }));
  const add = element("button", "media-add");
  add.type = "button";
  add.textContent = "+";
  add.title = t("addToTimeline");
  add.setAttribute("aria-label", t("addToTimeline") + " · " + item.name);
  add.disabled = item.missing;
  add.addEventListener("click", () => insert(item));
  card.append(hit, add);
  return card;
}

function defaultTrackName(index: number) { return t("track") + " " + (rows.length - index); }
function trackName(index: number) { return project.trackNames?.[index]?.trim() || defaultTrackName(index); }
function trackMode(index: number): TrackMode { return getTrackMode(project, index); }

function setTrackMode(index: number, mode: TrackMode) {
  if (!project.trackModes) project.trackModes = project.muted.map((muted) => muted ? "off" : "active");
  project.trackModes[index] = mode;
  project.muted[index] = mode === "off";
}

function setTrackName(index: number, value: string) {
  const trimmed = value.trim();
  const stored = !trimmed || trimmed === defaultTrackName(index) ? "" : trimmed.slice(0, 128);
  const current = project.trackNames?.[index] ?? "";
  if (stored === current) return false;
  remember();
  if (!project.trackNames) project.trackNames = Array.from({ length: project.muted.length }, () => "");
  while (project.trackNames.length < project.muted.length) project.trackNames.push("");
  project.trackNames[index] = stored;
  if (project.trackNames.every((name) => !name)) project.trackNames = undefined;
  return true;
}

function insertTrackSlots(at: number, modes: TrackMode[], names: string[] = modes.map(() => "")) {
  project.muted.splice(at, 0, ...modes.map((mode) => mode === "off"));
  if (project.trackModes || modes.some((mode) => mode !== "active")) {
    if (!project.trackModes) project.trackModes = project.muted.map((_, i) =>
      i >= at && i < at + modes.length ? modes[i - at] : (project.muted[i] ? "off" : "active"));
    else project.trackModes.splice(at, 0, ...modes);
  }
  if (project.trackNames || names.some(Boolean)) {
    if (!project.trackNames) project.trackNames = Array.from({ length: project.muted.length }, (_, i) =>
      i >= at && i < at + names.length ? names[i - at] : "");
    else {
      while (project.trackNames.length < project.muted.length - modes.length) project.trackNames.push("");
      project.trackNames.splice(at, 0, ...names);
    }
  }
}

function moveTrack(from: number, to: number) {
  if (busy || from === to || to < 0 || to >= project.muted.length) return;
  remember();
  const swap = <T>(list: T[] | undefined) => {
    if (!list) return;
    [list[from], list[to]] = [list[to], list[from]];
  };
  swap(project.muted);
  swap(project.trackModes);
  if (project.trackNames) {
    while (project.trackNames.length < project.muted.length) project.trackNames.push("");
    swap(project.trackNames);
    if (project.trackNames.every((name) => !name)) project.trackNames = undefined;
  }
  for (const clip of project.clips) {
    if (clip.track === from) clip.track = to;
    else if (clip.track === to) clip.track = from;
  }
  afterEdit();
}

function duplicateTrack(index: number) {
  if (busy || index < 0 || index >= project.muted.length) return;
  const sourceClips = project.clips.filter((clip) => clip.track === index);
  if (project.clips.length + sourceClips.length > 2000) { status(t("invalid"), true); return; }
  remember();
  const target = index + 1;
  for (const clip of project.clips) if (clip.track >= target) clip.track++;
  const custom = project.trackNames?.[index]?.trim() ?? "";
  const copyName = custom ? (custom + " " + t("trackCopySuffix")).slice(0, 128) : "";
  insertTrackSlots(target, [trackMode(index)], [copyName]);
  for (const clip of sourceClips) {
    project.clips.push({ ...structuredClone(clip), id: clipId(), track: target });
  }
  afterEdit();
}

function deleteTrack(index: number) {
  if (busy || project.muted.length <= 1 || index < 0 || index >= project.muted.length) return;
  remember();
  project.clips = project.clips.filter((clip) => clip.track !== index);
  for (const clip of project.clips) if (clip.track > index) clip.track--;
  project.muted.splice(index, 1);
  project.trackModes?.splice(index, 1);
  if (project.trackNames) {
    project.trackNames.splice(index, 1);
    if (project.trackNames.every((name) => !name)) project.trackNames = undefined;
  }
  if (!selectedClip()) { transitionFor = undefined; morphSelection = undefined; }
  afterEdit();
}

function rowTrack(row: HTMLElement) { return Number(row.dataset.track); }

/** Dragging from an empty part of a track selects the clips the rectangle touches; Shift or Ctrl/Cmd adds to the selection. */
function startMarquee(event: PointerEvent) {
  if (event.button !== 0 || busy || event.target !== event.currentTarget) return;
  const grid = el("time-grid");
  const origin = { x: event.clientX, y: event.clientY };
  const kept = event.shiftKey || event.metaKey || event.ctrlKey ? selectedIds() : new Set<string>();
  const primary = selection;
  let box: HTMLElement | undefined;
  let hits = new Set<string>();
  const move = (moveEvent: PointerEvent) => {
    if (moveEvent.pointerId !== event.pointerId) return;
    if (!box && Math.hypot(moveEvent.clientX - origin.x, moveEvent.clientY - origin.y) < 4) return;
    box ??= grid.appendChild(element("div", "timeline-marquee"));
    const area = grid.getBoundingClientRect();
    const [left, right] = [Math.min(origin.x, moveEvent.clientX), Math.max(origin.x, moveEvent.clientX)];
    const [top, bottom] = [Math.min(origin.y, moveEvent.clientY), Math.max(origin.y, moveEvent.clientY)];
    Object.assign(box.style, { left: left - area.left + "px", top: top - area.top + "px", width: right - left + "px", height: bottom - top + "px" });
    hits = new Set(kept);
    for (const block of grid.querySelectorAll<HTMLElement>(".track .clip[data-clip]")) {
      const rect = block.getBoundingClientRect();
      const inside = rect.left < right && left < rect.right && rect.top < bottom && top < rect.bottom;
      if (inside) hits.add(block.dataset.clip!);
      block.setAttribute("aria-pressed", String(hits.has(block.dataset.clip!)));
    }
  };
  const end = (upEvent: PointerEvent) => {
    if (upEvent.pointerId !== event.pointerId) return;
    window.removeEventListener("pointermove", move);
    window.removeEventListener("pointerup", end);
    window.removeEventListener("pointercancel", end);
    if (!box) return;
    box.remove();
    suppressDragClick = true;
    selectClips(hits, primary);
  };
  window.addEventListener("pointermove", move);
  window.addEventListener("pointerup", end);
  window.addEventListener("pointercancel", end);
}

function syncTracks() {
  if (rows.length === project.muted.length) return;
  nativeMedia.forEach(clearPlayer);
  layers.forEach(discardPreparedCut);
  rows.forEach(row => row.remove());
  document.querySelectorAll(".track-label, .preview-layer, .preview-hold").forEach(node => node.remove());
  const labels = document.querySelector(".track-labels")!;
  rows = project.muted.map((_, i) => {
    const row = element("div", "track");
    row.dataset.track = String(i);
    row.onclick = () => { selection = undefined; showProgram(); };
    row.onpointerdown = startMarquee;
    el("time-grid").insertBefore(row, el("timeline-range"));
    const label = element("div", "track-label");
    label.dataset.trackLabel = String(i);
    const head = element("div", "track-head");
    const title = element("input", "track-name");
    title.type = "text";
    title.maxLength = 128;
    title.dataset.trackName = String(i);
    title.onchange = () => {
      if (setTrackName(i, title.value)) { renderInspector(); updateControls(); }
      title.value = trackName(i);
    };
    title.onkeydown = (event) => {
      if (event.key === "Enter") title.blur();
      else if (event.key === "Escape") { title.value = trackName(i); title.blur(); }
    };
    const actions = element("button", "track-actions");
    actions.type = "button";
    actions.dataset.trackActions = String(i);
    actions.setAttribute("aria-haspopup", "menu");
    actions.innerHTML = '<svg viewBox="0 0 16 16" aria-hidden="true"><circle cx="3" cy="8" r="1.4"/><circle cx="8" cy="8" r="1.4"/><circle cx="13" cy="8" r="1.4"/></svg>';
    actions.onclick = (event) => {
      event.stopPropagation();
      const box = actions.getBoundingClientRect();
      openTrackMenu(i, { x: box.right, y: box.bottom });
    };
    const maskBadge = element("span", "track-mask-badge");
    maskBadge.dataset.trackMask = String(i);
    maskBadge.hidden = true;
    maskBadge.innerHTML = '<svg viewBox="0 0 16 16" aria-hidden="true"><rect x="2" y="3" width="12" height="10" rx="1.5"/><circle cx="8" cy="8" r="2.8" fill="currentColor" opacity=".4"/><circle cx="8" cy="8" r="2.8"/></svg>';
    head.append(title, maskBadge, actions);
    const modeSelect = element("select", "track-mode");
    modeSelect.dataset.trackMode = String(i);
    for (const mode of trackModes) modeSelect.add(new Option("", mode));
    modeSelect.onchange = () => {
      const mode = modeSelect.value as TrackMode;
      if (mode === trackMode(i)) return;
      remember();
      setTrackMode(i, mode);
      render();
    };
    label.append(head, modeSelect);
    labels.append(label);
    return row;
  });
  layers = rows.map((_, i) => {
    const layer = element("div", "preview-layer");
    layer.dataset.layer = String(i);
    el("stage").prepend(layer);
    const video = element("video");
    const image = element("img");
    const audio = element("audio");
    const fx = element("span", "cursor-fx");
    const ring = element("span", "cursor-ring");
    fx.hidden = ring.hidden = true;
    video.playsInline = true;
    video.hidden = image.hidden = true;
    image.alt = "";
    image.draggable = false;
    image.onload = () => { if (!image.hidden && !playing) refreshCanvasSelection(); };
    layer.append(video, image, audio, fx, ring);
    return { video, image, audio, fx, ring };
  });
  // Each track's hold layer sits directly below it and shows a transition's outgoing clip.
  holds = layers.map(({ image: main }) => {
    const layer = element("div", "preview-hold");
    const video = element("video");
    const image = element("img");
    video.playsInline = video.muted = true;
    video.hidden = image.hidden = layer.hidden = true;
    image.alt = "";
    image.draggable = false;
    layer.append(video, image);
    main.parentElement!.before(layer);
    return { video, image };
  });
  nativeMedia = [...layers.flatMap(({ video, audio }) => [video, audio]), ...holds.map(({ video }) => video)];
  nativeMedia.forEach(watchPlayer);
}

function timelineViewWidth() {
  return Math.max(0, el("timeline-scroll").clientWidth - el("timeline-grid").firstElementChild!.getBoundingClientRect().width);
}

const timelineMargin = (width: number) => Math.min(120, width / 4);
const waveforms: ReturnType<typeof timelineWaveform>[] = [];
let waveformTimer = 0;
function scheduleWaveforms() {
  clearTimeout(waveformTimer);
  waveformTimer = window.setTimeout(() =>
    drawTimelineWaveforms(waveforms, el("timeline-scroll"), timelineViewWidth(), scale), 60);
}
el("timeline-scroll").addEventListener("scroll", scheduleWaveforms, { passive: true });

function renderTimeline() {
  waveforms.length = 0;
  const chosen = selectedIds();
  const visibleWidth = timelineViewWidth();
  const end = duration(project.clips);
  if (timelineRange && timelineRange[1] > end) {
    timelineRange = timelineRange[0] < end ? [timelineRange[0], end] : undefined;
  }
  const extent = Math.max(visibleWidth, Math.min(12_000_000, Math.max(end, playhead) * scale / FPS + Math.max(3 * scale, 112)));
  button("playhead-handle").setAttribute("aria-label", t("playhead"));
  const interval = [0.25, .5, 1, 2, 5, 10, 30, 60, 120, 300, 900, 1800, 3600, 7200, 14400].find((gap) => gap * scale >= 79 && extent / (gap * scale) < 750) ?? 28800;
  el("time-grid").style.setProperty("--timeline-width", Math.ceil(extent) + "px");
  el("time-grid").style.setProperty("--major", interval * scale + "px");
  el("time-grid").style.setProperty("--minor", interval * scale / 4 + "px");
  const ticks = [];
  for (let x = 0; x < extent; x += interval * scale) {
    const mark = element("span", "tick");
    mark.style.left = x + "px";
    mark.textContent = timecode(x * FPS / scale);
    ticks.push(mark);
  }
  el("ruler-ticks").replaceChildren(...ticks);
  for (const row of rows) {
    const track = rowTrack(row);
    const mode = trackMode(track);
    const trackClips = project.clips.filter((entry) => entry.track === track);
    const trackMasked = trackClips.some((entry) => Boolean(entry.mask));
    row.toggleAttribute("data-muted", mode === "off");
    row.toggleAttribute("data-masked", trackMasked);
    row.dataset.mode = mode;
    const trackLabel = document.querySelector<HTMLElement>(`.track-label[data-track-label="${track}"]`);
    trackLabel?.toggleAttribute("data-masked", trackMasked);
    const trackMaskBadge = document.querySelector<HTMLElement>(`.track-mask-badge[data-track-mask="${track}"]`);
    if (trackMaskBadge) {
      trackMaskBadge.hidden = !trackMasked;
      trackMaskBadge.title = t("layerMask");
    }
    const children: HTMLElement[] = [];
    for (const clip of trackClips) {
      const media = findMedia(clip.mediaId);
      const block = element("button", "clip");
      block.dataset.clip = clip.id;
      block.toggleAttribute("data-masked", Boolean(clip.mask));
      const kind = media ? clipKind(clip, media) : "video";
      block.dataset.kind = kind;
      block.style.left = clip.start * scale / FPS + "px";
      block.style.width = Math.max(2, clip.length * scale / FPS - 1) + "px";
      block.toggleAttribute("data-missing", Boolean(media?.missing));
      const maskModeKey = clip.mask && ({ alpha: "maskAlpha", alphaInvert: "maskAlphaInvert", luminosity: "maskLuminosity", luminosityInvert: "maskLuminosityInvert" } as const)[clip.mask];
      block.title = (media?.name || t("missing")) + " · " + timecode(clip.length)
        + (maskModeKey ? " · " + t("layerMask") + " (" + t(maskModeKey) + ")" : "")
        + (media?.missing ? "\n" + t("missing") : "");
      if (maskModeKey) {
        const badge = element("span", "clip-mask-badge");
        badge.textContent = t(maskModeKey);
        block.append(badge);
      }
      block.setAttribute("aria-pressed", String(chosen.has(clip.id)));
      block.toggleAttribute("data-fx", Boolean(clip.audioEffects));
      const appendTransitionBadge = (edge: "in" | "out", transition: Transition, startFrame: number, spanFrames: number) => {
        const badge = element("span", "clip-transition-badge");
        badge.dataset.transitionEdge = edge;
        badge.style.left = startFrame * scale / FPS + "px";
        badge.style.width = Math.max(9, spanFrames * scale / FPS) + "px";
        badge.textContent = spanFrames * scale / FPS >= 28 ? secondsText(spanFrames) : "";
        badge.title = transitionLabel(transition) + " · " + secondsText(spanFrames);
        badge.toggleAttribute("data-selected", transitionFor?.id === clip.id && transitionFor.edge === edge && selection === clip.id);
        badge.addEventListener("pointerdown", (event) => event.stopPropagation());
        badge.addEventListener("click", (event) => {
          event.stopPropagation();
          selection = clip.id;
          transitionFor = { id: clip.id, edge };
          morphSelection = undefined;
          showProgram();
        });
        children.push(badge);
        block.title += " · " + badge.title;
      };
      const prior = visualClip(priorClip(clip)) ? priorClip(clip) : undefined;
      const inSplit = clip.transition && prior ? cutTransitionSplit(clip.transition.frames, prior.length, clip.length) : undefined;
      const inAfter = clip.transition ? (inSplit ? inSplit.after : Math.min(clip.transition.frames, clip.length)) : 0;
      if (clip.transition) {
        const startFrame = inSplit ? clip.start - inSplit.before : clip.start;
        const spanFrames = inSplit ? inSplit.before + inSplit.after : inAfter;
        appendTransitionBadge("in", clip.transition, startFrame, spanFrames);
      }
      if (clip.transitionOut) {
        const next = visualClip(nextClip(clip)) ? nextClip(clip) : undefined;
        const cutTail = next?.transition ? cutTransitionSplit(next.transition.frames, clip.length, next.length).before : 0;
        const outFrames = Math.min(clip.transitionOut.frames, Math.max(0, clip.length - inAfter - cutTail));
        if (outFrames > 0) appendTransitionBadge("out", clip.transitionOut, clip.start + clip.length - outFrames, outFrames);
      }
      const span = morphSpan(clip);
      if (clip.morph && span) {
        const arrow = element("span", "clip-morph");
        arrow.style.left = span.start * scale / FPS + "px";
        arrow.style.width = Math.max(2, (span.end - span.start) * scale / FPS) + "px";
        arrow.title = t("morph") + " · " + secondsText(clip.morph.frames);
        arrow.toggleAttribute("data-selected", morphSelection?.id === clip.id);
        for (const key of clip.morph.keys) {
          const frame = clip.morph.start + key.frame;
          if (frame < span.start || frame > span.end) continue;
          const marker = element("span", "morph-point");
          marker.style.left = (frame - span.start) * scale / FPS + "px";
          marker.dataset.morphPoint = String(key.frame);
          marker.title = t("morphPoint") + " · " + timecode(clip.start + frame);
          marker.toggleAttribute("data-selected", morphSelection?.id === clip.id && morphSelection.key === key.frame);
          arrow.append(marker);
        }
        block.append(arrow);
      }
      const name = element("span", "clip-title");
      name.textContent = (media?.name || t("missing")) + (media?.missing ? " · " + t("missing") : "") + (clip.speed ? " · " + clip.speed + "×" : "");
      block.append(name);
      if (media && kind !== "audio" && (media.thumbnail || kind === "object" || kind === "cursor")) {
        const film = element("span", "clip-film");
        const preview = kind === "object" || kind === "cursor" ? objectImage(media) : url(media.thumbnail!);
        film.style.backgroundImage = "url(" + JSON.stringify(preview) + ")";
        block.append(film);
      }
      if (media && !media.missing && clipAudio(clip, media)) {
        const wave = timelineWaveform(clip, media);
        waveforms.push(wave);
        block.append(wave.node);
      }
      block.addEventListener("click", (event) => {
        event.stopPropagation();
        const primary = selectedClip();
        if (event.metaKey || event.ctrlKey) {
          const ids = selectedIds();
          if (ids.has(clip.id)) ids.delete(clip.id); else ids.add(clip.id);
          selectClips(ids, ids.has(clip.id) ? clip.id : selection === clip.id ? undefined : selection);
          return;
        }
        if (event.shiftKey && primary) {
          // Range: every clip overlapping the time span and tracks between the primary clip and this one.
          const [from, to] = [Math.min(primary.start, clip.start), Math.max(primary.start + primary.length, clip.start + clip.length)];
          const [low, high] = [Math.min(primary.track, clip.track), Math.max(primary.track, clip.track)];
          selectClips(project.clips.filter((item) => item.track >= low && item.track <= high &&
            item.start < to && from < item.start + item.length).map((item) => item.id), primary.id);
          return;
        }
        multi.clear();
        const hit = event.target as HTMLElement;
        const marker = hit.closest<HTMLElement>("[data-morph-point]");
        const arrow = hit.closest(".clip-morph");
        transitionFor = undefined;
        morphSelection = arrow ? { id: clip.id, key: marker ? Number(marker.dataset.morphPoint) : undefined } : undefined;
        selection = clip.id;
        showProgram();
        if (marker && clip.morph) seek(clip.start + clip.morph.start + Number(marker.dataset.morphPoint));
      });
      block.addEventListener("pointerdown", (event) => {
        const hit = event.target as HTMLElement;
        if (hit.closest(".clip-morph")) return;
        const side = hit.dataset.trim as TrimDrag["side"] | undefined;
        if (side) { startDrag(event, { type: "trim", clip, side }); return; }
        const offset = event.clientX - block.getBoundingClientRect().left;
        const ids = selectedIds();
        const group = ids.size > 1 && ids.has(clip.id) ? project.clips.filter((item) => ids.has(item.id)) : undefined;
        startDrag(event, { type: "clip", clip, offset, group });
      });
      for (const side of ["start", "end"] as const) {
        const grip = element("span", "clip-trim");
        grip.dataset.trim = side;
        block.append(grip);
      }
      children.push(block);
    }
    row.replaceChildren(...children);
  }
  scheduleWaveforms();
  const modeLabels: Record<TrackMode, Key> = {
    active: "trackActive",
    muteAudio: "trackMuteAudio",
    muteVideo: "trackMuteVideo",
    off: "trackOff",
  };
  document.querySelectorAll<HTMLInputElement>("input[data-track-name]").forEach((control) => {
    const i = Number(control.dataset.trackName);
    const name = trackName(i);
    if (document.activeElement !== control) control.value = name;
    control.setAttribute("aria-label", t("trackTitle") + " · " + name);
    control.title = name;
  });
  document.querySelectorAll<HTMLButtonElement>("button[data-track-actions]").forEach((control) => {
    const i = Number(control.dataset.trackActions);
    const label = trackName(i) + " · " + t("trackActions");
    control.setAttribute("aria-label", label);
    control.title = label;
  });
  document.querySelectorAll<HTMLSelectElement>("select[data-track-mode]").forEach((control) => {
    const i = Number(control.dataset.trackMode);
    const name = trackName(i);
    const mode = trackMode(i);
    for (const option of control.options) option.textContent = t(modeLabels[option.value as TrackMode]);
    control.value = mode;
    control.dataset.mode = mode;
    control.setAttribute("aria-label", name + " · " + t("trackState"));
    control.title = name + " · " + t(modeLabels[mode]);
  });
}

let lastMotionFrame = -1;

function defaultTransform(media: Media): Transform {
  const [width, height] = project.canvas ?? outputSizes[project.size];
  const fit = clamp(Math.min(width / media.width, height / media.height), .001, MAX_SCALE);
  return { x: { initial: 0, steps: [] }, y: { initial: 0, steps: [] },
    sx: { initial: fit, steps: [] }, sy: { initial: fit, steps: [] } };
}


function renderMotion() {
  const clip = selectedClip();
  const media = findMedia(clip?.mediaId);
  if (!clip || !media || el("clip-motion").hidden) return;
  lastMotionFrame = playhead;
  const inside = playhead >= clip.start && playhead < clip.start + clip.length;
  button("save-keyframe").disabled = playing || !inside;
  button("reset-motion").disabled = !clip.transform;
  el("motion-frame").textContent = inside ? timecode(playhead) : t("moveHeadIntoClip");
  const frame = clamp(playhead, clip.start, clip.start + clip.length - 1);
  const pose = morphPose(clip, frame, defaultTransform(media).sx.initial);
  input("clip-rotation").value = String(Number(normalizeRotation(pose.rotation).toFixed(4)));
  for (const side of cropSides) input("crop-" + side).value = String(Number((pose.crop[side] / 100).toFixed(2)));
  button("reset-framing").disabled = !pose.rotation && !setClipCrop(pose.crop);
  for (const axis of motionAxes) {
    const value = pose[axis] * (axis.startsWith("s") ? 100 : 1);
    input("motion-" + axis).value = String(Number(value.toFixed(4)));
  }
}

function renderInspector() {
  const clip = selectedClip();
  const media = findMedia(clip?.mediaId);
  // A selected transition replaces the clip properties in the right panel.
  const activeTransitionItem = activeTransition(clip);
  const showTransition = Boolean(activeTransitionItem);
  el("transition-props").hidden = !showTransition;
  if (clip && activeTransitionItem) {
    const prior = activeTransitionItem.edge === "in" && visualClip(priorClip(clip)) ? priorClip(clip) : undefined;
    el("transition-props").querySelector("h3")!.textContent = t(activeTransitionItem.edge === "out" ? "transitionOutSettings" : "transitionSettings");
    el("transition-between").textContent = activeTransitionItem.edge === "out"
      ? (media?.name ?? "") + " → " + t("clipTail")
      : prior ? (findMedia(prior.mediaId)?.name ?? "—") + " → " + (media?.name ?? "") : t("clipHead") + " → " + (media?.name ?? "");
    const kind = select("clip-transition-kind");
    kind.replaceChildren(...transitionKinds.filter((name) => name !== "random").map((name) => new Option(t(("transition_" + name) as Key), name)));
    kind.value = activeTransitionItem.transition.kind;
    const options = transitionInfo(activeTransitionItem.transition.kind)?.options ?? [];
    const option = select("clip-transition-option");
    option.replaceChildren(...options.map((name) => new Option(t(("transitionOption_" + name) as Key), name)));
    option.value = transitionOption(activeTransitionItem.transition.kind, activeTransitionItem.transition.option) ?? "";
    option.parentElement!.hidden = !options.length;
    const span = input("clip-transition-length");
    span.max = String(Math.min(clip.length, MAX_TRANSITION) / FPS);
    span.value = String(Number((activeTransitionItem.transition.frames / FPS).toFixed(3)));
  }
  el("morph-props").hidden = !clip?.morph || showTransition;
  if (clip?.morph && !showTransition) {
    const { morph } = clip;
    const length = input("morph-length");
    length.min = String(Math.max(1, morph.keys[morph.keys.length - 1]?.frame ?? 0) / FPS);
    length.max = String(Math.max(morph.frames, clip.length - morph.start) / FPS);
    length.value = String(Number((morph.frames / FPS).toFixed(3)));
    const points = select("morph-points");
    points.replaceChildren(new Option("—", ""), ...morph.keys.map(key =>
      new Option(timecode(clip.start + morph.start + key.frame), String(key.frame))));
    points.value = morphSelection?.id === clip.id ? String(morphSelection.key ?? "") : "";
    points.disabled = !morph.keys.length;
    button("morph-remove-point").disabled = points.value === "";
  }
  el("properties").hidden = !clip || !media || showTransition;
  el("selection-empty").hidden = Boolean(clip && media);
  const visual = visualClip(clip);
  button("reset-transform").hidden = !visual;
  button("reset-transform").disabled = busy || !hasTransform(clip);
  button("detach-audio").hidden = !canDetachAudio(clip);
  button("save-personal").hidden = !media || media.missing || media.kind === "cursor";
  el("clip-motion").hidden = el("clip-framing").hidden = !visual;
  el("clip-transition").hidden = !visual || (!clip?.transition && !clip?.transitionOut);
  if (!clip || !media) return;
  if (visual) {
    for (const key of fadeKeys) {
      const control = input("clip-" + key);
      control.max = String((clip.length - 1) / FPS);
      control.value = String(Math.floor(fadeFrames(clip, key) * 1000 / FPS) / 1000);
      control.disabled = clip.length < 2;
    }
    const transform = clip.transform;
    const times = transform ? [0, ...motionAxes.flatMap(axis => transform[axis].steps.map(step => step.end))] : [];
    const frames = [...new Set(times.map(time => clip.start + Math.round((time - (clip.transformOffset ?? 0)) * FPS)))]
      .filter(frame => frame >= clip.start && frame < clip.start + clip.length).sort((a, b) => a - b);
    const keys = select("motion-keyframes");
    keys.replaceChildren(new Option(t("jumpKeyframe"), ""), ...frames.map(frame => new Option(timecode(frame), String(frame))));
    keys.setAttribute("aria-label", t("jumpKeyframe"));
    keys.disabled = frames.length === 0;
    renderMotion();
  }
  const graphic = media.graphic;
  el("clip-graphic").hidden = !graphic;
  if (graphic) {
    input("graphic-color").value = graphic.color;
    el("graphic-text-fields").hidden = !isTextKind(graphic.kind);
    if (graphic.kind === "text" || graphic.kind === "callout") {
      if (document.activeElement !== el("graphic-text")) el<HTMLTextAreaElement>("graphic-text").value = graphic.text;
      const font = input("graphic-font");
      font.min = graphic.layout ? "1" : "18";
      font.max = graphic.layout ? "512" : "108";
      font.value = String(graphic.fontSize);
      select("graphic-align").value = graphic.align;
    }
  }
  button("open-transition").hidden = !clip.transition;
  button("open-transition-out").hidden = !clip.transitionOut;
  el("clip-name").textContent = media.name;
  el("clip-kind").textContent = t(clipKind(clip, media));
  el("clip-size").textContent = clipKind(clip, media) !== "audio" && media.width && media.height ? media.width + " × " + media.height : timecode(media.frames);
  const trackSelect = select("clip-track");
  trackSelect.replaceChildren(...rows.map((_, i) => new Option(trackName(i), String(i))));
  trackSelect.value = String(clip.track);
  for (const [name, frames] of [["clip-start", clip.start], ["clip-in", clip.sourceIn], ["clip-length", clip.length]] as const) {
    input(name).value = Number((frames / FPS).toFixed(3)).toString();
  }
  input("clip-in").disabled = isStill(media.kind);
  el("clip-speed-field").hidden = !speedable(media);
  input("clip-speed").value = String(clipSpeed(clip));
  const maskable = visualClip(clip) && !(media.graphic && isRegionKind(media.graphic.kind));
  el("clip-mask").hidden = !maskable;
  select("clip-mask-mode").value = clip.mask ?? "";
  el("clip-cursor-fx").hidden = media.kind !== "cursor";
  input("cursor-highlight").checked = Boolean(clip.cursorFx?.highlight);
  input("cursor-click").checked = Boolean(clip.cursorFx?.click);
  input("cursor-hidden").checked = Boolean(clip.cursorFx?.hidden);
  input("cursor-smooth").checked = Boolean(clip.cursorFx?.smooth);
  input("cursor-scale").value = String(clip.cursorFx?.scale ?? 1);
  el("clip-audio").hidden = !clipAudio(clip, media);
  for (const key of ["fadeIn", "fadeOut"] as const) {
    const control = input("audio-" + key);
    control.max = String((clip.length - 1) / FPS);
    control.value = String(Math.floor((clip.audioEffects?.[key] ?? 0) * 1000 / FPS) / 1000);
    control.disabled = clip.length < 2;
  }
  input("audio-denoise").checked = Boolean(clip.audioEffects?.denoise);
  input("clip-volume").value = String(clip.volume);
  el("clip-volume-value").textContent = clip.volume + "%";
}

function updateControls() {
  for (const id of ["new", "open", "save", "import", "import-empty", "remove-unused", "project-options", "engine", "capture-identify", "personal-import", "save-personal"]) button(id).disabled = busy;
  for (const shape of document.querySelectorAll<HTMLButtonElement>("[data-shape]")) shape.disabled = busy;
  button("record").disabled = recordStopping || (busy && !recordStarted);
  button("record-pause").disabled = recordStopping || recordPausePending;
  button("record-toggle").disabled = busy || !recordingTarget();
  button("record-change-folder").disabled = busy;
  button("record-default-folder").disabled = busy || recordingLocation?.custom === false;
  button("record-open-folder").disabled = button("record-open-folder-setup").disabled = busy;
  button("capture-preview").disabled = busy || !selectedDisplay();
  select("capture-mode").disabled = busy;
  select("capture-window").disabled = busy;
  select("capture-monitor").disabled = busy;
  for (const field of regionFields) input("capture-" + field).disabled = busy;
  button("export").disabled = busy || !project.clips.length;
  button("zoom-fit").disabled = !project.clips.length;
  button("save-frame").disabled = busy || Boolean(sourcePreview) || !project.clips.length;
  button("save-frame").title = t("saveFrame");
  button("zoom-fit").title = t("zoomFit");
  button("zoom-out").title = t("zoomOut");
  button("zoom-out").setAttribute("aria-label", t("zoomOut"));
  button("zoom-in").title = t("zoomIn");
  button("zoom-in").setAttribute("aria-label", t("zoomIn"));
  for (const [id, key] of [["canvas-zoom-out", "canvasZoomOut"], ["canvas-zoom-in", "canvasZoomIn"], ["canvas-zoom-fit", "canvasZoomFit"], ["canvas-grid-toggle", "canvasGridToggle"], ["canvas-pan", "panModeHelp"]] as const) {
    button(id).title = t(key);
    button(id).setAttribute("aria-label", t(key));
  }
  select("canvas-grid-size").title = t("canvasGridSize");
  select("canvas-grid-size").setAttribute("aria-label", t("canvasGridSize"));
  el("canvas-align").setAttribute("aria-label", t("alignToolbar"));
  const alignLabels: Record<AlignAction, keyof typeof messages.ko> = {
    left: "alignObjLeft", center: "alignObjCenter", right: "alignObjRight",
    top: "alignObjTop", middle: "alignObjMiddle", bottom: "alignObjBottom",
    "distribute-h": "distributeH", "distribute-v": "distributeV",
  };
  for (const btn of el("canvas-align").querySelectorAll<HTMLButtonElement>("button[data-align]")) {
    const label = t(alignLabels[btn.dataset.align as AlignAction]);
    btn.title = label;
    btn.setAttribute("aria-label", label);
  }
  el("editor-split").title = t("resizeTimeline");
  el("editor-split").setAttribute("aria-label", t("resizeTimeline"));
  updateZoomButtons();
  input("zoom").setAttribute("aria-label", t("zoom"));
  button("delete").disabled = !selectedClip();
  const clip = selectedClip();
  button("reset-transform").disabled = busy || !hasTransform(clip);
  button("split").disabled = !clip || playhead <= clip.start || playhead >= clip.start + clip.length;
  button("undo").disabled = !past.length;
  button("redo").disabled = !future.length;
  button("save-keyframe").disabled = playing || !clip || playhead < clip.start || playhead >= clip.start + clip.length;
  button("play").disabled = !shownDuration();
  button("play").classList.toggle("playing", playing);
  for (const [id, label] of [["first", "first"], ["clip-head", "previousClipPoint"], ["back", "back"], ["play", playing ? "pause" : "play"],
    ["forward", "forward"], ["clip-tail", "nextClipPoint"], ["last", "last"]] as [string, Key][]) {
    button(id).title = t(label);
    button(id).setAttribute("aria-label", t(label));
  }
  el("summary").textContent = project.media.length + " " + t("mediaCount") + " · " + project.clips.length + " " + t("clipCount");
}

function render() {
  syncTracks();
  input("title").value = project.title;
  input("title").placeholder = t("untitled");
  input("title").setAttribute("aria-label", t("untitled"));
  const format = select("format");
  format.querySelector('option[value="custom"]')?.remove();
  const [width, height] = project.canvas ?? outputSizes[project.size];
  if (project.canvas) format.add(new Option(width + " × " + height, "custom"));
  format.value = project.canvas ? "custom" : project.size;
  el("screen").style.setProperty("--ratio", String(width / height));
  el("monitor-heading").textContent = t(sourcePreview ? "sourceMonitor" : "program");
  // The program monitor needs no visible title; the source monitor keeps one so the mode is clear.
  el("monitor-heading").classList.toggle("sr-only", !sourcePreview);
  button("return-program").hidden = !sourcePreview;
  renderLibrary();
  if (!el("pane-personal").hidden) renderPersonalLibrary();
  renderTimeline();
  renderInspector();
  updateDirty();
  updateControls();
  updateViewer(true);
}

function commitTitle() {
  const title = input("title").value;
  if (title === project.title) return;
  remember();
  project.title = title;
  updateControls();
}

function startDrag(event: PointerEvent, item: Drag) {
  if (event.button !== 0 || busy) return;
  const source = event.currentTarget as HTMLElement;
  source.setPointerCapture(event.pointerId);
  drag = { ...item, source, pointer: event.pointerId, x: event.clientX, y: event.clientY, active: false };
}

function dropTarget(x: number, y: number) {
  const hit = document.elementFromPoint(x, y);
  if (hit?.closest("dialog")) return;
  return hit?.closest<HTMLElement>(".track[data-track], #ruler, .timeline-tools, .library") ?? undefined;
}

function highlightDrop(target?: HTMLElement) {
  document.querySelector(".drag-target")?.classList.remove("drag-target");
  target?.classList.add("drag-target");
}

function showTimelineSnap(frame?: number) {
  const guide = el("timeline-snap");
  guide.hidden = frame === undefined;
  if (frame !== undefined) guide.style.left = `clamp(0px, ${frame * scale / FPS}px - 1px, 100% - 2px)`;
}

function timelineFrame(x: number, max = LIMIT - 1) {
  return clamp(Math.round((x - el("time-grid").getBoundingClientRect().left) * FPS / scale), 0, max);
}

function timelineSnapTargets(exclude?: string | Set<string>, includeMorph = false) {
  const targets = [0, playhead];
  for (const clip of project.clips) {
    if (typeof exclude === "string" ? clip.id === exclude : exclude?.has(clip.id)) continue;
    targets.push(clip.start, clip.start + clip.length);
    if (includeMorph && clip.morph) {
      const span = morphSpan(clip);
      if (span) {
        for (const point of [span.start, span.end, ...clip.morph.keys.map(key => clip.morph!.start + key.frame)]) {
          if (point >= span.start && point <= span.end) targets.push(clip.start + point);
        }
      }
    }
  }
  return targets;
}

function snapClipStart(rawStart: number, length: number, fine: boolean, excludeClipId?: string | Set<string>) {
  const clamped = clamp(rawStart, 0, LIMIT - length);
  if (fine) return { start: clamped, snap: undefined };
  const threshold = 8 * FPS / scale;
  const targets = timelineSnapTargets(excludeClipId);
  let best: { start: number; snap: number; distance: number } | undefined;
  for (const edge of [0, length]) {
    const hit = snapOffset([rawStart + edge], targets, threshold);
    if (!hit) continue;
    const start = rawStart + hit.offset;
    const distance = Math.abs(hit.offset);
    if (start >= 0 && start <= LIMIT - length && (!best || distance < best.distance)) {
      best = { start, snap: hit.target, distance };
    }
  }
  return best ? { start: best.start, snap: best.snap } : { start: clamped, snap: undefined };
}

/** Trimmed clip for an edge drag; the edge snaps to the playhead and other clip edges unless `fine`. */
function trimDrop(item: TrimDrag, media: Media, x: number, fine: boolean) {
  const raw = (x - el("time-grid").getBoundingClientRect().left) * FPS / scale;
  const edge = (clip: Clip) => item.side === "start" ? clip.start : clip.start + clip.length;
  const hit = fine ? undefined : snapOffset([raw], timelineSnapTargets(item.clip.id), 8 * FPS / scale);
  const snapped = hit && trimClip(item.clip, media, item.side, hit.target, project.clips);
  if (snapped && edge(snapped) === hit!.target) return { clip: snapped, snap: hit!.target };
  return { clip: trimClip(item.clip, media, item.side, raw, project.clips), snap: undefined };
}

function playheadFrame(x: number, fine: boolean) {
  const frame = timelineFrame(x);
  if (fine) return frame;
  const position = (x - el("time-grid").getBoundingClientRect().left) * FPS / scale;
  const hit = snapOffset([position], timelineSnapTargets(undefined, true), 8 * FPS / scale);
  return hit ? clamp(hit.target, 0, LIMIT - 1) : frame;
}

function dropPosition(target: HTMLElement, x: number, fine = false, length = 1) {
  const track = target.dataset.track === undefined ? undefined : rowTrack(target);
  if (target.classList.contains("timeline-tools")) return { track, start: playhead, snap: undefined };
  const raw = Math.round((x - el("time-grid").getBoundingClientRect().left) * FPS / scale);
  return { track, ...snapClipStart(raw, length, fine) };
}

function clipDrop(item: ClipDrag, target: HTMLElement, x: number, fine = false) {
  const { clip, offset } = item;
  const { track } = dropPosition(target, x - offset, true);
  const raw = target.classList.contains("timeline-tools")
    ? playhead - Math.round(offset * FPS / scale)
    : Math.round((x - offset - el("time-grid").getBoundingClientRect().left) * FPS / scale);
  const exclude = item.group ? new Set(item.group.map((member) => member.id)) : clip.id;
  const { start, snap } = snapClipStart(raw, clip.length, fine || target.classList.contains("timeline-tools"), exclude);
  return { ...clip, track: track ?? clip.track, start, snap };
}

/** The dragged group shifted by the dragged clip's move, kept inside the timeline and the existing tracks. */
function groupDrop(item: ClipDrag, target: HTMLElement, x: number, fine: boolean) {
  const group = item.group!;
  const next = clipDrop(item, target, x, fine);
  const shift = Math.max(next.start - item.clip.start, -Math.min(...group.map((clip) => clip.start)));
  const tracks = group.map((clip) => clip.track);
  const lift = clamp(next.track - item.clip.track, -Math.min(...tracks), rows.length - 1 - Math.max(...tracks));
  const moved = group.map((clip) => ({ ...clip, start: clip.start + shift, track: clip.track + lift }));
  const ids = new Set(group.map((clip) => clip.id));
  const others = project.clips.filter((clip) => !ids.has(clip.id));
  const valid = moved.map((clip) => { const media = findMedia(clip.mediaId); return Boolean(media && validClip(clip, media, [...others, ...moved])); });
  return { moved, valid, snap: next.snap };
}

document.addEventListener("pointerdown", () => { suppressDragClick = false; }, true);
document.addEventListener("pointermove", (event) => {
  if (!drag || event.pointerId !== drag.pointer) return;
  const hit = dropTarget(event.clientX, event.clientY);
  const target = hit?.closest(".library") ? undefined : hit;
  if (drag.type === "media" || drag.type === "group") {
    if (!drag.active && Math.hypot(event.clientX - drag.x, event.clientY - drag.y) < 5) return;
    drag.active = true;
    const replaceClip = drag.type === "media" && !drag.media.missing ? replaceTargetClip(event.clientX, event.clientY) : undefined;
    highlightReplaceTarget(replaceClip?.id);
    highlightDrop(replaceClip ? undefined : target);
    const span = drag.type === "media" ? drag.media.frames : 1;
    showTimelineSnap(target && !replaceClip ? dropPosition(target, event.clientX, event.altKey, span).snap : undefined);
    return;
  }
  if (drag.type === "effect" || drag.type === "morph") {
    if (!drag.active && Math.hypot(event.clientX - drag.x, event.clientY - drag.y) < 5) return;
    drag.active = true;
    highlightEffectTarget(effectTarget(event.clientX, event.clientY, drag.type === "morph"));
    return;
  }
  if (drag.type === "shape") {
    if (!drag.active && Math.hypot(event.clientX - drag.x, event.clientY - drag.y) < 5) return;
    drag.active = true;
    const over = document.elementFromPoint(event.clientX, event.clientY);
    const row = over?.closest<HTMLElement>(".track[data-track]");
    highlightDrop(over?.closest<HTMLElement>("#screen") ?? row ?? undefined);
    showTimelineSnap(row ? snapClipStart(timelineFrame(event.clientX), FPS * 5, event.altKey).snap : undefined);
    return;
  }
  if (drag.type === "trim") {
    const media = findMedia(drag.clip.mediaId);
    if (!media || (!drag.active && Math.abs(event.clientX - drag.x) < 3)) return;
    drag.active = true;
    const { clip, snap } = trimDrop(drag, media, event.clientX, event.altKey);
    drag.source.style.left = clip.start * scale / FPS + "px";
    drag.source.style.width = Math.max(2, clip.length * scale / FPS - 1) + "px";
    showTimelineSnap(snap);
    return;
  }
  if (drag.type === "transition") {
    if (!drag.active && Math.hypot(event.clientX - drag.x, event.clientY - drag.y) < 5) return;
    drag.active = true;
    showTransitionMarker(transitionTarget(event.clientX, event.clientY));
    return;
  }
  if (!target) {
    drag.preview?.remove();
    drag.source.classList.remove("drag-source");
    highlightReplaceTarget();
    showTimelineSnap();
    return;
  }
  if (drag.group) {
    const current = drag, group = drag.group;
    const { moved, valid, snap } = groupDrop(current, target, event.clientX, event.altKey);
    if (!drag.active && moved.every((clip, i) => clip.start === group[i].start && clip.track === group[i].track)) return;
    current.active = true;
    showTimelineSnap(snap);
    const previews = current.previews ??= moved.map((clip) => {
      const source = document.querySelector<HTMLElement>(`.clip[data-clip="${clip.id}"]`)!;
      source.classList.add("drag-source");
      const preview = source.cloneNode(true) as HTMLElement;
      preview.removeAttribute("data-clip");
      preview.setAttribute("aria-hidden", "true");
      preview.inert = true;
      preview.classList.remove("drag-source");
      preview.classList.add("drag-preview");
      return preview;
    });
    moved.forEach((clip, i) => {
      const preview = previews[i];
      preview.style.left = clip.start * scale / FPS + "px";
      preview.toggleAttribute("data-invalid", !valid[i]);
      if (preview.parentElement !== rows[clip.track]) rows[clip.track].append(preview);
    });
    return;
  }
  const next = clipDrop(drag, target, event.clientX, event.altKey);
  if (!drag.active && next.start === drag.clip.start && next.track === drag.clip.track) return;
  drag.active = true;
  showTimelineSnap(next.snap);
  if (!drag.preview) {
    drag.preview = drag.source.cloneNode(true) as HTMLElement;
    drag.preview.removeAttribute("data-clip");
    drag.preview.setAttribute("aria-hidden", "true");
    drag.preview.inert = true;
    drag.preview.classList.add("drag-preview");
  }
  const media = findMedia(next.mediaId);
  const replaceClip = replaceTargetClip(event.clientX, event.clientY, drag.clip.id);
  highlightReplaceTarget(replaceClip?.id);
  drag.source.classList.add("drag-source");
  drag.preview.style.left = next.start * scale / FPS + "px";
  drag.preview.toggleAttribute("data-replace", Boolean(replaceClip));
  drag.preview.toggleAttribute("data-invalid", !replaceClip && (!media || !validClip(next, media, project.clips)));
  if (drag.preview.parentElement !== rows[next.track]) rows[next.track].append(drag.preview);
});
document.addEventListener("pointerup", (event) => {
  if (!drag || event.pointerId !== drag.pointer) return;
  const item = drag;
  cancelDrag();
  if (!item.active) return;
  suppressDragClick = true;
  if (item.type === "effect" || item.type === "morph") {
    const id = effectTarget(event.clientX, event.clientY, item.type === "morph")?.dataset.clip;
    const target = project.clips.find(clip => clip.id === id);
    if (item.type === "morph") addMorph(target, timelineFrame(event.clientX));
    else if (target) applyEffect(target, item.effect);
    return;
  }
  if (item.type === "shape") {
    const over = document.elementFromPoint(event.clientX, event.clientY);
    const row = over?.closest<HTMLElement>(".track[data-track]");
    if (over?.closest("#screen")) insertShape(item.kind, playhead, 0, monitorPoint(event));
    else if (row) insertShape(item.kind, snapClipStart(timelineFrame(event.clientX), FPS * 5, event.altKey).start, rowTrack(row));
    return;
  }
  if (item.type === "trim") {
    const media = findMedia(item.clip.mediaId);
    if (!media) return;
    const { start, length, sourceIn, transformOffset, morph, transition, transitionOut, audioEffects } = trimDrop(item, media, event.clientX, event.altKey).clip;
    selection = item.clip.id;
    editClip({ start, length, sourceIn, transformOffset, morph, transition, transitionOut, audioEffects });
    if (selectedClip()) showProgram();
    return;
  }
  if (item.type === "transition") {
    const target = transitionTarget(event.clientX, event.clientY);
    if (target) setTransition(target.clip, item.kind, target.edge);
    else status(t("transitionHint"));
    return;
  }
  const hit = dropTarget(event.clientX, event.clientY);
  if (!hit || hit.closest(".library")) return;
  if (item.type === "media") {
    if (!item.media.missing) {
      const replaceClip = replaceTargetClip(event.clientX, event.clientY);
      if (replaceClip) {
        openReplaceMenu({ targetId: replaceClip.id, media: item.media }, event.clientX, event.clientY);
        return;
      }
      if (!addMedia([item.media], dropPosition(hit, event.clientX, event.altKey, item.media.frames), false)) status(t("invalid"), true);
    }
  } else if (item.type === "group") {
    if (!addMedia(groupMembers(item.id), dropPosition(hit, event.clientX, event.altKey))) status(t("invalid"), true);
  } else if (item.group) {
    const { moved, valid } = groupDrop(item, hit, event.clientX, event.altKey);
    if (!valid.every(Boolean)) { status(t("invalid"), true); return; }
    remember();
    for (const clip of moved) Object.assign(project.clips.find((entry) => entry.id === clip.id)!, { start: clip.start, track: clip.track });
    afterEdit();
  } else {
    const replaceClip = replaceTargetClip(event.clientX, event.clientY, item.clip.id);
    if (replaceClip) {
      const media = findMedia(item.clip.mediaId);
      if (media && !media.missing) {
        openReplaceMenu({ targetId: replaceClip.id, media, clip: item.clip }, event.clientX, event.clientY);
        return;
      }
    }
    const { start, track } = clipDrop(item, hit, event.clientX, event.altKey);
    selection = item.clip.id;
    editClip({ start, track });
    if (selectedClip()) showProgram();
  }
});
function effectTarget(x: number, y: number, morph = false) {
  const hit = document.elementFromPoint(x, y);
  const block = hit?.closest("dialog") ? undefined : hit?.closest<HTMLElement>(".clip[data-clip]") ?? undefined;
  if (morph && !visualClip(project.clips.find(clip => clip.id === block?.dataset.clip))) return;
  return block;
}

function highlightEffectTarget(target?: HTMLElement) {
  document.querySelector(".effect-target")?.classList.remove("effect-target");
  target?.classList.add("effect-target");
}

// Default fades last one second, shortened to fit the clip.
function applyEffect(clip: Clip, effect: EffectKind) {
  const media = findMedia(clip.mediaId);
  if (effect === "layerMask") {
    if (!visualClip(clip) || (media?.graphic && isRegionKind(media.graphic.kind))) { status(t("effectNeedsVisual"), true); return; }
    selection = clip.id;
    editClip({ mask: clip.mask ?? "alpha" });
    render();
    status(t("effectApplied"));
    return;
  }
  if (effect === "cursorHighlight" || effect === "cursorClick") {
    if (media?.kind !== "cursor") { status(t("effectNeedsCursor"), true); return; }
    setCursorFx(clip, effect === "cursorHighlight" ? { highlight: true } : { click: true });
    status(t("effectApplied"));
    return;
  }
  if (!media || !clipAudio(clip, media)) { status(t("effectNeedsAudio"), true); return; }
  const fx = { ...clip.audioEffects, ...(effect === "denoise" ? { denoise: true } : { [effect]: Math.min(FPS, clip.length - 1) }) };
  const audioEffects = cleanAudioEffects(fx, clip.length);
  if (effect !== "denoise" && !audioEffects?.[effect]) { status(t("invalid"), true); return; }
  selection = clip.id;
  editClip({ audioEffects });
  render();
  status(t("effectApplied") + (effect === "denoise" ? " " + t("denoiseExport") : ""));
}

const visualClip = (clip?: Clip) => {
  const media = findMedia(clip?.mediaId);
  return Boolean(clip && media && clipKind(clip, media) !== "audio" && media.kind !== "cursor");
};

function canDetachAudio(clip?: Clip): clip is Clip {
  const media = findMedia(clip?.mediaId);
  return Boolean(clip && !clip.stream && media?.kind === "video" && media.audio);
}

function detachAudio(clip?: Clip) {
  if (busy || !canDetachAudio(clip)) return;
  if (project.clips.length >= 2000) { status(t("invalid"), true); return; }
  remember();
  const track = clip.track + 1;
  insertTrackSlots(track, [trackMode(clip.track)]);
  for (const other of project.clips) if (other.track >= track) other.track++;
  project.clips.push({ id: clipId(), mediaId: clip.mediaId, track, start: clip.start,
    sourceIn: clip.sourceIn, length: clip.length, volume: clip.volume, audioEffects: clip.audioEffects, stream: "audio", ...(clip.speed ? { speed: clip.speed } : {}) });
  clip.stream = "video";
  clip.audioEffects = undefined;
  clip.volume = 100;
  selection = clip.id;
  transitionFor = undefined;
  showProgram();
  status(t("detachedAudio"));
}
function addMorph(clip: Clip | undefined, frame: number) {
  if (!clip || !visualClip(clip) || clip.length < 2) { status(t("morphHint")); return; }
  selection = clip.id;
  morphSelection = { id: clip.id };
  transitionFor = undefined;
  if (!clip.morph) {
    const start = clamp(frame - clip.start, 0, clip.length - 2);
    editClip({ morph: { start, frames: Math.min(DEFAULT_MORPH, clip.length - start), keys: [] } });
  }
  showProgram();
}

const priorClip = (clip: Clip) => project.clips.find((other) => other.track === clip.track && other.start + other.length === clip.start);
const nextClip = (clip: Clip) => project.clips.find((other) => other.track === clip.track && other.start === clip.start + clip.length);

function activeTransition(clip?: Clip) {
  if (!clip || !transitionFor || transitionFor.id !== clip.id) return;
  const item = transitionFor.edge === "out" ? clip.transitionOut : clip.transition;
  return item ? { edge: transitionFor.edge, transition: item } : undefined;
}

type TransitionEdge = "cut" | "start" | "end";

/** Finds whether a dragged transition drops across a connected cut or onto the front or back of a single visual clip. */
function transitionTarget(x: number, y: number) {
  const row = document.elementFromPoint(x, y)?.closest<HTMLElement>(".track[data-track]");
  if (!row) return;
  const leftOrigin = el("time-grid").getBoundingClientRect().left;
  let best: { clip: Clip; row: HTMLElement; edge: TransitionEdge; distance: number } | undefined;
  for (const clip of project.clips) {
    if (clip.track !== rowTrack(row) || !visualClip(clip)) continue;
    const startX = leftOrigin + clip.start * scale / FPS;
    const endX = leftOrigin + (clip.start + clip.length) * scale / FPS;
    if (x < startX - 18 || x > endX + 18) continue;
    const distance = x < startX ? startX - x : x > endX ? x - endX : 0;
    const front = x < (startX + endX) / 2;
    const prior = visualClip(priorClip(clip)) ? priorClip(clip) : undefined;
    const next = visualClip(nextClip(clip)) ? nextClip(clip) : undefined;
    const candidate = front
      ? { clip, row, edge: (prior ? "cut" : "start") as TransitionEdge, distance }
      : next
        ? { clip: next, row, edge: "cut" as const, distance }
        : { clip, row, edge: "end" as const, distance };
    if (!best || candidate.distance < best.distance) best = candidate;
  }
  return best;
}

const transitionMarker = element("div", "transition-marker");
function showTransitionMarker(target?: { clip: Clip; row: HTMLElement; edge: TransitionEdge }) {
  if (!target) { transitionMarker.remove(); return; }
  const frame = target.edge === "end" ? target.clip.start + target.clip.length : target.clip.start;
  transitionMarker.dataset.edge = target.edge;
  transitionMarker.style.left = frame * scale / FPS + "px";
  if (transitionMarker.parentElement !== target.row) target.row.append(transitionMarker);
}

// Recommended lengths (s): quick moves feel slow when long, fades through black need time for the dark beat.
const recommendedFrames = (kind: TransitionKind, clip: Clip) =>
  Math.max(1, Math.min(Math.round((transitionInfo(kind)?.seconds ?? 1) * FPS), clip.length, MAX_TRANSITION));
/** Kind name, followed by the effect option when the kind has several. */
const transitionLabel = (transition: Transition) => {
  const option = transitionOption(transition.kind, transition.option);
  const name = t(("transition_" + transition.kind) as Key);
  return option && (transitionInfo(transition.kind)?.options.length ?? 0) > 1 ? `${name} (${t(("transitionOption_" + option) as Key)})` : name;
};
const secondsText = (frames: number) => Number((frames / FPS).toFixed(2)) + t("secondsShort");

function setTransition(clip: Clip, chosen: TransitionKind, edge: TransitionEdge) {
  const { kind, option } = chosen === "random" ? randomTransition() : { kind: chosen, option: undefined };
  const slot: "in" | "out" = edge === "end" ? "out" : "in";
  selection = clip.id;
  transitionFor = { id: clip.id, edge: slot };
  morphSelection = undefined;
  const frames = recommendedFrames(kind, clip);
  const transition: Transition = option ? { kind, frames, option } : { kind, frames };
  editClip(slot === "out" ? { transitionOut: transition } : { transition });
  render();
  status(t("transitionApplied").replace("{name}", transitionLabel(transition)).replace("{length}", secondsText(frames)));
}

function cancelDrag() {
  if (drag?.type === "trim") {
    drag.source.style.left = drag.clip.start * scale / FPS + "px";
    drag.source.style.width = Math.max(2, drag.clip.length * scale / FPS - 1) + "px";
  }
  if (drag?.type === "clip") {
    drag.preview?.remove();
    drag.previews?.forEach((preview) => preview.remove());
    drag.source.classList.remove("drag-source");
    document.querySelectorAll(".clip.drag-source").forEach((block) => block.classList.remove("drag-source"));
  }
  drag = undefined;
  highlightDrop();
  highlightEffectTarget();
  highlightReplaceTarget();
  showTransitionMarker();
  showTimelineSnap();
}

type PendingReplace = { targetId: string; media: Media; clip?: Clip };
let pendingReplace: PendingReplace | undefined;

function replaceTargetClip(x: number, y: number, excludeId?: string): Clip | undefined {
  for (const node of document.elementsFromPoint(x, y)) {
    if (!(node instanceof HTMLElement)) continue;
    if (node.closest("dialog")) return;
    if (node.classList.contains("drag-preview")) continue;
    const block = node.closest<HTMLElement>(".track .clip[data-clip]");
    if (!block) continue;
    const id = block.dataset.clip;
    if (!id || id === excludeId) continue;
    return project.clips.find((clip) => clip.id === id);
  }
}

function highlightReplaceTarget(clipId?: string) {
  document.querySelectorAll(".clip.replace-target").forEach((node) => node.classList.remove("replace-target"));
  if (clipId) document.querySelector<HTMLElement>(`.track .clip[data-clip="${clipId}"]`)?.classList.add("replace-target");
}

function closeReplaceMenu() {
  if (!pendingReplace) return;
  pendingReplace = undefined;
  el("replace-menu").hidden = true;
  highlightReplaceTarget();
}

function openReplaceMenu(pending: PendingReplace, x: number, y: number) {
  closeReplaceMenu();
  pendingReplace = pending;
  highlightReplaceTarget(pending.targetId);
  const menu = el("replace-menu");
  menu.hidden = false;
  const left = clamp(x + 8, 8, Math.max(8, window.innerWidth - menu.offsetWidth - 8));
  const top = clamp(y + 8, 8, Math.max(8, window.innerHeight - menu.offsetHeight - 8));
  menu.style.left = left + "px";
  menu.style.top = top + "px";
  menu.querySelector<HTMLButtonElement>("button[data-replace-mode]")?.focus();
}

function applyReplace(mode: ReplaceMode) {
  const pending = pendingReplace;
  closeReplaceMenu();
  if (!pending || busy) return;
  const keepEffects = input("replace-keep-fx").checked;
  const result = replaceClipInTimeline(project.clips, pending.targetId, { media: pending.media, clip: pending.clip }, mode, keepEffects);
  if (!result) { status(t("invalid"), true); return; }
  remember();
  if (!findMedia(pending.media.id)) project.media.push(pending.media);
  project.clips = result.clips;
  multi = new Set([result.replacedId]);
  selection = result.replacedId;
  afterEdit();
  showProgram();
  status(t("clipReplaced"));
}

el("replace-menu").addEventListener("pointerdown", (event) => event.stopPropagation());
for (const btn of el("replace-menu").querySelectorAll<HTMLButtonElement>("button[data-replace-mode]")) {
  btn.onclick = () => applyReplace(btn.dataset.replaceMode as ReplaceMode);
}
document.addEventListener("pointerdown", (event) => {
  if (pendingReplace && !(event.target as HTMLElement).closest("#replace-menu")) closeReplaceMenu();
});
document.addEventListener("keydown", (event) => {
  if (!pendingReplace) return;
  if (event.key === "Escape") { event.preventDefault(); closeReplaceMenu(); return; }
  if (event.key === "1") { event.preventDefault(); applyReplace("start"); return; }
  if (event.key === "2") { event.preventDefault(); applyReplace("end"); return; }
  if (event.key === "3") { event.preventDefault(); applyReplace("ripple"); return; }
});
window.addEventListener("blur", cancelDrag);
document.addEventListener("pointercancel", (event) => {
  if (event.pointerId === drag?.pointer) cancelDrag();
});
document.addEventListener("click", (event) => {
  if (!suppressDragClick || event.detail === 0) return;
  suppressDragClick = false;
  event.stopImmediatePropagation();
  event.preventDefault();
}, true);
document.addEventListener("dragstart", (event) => event.preventDefault());

void listen<{ id?: number; x?: number; y?: number }>("capstudio://media-drop", ({ payload }) => {
  const { x, y, id } = payload;
  const hit = x === undefined || y === undefined || busy || document.querySelector("dialog[open]")
    ? undefined : dropTarget(x, y);
  highlightDrop(id === undefined ? hit : undefined);
  if (id !== undefined && hit && x !== undefined) {
    if (hit.closest(".library") && !el("pane-personal").hidden) void importPersonal(id);
    else void importMedia({ id, target: hit.closest(".library") ? undefined : dropPosition(hit, x) });
  }
}).catch(() => undefined);

function clearPlayer(player: HTMLMediaElement) {
  player.pause();
  if (player.hasAttribute("src")) {
    player.removeAttribute("src");
    player.load();
  }
}

function playMedia(player: HTMLMediaElement, media: Media, position: number, volume: number, force: boolean, paused = false, rate = 1) {
  const href = url(media.path);
  if (player.playbackRate !== rate) player.playbackRate = rate;
  if (player.getAttribute("src") !== href) {
    player.src = href;
    player.load();
  }
  player.volume = clamp(volume * monitorVolume, 0, 1);
  if (player.readyState >= 1) {
    const target = clamp(position, 0, Number.isFinite(player.duration) ? Math.max(0, player.duration - 0.017) : position);
    if (Math.abs(player.currentTime - target) > (force ? 0.014 : 0.19)) player.currentTime = target;
  }
  if (playing && cutWaitStarted === undefined && !paused && player.paused && player.readyState >= 2) void player.play().catch(() => undefined);
  if ((!playing || paused) && !player.paused) player.pause();
}

type CanvasItem = { clip: Clip; pose: Pose; crop: Clip["crop"]; frame: number; image?: HTMLImageElement; padded: boolean };
const canvasItems: (CanvasItem | undefined)[] = [];
const canvasCorners = { nw: ["left", "top", "right", "bottom"], ne: ["right", "top", "left", "bottom"],
  sw: ["left", "bottom", "right", "top"], se: ["right", "bottom", "left", "top"] } as const;
type CanvasGrip = keyof typeof canvasCorners | CropSide | "move" | "rotate" | "tail";
let cropMode: string | undefined;
let canvasDrag: {
  item: CanvasItem; bounds: Bounds; point: Point; pointer: number; grip: CanvasGrip; change?: Partial<Clip>; tail?: [number, number];
} | undefined;

function canvasSize() { return project.canvas ?? outputSizes[project.size]; }

function originalPose(media: Media): MorphPose {
  const fit = defaultTransform(media).sx.initial;
  return { x: 0, y: 0, sx: fit, sy: fit, rotation: 0, crop: emptyCrop };
}

function poseDiffers(a: MorphPose, b: MorphPose) {
  return motionAxes.some(axis => Math.abs(a[axis] - b[axis]) > 1e-9) ||
    Math.abs(normalizeRotation(a.rotation - b.rotation)) >= 1e-9 ||
    cropSides.some(side => Math.abs(a.crop[side] - b.crop[side]) > 1e-9);
}

function morphChange(clip: Clip, offset: number, before: MorphPose, values: Partial<MorphPose>): Partial<Clip> | undefined {
  const morph = clip.morph!;
  const pose = { ...before, ...values };
  const keys = morph.keys;
  if (keys.length >= MAX_KEYFRAMES && !keys.some(key => key.frame === offset)) {
    status(t("keyframeLimit"), true);
    return;
  }
  if (!poseDiffers(pose, before)) return;
  const left = Math.round(pose.crop.left);
  const top = Math.round(pose.crop.top);
  return { morph: withMorphKey(morph, offset, { x: pose.x, y: pose.y,
    sx: clamp(pose.sx, .001, MAX_SCALE), sy: clamp(pose.sy, .001, MAX_SCALE), rotation: normalizeRotation(pose.rotation),
    crop: { left, top, right: Math.min(9900 - left, Math.round(pose.crop.right)),
      bottom: Math.min(9900 - top, Math.round(pose.crop.bottom)) } }) };
}

function editFraming(change: Pick<Clip, "rotation" | "crop">) {
  const clip = selectedClip();
  const media = findMedia(clip?.mediaId);
  if (!clip || !media || !visualClip(clip)) return;
  const offset = morphOffset(clip, playhead);
  if (offset === undefined || sourcePreview || playing) { editClip(change); return; }
  const pose = morphPose(clip, playhead, defaultTransform(media).sx.initial);
  const draft = morphChange(clip, offset, pose, {
    ...("rotation" in change ? { rotation: change.rotation ?? 0 } : {}),
    ...("crop" in change ? { crop: change.crop ?? emptyCrop } : {}),
  });
  if (draft) editClip(draft);
}

function monitorPoint(event: PointerEvent): Point {
  const rect = el("screen").getBoundingClientRect();
  const [width, height] = canvasSize();
  return { x: ((event.clientX - rect.left) / rect.width - .5) * width,
    y: ((event.clientY - rect.top) / rect.height - .5) * height };
}

function selectedCanvasItem() { return canvasItems.find((item) => item?.clip.id === selection); }
function selectedCanvasItems() {
  const ids = selectedIds();
  return canvasItems.filter((item): item is CanvasItem => Boolean(item && ids.has(item.clip.id)));
}

function canvasBounds(item: CanvasItem): Bounds {
  return intersect(cropBounds(item.crop), objectAlpha(item.image)?.bounds ?? fullBounds);
}

function hitCanvas(point: Point) {
  return canvasItems.find((item) => {
    if (!item) return false;
    const local = sourcePoint(item.pose, point);
    if (!contains(cropBounds(item.crop), local)) return item.padded;
    const alpha = objectAlpha(item.image);
    if (!alpha) return true;
    return alpha.data[Math.floor(local.y * alpha.height) * alpha.width + Math.floor(local.x * alpha.width)] > 0;
  });
}

function refreshCanvasSelection() {
  const item = !playing && !sourcePreview ? selectedCanvasItem() : undefined;
  const selectedItems = !playing && !sourcePreview ? selectedCanvasItems() : [];
  const alignBar = el("canvas-align");
  alignBar.hidden = selectedItems.length < 2;
  for (const btn of alignBar.querySelectorAll<HTMLButtonElement>("button[data-align]")) {
    const action = btn.dataset.align as AlignAction;
    btn.disabled = busy || ((action === "distribute-h" || action === "distribute-v") && selectedItems.length < 3);
  }
  const subframes = el("canvas-subframes");
  const frame = el("canvas-frame");
  const rotate = el("canvas-rotate");
  const tail = el("canvas-tail");
  tail.hidden = true;
  const crop = button("canvas-crop");
  crop.hidden = !item;
  crop.disabled = busy;
  const reset = button("canvas-reset");
  reset.hidden = !item;
  reset.disabled = busy || !hasTransform(item?.clip);
  reset.title = t("resetTransform");
  const cropping = Boolean(item && cropMode === item.clip.id);
  crop.setAttribute("aria-pressed", String(cropping));
  frame.hidden = rotate.hidden = true;
  const [width, height] = canvasSize();
  const position = (point: Point) => ({ left: 50 + 100 * point.x / width + "%", top: 50 + 100 * point.y / height + "%" });
  const extraFrames: HTMLElement[] = [];
  for (const other of selectedItems) {
    if (other.clip.id === item?.clip.id) continue;
    const otherBox = canvasBounds(other);
    if (otherBox.right <= otherBox.left || otherBox.bottom <= otherBox.top) continue;
    const otherCenter = canvasPoint(other.pose, { x: (otherBox.left + otherBox.right) / 2, y: (otherBox.top + otherBox.bottom) / 2 });
    const node = document.createElement("div");
    node.className = "canvas-subframe";
    Object.assign(node.style, position(otherCenter), {
      width: 100 * (otherBox.right - otherBox.left) * other.pose.width * other.pose.sx / width + "%",
      height: 100 * (otherBox.bottom - otherBox.top) * other.pose.height * other.pose.sy / height + "%",
      transform: cssTransform(other.pose),
    });
    extraFrames.push(node);
  }
  subframes.replaceChildren(...extraFrames);
  if (!item) return;
  const { pose } = item;
  const box = canvasBounds(item);
  if (box.right <= box.left || box.bottom <= box.top) return;
  const center = canvasPoint(pose, { x: (box.left + box.right) / 2, y: (box.top + box.bottom) / 2 });
  Object.assign(frame.style, position(center), {
    width: 100 * (box.right - box.left) * pose.width * pose.sx / width + "%",
    height: 100 * (box.bottom - box.top) * pose.height * pose.sy / height + "%",
    transform: cssTransform(pose),
  });
  frame.toggleAttribute("data-crop", cropping);
  frame.hidden = false;
  if (cropping) return;
  const edge = canvasPoint(pose, { x: (box.left + box.right) / 2, y: box.top });
  const screenRect = el("screen").getBoundingClientRect();
  if (!screenRect.width || !screenRect.height) return;
  const unit = width / screenRect.width;
  const length = Math.hypot(edge.x - center.x, edge.y - center.y);
  const offset = 26 * unit / length;
  const dx = (edge.x - center.x) * offset;
  const dy = (edge.y - center.y) * offset;
  const margin = 12 * unit;
  const maxX = Math.max(0, width / 2 - margin);
  const maxY = Math.max(0, height / 2 - margin);
  const inside = Math.abs(edge.x + dx) <= maxX && Math.abs(edge.y + dy) <= maxY;
  Object.assign(rotate.style, position({ x: clamp(edge.x + (inside ? dx : -dx), -maxX, maxX),
    y: clamp(edge.y + (inside ? dy : -dy), -maxY, maxY) }));
  rotate.hidden = false;
  const itemMedia = findMedia(item.clip.mediaId);
  if (itemMedia?.graphic?.kind === "callout" && !itemMedia.graphic.layout) {
    const [tx, ty] = canvasDrag?.grip === "tail" && canvasDrag.tail ? canvasDrag.tail : calloutTail(itemMedia.graphic);
    const tailPoint = canvasPoint(pose, { x: tx / graphicWidth, y: ty / graphicHeight });
    Object.assign(tail.style, position(tailPoint));
    tail.hidden = false;
  }
}

function canvasTransform(item: CanvasItem, values: Partial<Pick<Pose, "x" | "y" | "sx" | "sy">>) {
  const { clip, pose } = item;
  const offset = morphOffset(clip, item.frame);
  if (offset !== undefined) return morphChange(clip, offset, { ...pose, crop: item.crop ?? emptyCrop }, values);
  const transform: Transform = clip.transform ? { ...clip.transform } :
    { x: { initial: pose.x, steps: [] }, y: { initial: pose.y, steps: [] },
      sx: { initial: pose.sx, steps: [] }, sy: { initial: pose.sy, steps: [] } };
  const animated = motionAxes.some((axis) => transform[axis].steps.length > 0);
  for (const axis of motionAxes) {
    const value = values[axis];
    if (value === undefined || Math.abs(value - pose[axis]) < 1e-9) continue;
    transform[axis] = animated ? withKeyframe(transform[axis], Math.max(0, motionTime(clip, item.frame)), value) :
      { initial: value, steps: [] };
    if (transform[axis].steps.length > MAX_KEYFRAMES) { status(t("keyframeLimit"), true); return; }
  }
  return { transform };
}

function setClipCrop(crop: Clip["crop"]) {
  return crop && cropSides.some((side) => crop[side] > 0) ? crop : undefined;
}

function showSnapGuides(x?: number, y?: number) {
  const [width, height] = canvasSize();
  const guideX = el("snap-x");
  const guideY = el("snap-y");
  guideX.hidden = x === undefined;
  guideY.hidden = y === undefined;
  // Clamped so guides on the work-area edges stay fully visible.
  if (x !== undefined) guideX.style.left = `clamp(0px, ${50 + 100 * x / width}% - 1px, 100% - 2px)`;
  if (y !== undefined) guideY.style.top = `clamp(0px, ${50 + 100 * y / height}% - 1px, 100% - 2px)`;
}

const boxValues = (box: Bounds, axis: "x" | "y") => axis === "x" ?
  [box.left, (box.left + box.right) / 2, box.right] : [box.top, (box.top + box.bottom) / 2, box.bottom];

function canvasSnapTargets(axis: "x" | "y", size: number, excludeClipId: string): number[] {
  const targets = snapLines(size, snapGrid);
  for (const other of canvasItems) {
    if (!other || other.clip.id === excludeClipId) continue;
    const otherMedia = findMedia(other.clip.mediaId);
    if (otherMedia?.graphic && isRegionKind(otherMedia.graphic.kind)) continue;
    const otherBounds = canvasBounds(other);
    if (otherBounds.right <= otherBounds.left || otherBounds.bottom <= otherBounds.top) continue;
    targets.push(...boxValues(poseBox(other.pose, otherBounds), axis));
  }
  return targets;
}

function changeCanvas(drag: NonNullable<typeof canvasDrag>, point: Point, snap: boolean, threshold: number): Partial<Clip> | undefined {
  const { item, bounds, grip } = drag;
  const { pose, clip } = item;
  const delta = { x: point.x - drag.point.x, y: point.y - drag.point.y };
  const [width, height] = canvasSize();
  showSnapGuides();
  if (grip === "move") {
    if (threshold > 0) {
      const box = poseBox({ ...pose, x: pose.x + delta.x, y: pose.y + delta.y }, bounds);
      const tx = Math.min(threshold, width / (snapGrid * 2) * .45);
      const ty = Math.min(threshold, height / (snapGrid * 2) * .45);
      const sx = snapOffset(boxValues(box, "x"), canvasSnapTargets("x", width, clip.id), tx);
      const sy = snapOffset(boxValues(box, "y"), canvasSnapTargets("y", height, clip.id), ty);
      delta.x += sx?.offset ?? 0;
      delta.y += sy?.offset ?? 0;
      showSnapGuides(sx?.target, sy?.target);
    }
    return canvasTransform(item, { x: clamp(pose.x + delta.x, -16_384, 16_384), y: clamp(pose.y + delta.y, -16_384, 16_384) });
  }
  if (grip === "rotate") {
    const angle = pose.rotation + angleAt(pose, point) - angleAt(pose, drag.point);
    const rotation = normalizeRotation(snap ? Math.round(angle / 15) * 15 : angle);
    const offset = morphOffset(clip, item.frame);
    return offset === undefined ? { rotation: rotation || undefined } :
      morphChange(clip, offset, { ...pose, crop: item.crop ?? emptyCrop }, { rotation });
  }
  if (grip === "left" || grip === "right" || grip === "top" || grip === "bottom") {
    const before = sourcePoint(pose, drag.point);
    const after = sourcePoint(pose, point);
    const axis = grip === "left" || grip === "right" ? "x" : "y";
    let edge = bounds[grip] + after[axis] - before[axis];
    const limit = { left: bounds.right, top: bounds.bottom, right: 1 - bounds.left, bottom: 1 - bounds.top }[grip];
    if (threshold > 0) {
      const mid = axis === "x" ? (bounds.top + bounds.bottom) / 2 : (bounds.left + bounds.right) / 2;
      const onCanvas = canvasPoint(pose, axis === "x" ? { x: edge, y: mid } : { x: mid, y: edge });
      const axisSize = axis === "x" ? width : height;
      const axisThreshold = Math.min(threshold, axisSize / (snapGrid * 2) * .45);
      const hit = snapOffset([onCanvas[axis]], canvasSnapTargets(axis, axisSize, clip.id), axisThreshold);
      if (hit) {
        const snappedPoint = axis === "x" ? { x: hit.target, y: onCanvas.y } : { x: onCanvas.x, y: hit.target };
        const snappedEdge = sourcePoint(pose, snappedPoint)[axis];
        const snappedAmount = grip === "right" || grip === "bottom" ? 1 - snappedEdge : snappedEdge;
        if (snappedAmount >= -1e-6 && snappedAmount <= limit - .0001) {
          edge = snappedEdge;
          showSnapGuides(axis === "x" ? hit.target : undefined, axis === "y" ? hit.target : undefined);
        }
      }
    }
    const amount = grip === "right" || grip === "bottom" ? 1 - edge : edge;
    const crop = setCrop(item.crop, grip, Math.min(amount, limit - .0001) * 10_000);
    const offset = morphOffset(clip, item.frame);
    return offset === undefined ? { crop: setClipCrop(crop) } :
      morphChange(clip, offset, { ...pose, crop: item.crop ?? emptyCrop }, { crop });
  }
  if (grip === "tail") return;
  const [x, y, anchorX, anchorY] = canvasCorners[grip];
  const corner = canvasPoint(pose, { x: bounds[x], y: bounds[y] });
  const anchor = canvasPoint(pose, { x: bounds[anchorX], y: bounds[anchorY] });
  let factor = resizeFactor(corner, anchor, delta);
  if (threshold > 0) {
    // Box features scale about the anchor, so a feature v (at factor 1) reaches target t at factor (t - a) / (v - a).
    const start = poseBox(pose, bounds);
    let best: { distance: number; factor: number } | undefined;
    for (const axis of ["x", "y"] as const) {
      const a = anchor[axis];
      const axisSize = axis === "x" ? width : height;
      const axisTargets = canvasSnapTargets(axis, axisSize, clip.id);
      const axisThreshold = Math.min(threshold, axisSize / (snapGrid * 2) * .45);
      for (const v of boxValues(start, axis)) {
        if (Math.abs(v - a) < 1e-6) continue;
        const hit = snapOffset([a + (v - a) * factor], axisTargets, axisThreshold);
        if (!hit) continue;
        const next = (hit.target - a) / (v - a);
        if (next > 0 && (!best || Math.abs(hit.offset) < best.distance)) best = { distance: Math.abs(hit.offset), factor: next };
      }
    }
    if (best) {
      factor = best.factor;
      // Show every line the scaled box now touches; one factor can align both axes at once.
      const box = poseBox({ ...pose, ...scalePose(pose, anchor, factor) }, bounds);
      const on = (axis: "x" | "y", size: number) => snapOffset(boxValues(box, axis), canvasSnapTargets(axis, size, clip.id), .5)?.target;
      showSnapGuides(on("x", width), on("y", height));
    }
  }
  return canvasTransform(item, scalePose(pose, anchor, factor));
}
// `hold` draws a transition's outgoing clip into the track's hold layer: paused, silent and not selectable.
function showLayer(track: number, media: Media | undefined, position: number, gain: number, force: boolean, clip?: Clip, frame = 0,
  hold?: { video: HTMLVideoElement; image: HTMLImageElement }): boolean {
  const { video, image } = hold ?? layers[track];
  const opacity = clip ? clipOpacity(clip, frame) : 1;
  image.parentElement!.style.opacity = opacity === 1 ? "" : String(opacity);
  if (!hold) {
    canvasItems[track] = undefined;
    layers[track].fx.hidden = layers[track].ring.hidden = true;
  }
  if (media?.kind === "cursor" && !media.missing) {
    clearPlayer(video);
    video.hidden = true;
    if (clip?.cursorFx?.hidden) { image.hidden = true; return false; }
    const scale = clip?.cursorFx?.scale ?? 1;
    const canvas = project.canvas ?? outputSizes[project.size];
    const events = media.cursorEvents ?? [];
    let low = 0;
    let high = events.length;
    const ns = position * 1e9;
    while (low < high) {
      const middle = Math.floor((low + high) / 2);
      if (events[middle].ns <= ns) low = middle + 1;
      else high = middle;
    }
    const event = cursorSample(events, low - 1, Boolean(clip?.cursorFx?.smooth));
    image.hidden = !event?.visible;
    if (event?.visible) {
      const href = objectImage(media);
      if (image.getAttribute("src") !== href) image.src = href;
      image.toggleAttribute("data-transparent", true);
      Object.assign(image.style, { inset: "auto", transform: "none", clipPath: "",
        left: (Math.round(event.x * canvas[0]) - Math.round(2 * scale)) * 100 / canvas[0] + "%",
        top: (Math.round(event.y * canvas[1]) - Math.round(scale)) * 100 / canvas[1] + "%",
        width: Math.round(32 * scale) * 100 / canvas[0] + "%", height: "auto", objectFit: "fill" });
    }
    if (!hold && clip?.cursorFx) {
      const { fx, ring } = layers[track];
      const place = (node: HTMLElement, at: { x: number; y: number }) =>
        Object.assign(node.style, { left: at.x * 100 + "%", top: at.y * 100 + "%", width: 7200 / canvas[0] + "%" });
      if (clip.cursorFx.highlight && event?.visible) { place(fx, event); fx.hidden = false; }
      // The ring follows the latest press within the last 0.35 seconds, as in the export.
      for (let i = low - 1; clip.cursorFx.click && i >= 0 && events[i].ns > ns - 0.35e9; i--) {
        if (events[i].buttons && !events[i - 1]?.buttons && events[i].visible) { place(ring, events[i]); ring.hidden = false; break; }
      }
    }
    return !image.hidden;
  }
  if (media && !media.missing && isStill(media.kind)) {
    const href = media.kind === "object" ? objectImage(media) : url(media.path);
    image.toggleAttribute("data-transparent", media.kind === "object" || Boolean(media.alpha));
    if (image.getAttribute("src") !== href) image.src = href;
    image.hidden = false;
  } else { image.hidden = true; }
  video.hidden = !media || media.missing || media.kind !== "video";
  if (!video.hidden && media) playMedia(video, media, position, gain, force, Boolean(hold), clip ? clipSpeed(clip) : 1);
  else clearPlayer(video);
  const node = video.hidden ? image : video;
  const visible = !node.hidden;
  const region = media?.graphic && isRegionKind(media.graphic.kind) ? media.graphic.kind : undefined;
  if (region) image.dataset.region = region;
  else delete image.dataset.region;
  // Regions only show their outline while selected and paused, and only then take canvas clicks.
  image.toggleAttribute("data-outline", Boolean(region) && clip?.id === selection && !playing);
  const morphing = Boolean(clip?.morph?.keys.length && frame >= clip.start + clip.morph.start);
  const geometry = Boolean(clip?.transform || clip?.crop || clip?.rotation || morphing);
  if (clip && media && visible) {
    const width = (node === video ? video.videoWidth : image.naturalWidth) || media.width;
    const height = (node === video ? video.videoHeight : image.naturalHeight) || media.height;
    if (width > 0 && height > 0) {
      const [canvasWidth, canvasHeight] = canvasSize();
      const fit = Math.min(canvasWidth / width, canvasHeight / height);
      const state = morphPose(clip, frame, fit);
      const crop = setClipCrop(state.crop);
      const raw = { ...state, width, height };
      const pose = clip.transform || morphing ? limitedPose(raw) : raw;
      if (opacity > 0 && !hold && (!region || clip.id === selection)) canvasItems[track] = {
        clip, pose, crop, frame, image: media.kind === "object" ? image : undefined,
        padded: !geometry && media.kind !== "object" && !media.alpha,
      };
      if (geometry) {
        Object.assign(node.style, {
          inset: "auto", left: 50 + 100 * pose.x / canvasWidth + "%", top: 50 + 100 * pose.y / canvasHeight + "%",
          width: 100 * pose.width * pose.sx / canvasWidth + "%", height: 100 * pose.height * pose.sy / canvasHeight + "%",
          transform: cssTransform(pose), objectFit: "fill",
          clipPath: crop ? `inset(${crop.top / 100}% ${crop.right / 100}% ${crop.bottom / 100}% ${crop.left / 100}%)` : "",
        });
      }
    }
  }
  for (const layer of [image, video]) {
    if ((!geometry || layer !== node) && layer.style.inset) layer.removeAttribute("style");
  }
  // Set inline: the CSS minifier keeps only the -webkit- form, which Chromium ignores.
  const blur = region === "blur" ? "blur(10px)" : "";
  image.style.backdropFilter = blur;
  image.style.setProperty("-webkit-backdrop-filter", blur);
  return visible;
}

/** Preview of centered cut transitions, standalone incoming transitions, and outgoing end transitions. */
function styleTransition(track: number, clip: Clip | undefined, frame: number, force: boolean) {
  const incoming = layers[track].image.parentElement!;
  const hold = holds[track];
  const outgoing = hold.image.parentElement!;
  resetTransitionStyle(incoming);
  resetTransitionStyle(outgoing);
  // Some effects draw the outgoing clip above the incoming one; the hold layer normally sits below.
  const order = (outgoingOnTop: boolean) => {
    if (outgoingOnTop !== (incoming.nextElementSibling === outgoing)) {
      if (outgoingOnTop) incoming.after(outgoing); else incoming.before(outgoing);
    }
  };
  order(false);
  const clearHold = () => { if (!outgoing.hidden) { outgoing.hidden = true; clearPlayer(hold.video); } };
  if (!clip) { clearHold(); return; }
  const applyCross = (transition: Transition, p: number, hasOutgoing: boolean) =>
    order(previewTransition(transition.kind, transition.option, p, hasOutgoing ? outgoing : null, incoming));
  // Outgoing half of a centered cut transition into the next clip on the same track.
  const next = visualClip(nextClip(clip)) ? nextClip(clip) : undefined;
  const nextSplit = next?.transition ? cutTransitionSplit(next.transition.frames, clip.length, next.length) : undefined;
  if (next?.transition && nextSplit && nextSplit.before > 0 && frame >= next.start - nextSplit.before) {
    const p = (frame - (next.start - nextSplit.before)) / (nextSplit.before + nextSplit.after);
    const clipMedia = visualClip(clip) ? findMedia(clip.mediaId) : undefined;
    const nextMedia = findMedia(next.mediaId);
    const savedItem = canvasItems[track];
    if (nextMedia) showLayer(track, nextMedia, next.sourceIn / FPS, 0, force, next, next.start);
    canvasItems[track] = savedItem;
    outgoing.hidden = !clipMedia;
    if (clipMedia) showLayer(track, clipMedia, sourceSeconds(clip, frame), 0, force, clip, frame, hold);
    applyCross(next.transition, p, Boolean(clipMedia));
    return;
  }
  const prior = visualClip(priorClip(clip)) ? priorClip(clip) : undefined;
  const inSplit = clip.transition && prior ? cutTransitionSplit(clip.transition.frames, prior.length, clip.length) : undefined;
  const inAfter = clip.transition ? (inSplit ? inSplit.after : Math.min(clip.transition.frames, clip.length)) : 0;
  const local = frame - clip.start;
  if (clip.transition && local >= 0 && local < inAfter) {
    const p = inSplit ? (inSplit.before + local) / (inSplit.before + inSplit.after) : local / inAfter;
    const priorMedia = prior ? findMedia(prior.mediaId) : undefined;
    outgoing.hidden = !priorMedia;
    if (priorMedia) showLayer(track, priorMedia, sourceSeconds(prior!, prior!.start + prior!.length - 1), 0, force, prior, prior!.start + prior!.length - 1, hold);
    applyCross(clip.transition, p, Boolean(priorMedia));
    return;
  }
  clearHold();
  const cutTail = nextSplit?.before ?? 0;
  const outFrames = clip.transitionOut ? Math.min(clip.transitionOut.frames, Math.max(0, clip.length - inAfter - cutTail)) : 0;
  const outStart = clip.length - outFrames;
  if (clip.transitionOut && outFrames > 0 && local >= outStart && local < clip.length) {
    previewTransition(clip.transitionOut.kind, clip.transitionOut.option, (local - outStart) / outFrames, incoming, null);
  }
}

/** Source position in seconds of a clip at a timeline frame, following its speed. */
function sourceSeconds(clip: Clip, frame: number) {
  return (clip.sourceIn + sourceSpan(clip, frame - clip.start)) / FPS;
}

function usesPreviewAudio(clip: Clip | undefined, media: Media, showVideo: boolean, playAudio: boolean) {
  return playAudio && ((clip ? clipKind(clip, media) : media.kind) === "audio" || (!showVideo && (!clip || clipAudio(clip, media))));
}

function cutMediaKind(clip: Clip, media: Media, showVideo: boolean, playAudio: boolean): PreparedCut["kind"] | undefined {
  if (usesPreviewAudio(clip, media, showVideo, playAudio)) return "audio";
  if (!showVideo || clipKind(clip, media) === "audio") return;
  if (media.kind === "video") return "video";
  if (isStill(media.kind)) return "image";
}

function discardPreparedCut(layer: PreviewLayer) {
  const cut = layer.cut;
  if (!cut) return;
  layer.cut = undefined;
  if (cut.node instanceof HTMLMediaElement) clearPlayer(cut.node);
  else cut.node.removeAttribute("src");
}

function prepareNextCut(layer: PreviewLayer, clip: Clip | undefined, media: Media | undefined, showVideo: boolean, playAudio: boolean) {
  const next = clip && nextClip(clip);
  const incoming = next && findMedia(next.mediaId);
  // Centered transitions already draw the incoming source before the cut.
  if (!clip || !next || !incoming || incoming.missing || next.transition) {
    discardPreparedCut(layer);
    return;
  }
  const kind = cutMediaKind(next, incoming, showVideo, playAudio);
  const position = sourceSeconds(next, next.start);
  const rate = clipSpeed(next);
  const continuous = media && !media.missing && media.path === incoming.path && cutMediaKind(clip, media, showVideo, playAudio) === kind
    && (kind === "image" ? media.kind === incoming.kind && media.objectPng === incoming.objectPng : position === sourceSeconds(clip, next.start));
  if (!kind || continuous) {
    discardPreparedCut(layer);
    return;
  }
  const href = kind === "image" && incoming.kind === "object" ? objectImage(incoming) : url(incoming.path);
  const saved = layer.cut;
  if (saved?.frame === next.start && saved.kind === kind && saved.href === href && saved.position === position && saved.rate === rate) return;
  discardPreparedCut(layer);
  if (kind === "image") {
    const node = element("img");
    node.alt = "";
    node.draggable = false;
    const cut: PreparedCut = { frame: next.start, media: incoming, href, position, rate, kind, node };
    layer.cut = cut;
    node.src = href;
    void node.decode().then(() => { cut.imageState = "ready"; }, () => { cut.imageState = "failed"; });
  } else {
    const node = element(kind);
    node.preload = "auto";
    node.muted = true;
    if (node instanceof HTMLVideoElement) node.playsInline = true;
    layer.cut = { frame: next.start, media: incoming, href, position, rate, kind, node };
    playMedia(node, incoming, position, 0, true, true, rate);
  }
}

function preparedCutState(cut: PreparedCut) {
  const { node, media, position, rate } = cut;
  if (node instanceof HTMLImageElement) return cut.imageState;
  if (node.error) return "failed";
  playMedia(node, media, position, 0, true, true, rate);
  return node.readyState >= 2 && !node.seeking ? "ready" : undefined;
}

function takePreparedCut(layer: PreviewLayer) {
  const cut = layer.cut!;
  const previous = layer[cut.kind];
  const node = cut.node;
  if (node instanceof HTMLVideoElement) layer.video = node;
  else if (node instanceof HTMLAudioElement) layer.audio = node;
  else {
    layer.image = node;
    node.onload = () => { if (!node.hidden && !playing) refreshCanvasSelection(); };
  }
  if (previous instanceof HTMLMediaElement && node instanceof HTMLMediaElement) {
    clearPlayer(previous);
    node.muted = false;
    nativeMedia[nativeMedia.indexOf(previous)] = node;
    watchPlayer(node);
  }
  previous.replaceWith(node);
  layer.cut = undefined;
}

/** Moves the preview stage like the export camera; editing a zoom region shows the full canvas instead. */
function applyZoom(frame: number | undefined) {
  const canvas = canvasSize();
  const shows = (track: number) => ["active", "muteAudio"].includes(trackMode(track));
  const regions = frame === undefined ? [] : project.clips
    .filter((clip) => findMedia(clip.mediaId)?.graphic?.kind === "zoom" && shows(clip.track))
    .map((clip) => ({ start: clip.start, end: clip.start + clip.length, ...regionRect(clip, canvas) }));
  const editing = findMedia(selectedClip()?.mediaId)?.graphic?.kind === "zoom";
  const view = regions.length && !editing && frame !== undefined ? zoomView(zoomKeys(regions, canvas), frame, canvas) : undefined;
  el("stage").style.transform = view && view.z > 1.0001
    ? `translate(${-view.x / canvas[0] * view.z * 100}%, ${-view.y / canvas[1] * view.z * 100}%) scale(${view.z})` : "";
}

const maskCompCanvas = document.createElement("canvas");
const maskLayerCanvas = document.createElement("canvas");

function drawTrackToCanvas(
  ctx: CanvasRenderingContext2D,
  track: number,
  frame: number,
  outW: number,
  outH: number,
  canvasW: number,
  canvasH: number,
) {
  const item = canvasItems[track];
  if (!item) return;
  const media = findMedia(item.clip.mediaId);
  if (!media || media.missing) return;
  if (media.graphic && isRegionKind(media.graphic.kind)) return;
  const { video, image } = layers[track];
  const node = !video.hidden ? video : !image.hidden ? image : undefined;
  if (!node) return;
  if (node === video && video.readyState < 2) return;
  if (node === image && (!image.complete || !image.naturalWidth)) return;
  const opacity = clipOpacity(item.clip, frame);
  if (opacity <= 0) return;
  const scaleX = outW / canvasW;
  const scaleY = outH / canvasH;
  const { pose, crop } = item;
  const drawW = pose.width * pose.sx * scaleX;
  const drawH = pose.height * pose.sy * scaleY;
  const cx = (canvasW / 2 + pose.x) * scaleX;
  const cy = (canvasH / 2 + pose.y) * scaleY;
  ctx.save();
  ctx.globalAlpha = opacity;
  ctx.translate(cx, cy);
  if (pose.rotation) ctx.rotate(pose.rotation * Math.PI / 180);
  if (crop) {
    const cl = crop.left / 10_000 * drawW;
    const ct = crop.top / 10_000 * drawH;
    const cr = crop.right / 10_000 * drawW;
    const cb = crop.bottom / 10_000 * drawH;
    ctx.beginPath();
    ctx.rect(-drawW / 2 + cl, -drawH / 2 + ct, Math.max(0, drawW - cl - cr), Math.max(0, drawH - ct - cb));
    ctx.clip();
  }
  ctx.drawImage(node, -drawW / 2, -drawH / 2, drawW, drawH);
  ctx.restore();
}

function renderMaskedPreview(frame: number, hasSource: boolean) {
  const stage = el("stage");
  const out = el("mask-stage") as HTMLCanvasElement;
  const hasMask = !hasSource && canvasItems.some((item) => Boolean(item?.clip.mask));
  stage.toggleAttribute("data-masked", hasMask);
  out.hidden = !hasMask;
  if (!hasMask) return;
  const [canvasW, canvasH] = canvasSize();
  const maxW = 960;
  const ratio = Math.min(1, maxW / Math.max(1, canvasW));
  const outW = Math.max(2, Math.round(canvasW * ratio));
  const outH = Math.max(2, Math.round(canvasH * ratio));
  if (out.width !== outW || out.height !== outH) {
    out.width = maskCompCanvas.width = maskLayerCanvas.width = outW;
    out.height = maskCompCanvas.height = maskLayerCanvas.height = outH;
  }
  const compCtx = maskCompCanvas.getContext("2d");
  const maskCtx = maskLayerCanvas.getContext("2d", { willReadFrequently: true });
  const outCtx = out.getContext("2d");
  if (!compCtx || !maskCtx || !outCtx) return;
  compCtx.clearRect(0, 0, outW, outH);
  for (let track = layers.length - 1; track >= 0; track--) {
    const item = canvasItems[track];
    if (!item) continue;
    const mode = item.clip.mask;
    if (!mode) {
      drawTrackToCanvas(compCtx, track, frame, outW, outH, canvasW, canvasH);
      continue;
    }
    maskCtx.clearRect(0, 0, outW, outH);
    drawTrackToCanvas(maskCtx, track, frame, outW, outH, canvasW, canvasH);
    if (mode === "alpha" || mode === "alphaInvert") {
      compCtx.save();
      compCtx.globalCompositeOperation = mode === "alpha" ? "destination-in" : "destination-out";
      compCtx.drawImage(maskLayerCanvas, 0, 0);
      compCtx.restore();
    } else {
      const img = maskCtx.getImageData(0, 0, outW, outH);
      const data = img.data;
      const invert = mode === "luminosityInvert";
      for (let i = 0; i < data.length; i += 4) {
        const a = data[i + 3] / 255;
        const luma = Math.round((0.299 * data[i] + 0.587 * data[i + 1] + 0.114 * data[i + 2]) * a);
        data[i] = data[i + 1] = data[i + 2] = 255;
        data[i + 3] = invert ? 255 - luma : luma;
      }
      maskCtx.putImageData(img, 0, 0);
      compCtx.save();
      compCtx.globalCompositeOperation = "destination-in";
      compCtx.drawImage(maskLayerCanvas, 0, 0);
      compCtx.restore();
    }
  }
  outCtx.fillStyle = "#08090c";
  outCtx.fillRect(0, 0, outW, outH);
  outCtx.drawImage(maskCompCanvas, 0, 0);
  out.style.transform = stage.style.transform;
}

function updateViewer(force: boolean) {
  const end = shownDuration();
  const p = currentHead();
  const frame = Math.min(p, Math.max(0, end - 1));
  const source = previewMedia();
  let visible = false;
  canvasItems.length = layers.length;
  for (let track = 0; track < layers.length; track++) {
    const mode = source ? "active" : trackMode(track);
    const showVideo = mode === "active" || mode === "muteAudio";
    const playAudio = mode === "active" || mode === "muteVideo";
    const active = !source && mode !== "off" ? project.clips.find((entry) =>
      entry.track === track && entry.start <= frame && frame < entry.start + entry.length && p <= end) : undefined;
    const draft = canvasDrag?.item.clip === active ? canvasDrag?.change : undefined;
    const clip = draft && active ? { ...active, ...draft } : active;
    const item = source ? (track === defaultTrack() ? source : undefined) : findMedia(clip?.mediaId);
    const position = clip ? sourceSeconds(clip, frame) : frame / FPS;
    const gain = clip && playAudio ? clip.volume / 100 * audioFade(clip, frame) : 0;
    const layer = layers[track];
    const { audio, video } = layer;
    const isAudioClip = item && (clip ? clipKind(clip, item) === "audio" : item.kind === "audio");
    if (item && !item.missing && usesPreviewAudio(clip, item, showVideo, playAudio)) {
      playMedia(audio, item, position, gain, force, false, clip ? clipSpeed(clip) : 1);
    }
    else clearPlayer(audio);
    video.muted = !playAudio || clip?.stream === "video";
    visible = showLayer(track, isAudioClip || !showVideo ? undefined : item, position, gain, force, clip, frame) || visible;
    styleTransition(track, source || !showVideo ? undefined : clip, frame, force);
    if (playing && !source) {
      prepareNextCut(layer, clip, item, showVideo, playAudio);
      if (layer.cut) preparedCutState(layer.cut);
    }
  }
  applyZoom(source ? undefined : frame);
  renderMaskedPreview(frame, Boolean(source));
  refreshCanvasSelection();
  el("viewer-empty").hidden = visible || Boolean(end && !source);
  el("time").textContent = timecode(p);
  el("total").textContent = timecode(end);
  const headPosition = playhead * scale / FPS + "px";
  const head = el("playhead");
  head.style.setProperty("--playhead-x", headPosition);
  head.style.transform = "translateX(" + headPosition + ")";
  keepPlayheadVisible(playhead * scale / FPS);
  updateTimelineHandles(source ? duration(project.clips) : end);
  if (!playing && lastMotionFrame !== playhead) renderMotion();
  const clip = selectedClip();
  button("reset-transform").disabled = busy || !hasTransform(clip);
  button("split").disabled = !clip || playhead <= clip.start || playhead >= clip.start + clip.length;
  const { previous, next } = clipNavigationStops();
  button("clip-head").disabled = previous === undefined;
  button("clip-tail").disabled = next === undefined;
}

function keepPlayheadVisible(x: number) {
  const scroller = el("timeline-scroll");
  const view = timelineViewWidth();
  const margin = timelineMargin(view); // room for the range handle beside the playhead
  if (x < scroller.scrollLeft + margin) scroller.scrollLeft = Math.max(0, x - margin);
  else if (x > scroller.scrollLeft + view - margin) scroller.scrollLeft = x - view + margin;
}

const timelineHandles = ["playhead-handle", "range-start", "range-end"] as const;
type TimelineHandle = typeof timelineHandles[number];

function timelineHandleBounds(id: TimelineHandle, end: number) {
  const head = Math.min(playhead, end);
  const [start, finish] = timelineRange ?? [head, head];
  // The range always contains the playhead: start stays left of it, end stays right of it.
  if (id === "range-start") return { frame: Math.min(start, head), min: 0, max: head };
  if (id === "range-end") return { frame: Math.max(finish, head), min: head, max: end };
  return { frame: playhead, min: 0, max: Math.max(playhead, end) };
}

function updateTimelineHandles(end: number) {
  const start = timelineHandleBounds("range-start", end).frame;
  const finish = timelineHandleBounds("range-end", end).frame;
  if (timelineRange) timelineRange = [start, finish];
  const grid = el("time-grid");
  grid.style.setProperty("--range-start-x", start * scale / FPS + "px");
  grid.style.setProperty("--range-end-x", finish * scale / FPS + "px");
  el("timeline-range").hidden = start === finish;
  for (const id of timelineHandles) {
    const control = button(id);
    const { frame, min, max } = timelineHandleBounds(id, end);
    const value = timecode(frame);
    control.setAttribute("aria-valuemin", String(min));
    control.setAttribute("aria-valuemax", String(max));
    control.setAttribute("aria-valuenow", String(frame));
    control.setAttribute("aria-valuetext", value);
    if (id !== "playhead-handle") {
      control.disabled = end === 0;
      control.querySelector("time")!.textContent = value;
    }
  }
}

function moveRangeHandle(id: "range-start" | "range-end", frame: number, end: number) {
  const { min, max } = timelineHandleBounds(id, end);
  const next = clamp(frame, min, max);
  timelineRange = id === "range-start" ? [next, timelineHandleBounds("range-end", end).frame] : [timelineHandleBounds("range-start", end).frame, next];
  updateTimelineHandles(end);
}

function clearCollapsedRange() {
  if (timelineRange && timelineRange[0] === timelineRange[1]) {
    timelineRange = undefined;
    updateTimelineHandles(duration(project.clips));
  }
}

function seek(frame: number) {
  if (playing) stop();
  setHead(clamp(frame, 0, shownDuration()));
  updateViewer(true);
}

function stop() {
  playing = false;
  cutWaitStarted = undefined;
  cancelAnimationFrame(frameRequest);
  nativeMedia.forEach((player) => player.pause());
  layers.forEach(discardPreparedCut);
  updateControls();
}

function play() {
  if (playing) { stop(); updateViewer(true); return; }
  const end = shownDuration();
  if (!end) return;
  if (currentHead() >= end) setHead(0);
  let start = performance.now() - currentHead() * 1000 / FPS;
  let firstFrameAfterCut: number | undefined;
  playing = true;
  updateControls();
  updateViewer(true);
  function tick(now: number) {
    let frame = Math.min(end, Math.floor((now - start) * FPS / 1000));
    const wasWaiting = cutWaitStarted !== undefined;
    // A media device can delay the callback after a cut even after its data is ready.
    if (firstFrameAfterCut !== undefined && frame >= firstFrameAfterCut) {
      if (frame > firstFrameAfterCut) {
        frame = firstFrameAfterCut;
        start = now - frame * 1000 / FPS;
      }
      firstFrameAfterCut = undefined;
    }
    let cutFrame = Infinity;
    for (const { cut } of layers) if (cut) cutFrame = Math.min(cutFrame, cut.frame);
    if (frame >= cutFrame) {
      const due = layers.filter(layer => layer.cut?.frame === cutFrame);
      const states = due.map(layer => preparedCutState(layer.cut!));
      if (!states.every(state => state === "ready")) {
        if (cutWaitStarted === undefined) {
          cutWaitStarted = now;
          nativeMedia.forEach(player => player.pause());
          setHead(cutFrame - 1);
          updateViewer(true);
        }
        if (states.includes("failed") || now - cutWaitStarted >= 10_000) {
          stop();
          updateViewer(true);
          status(t(states.includes("failed") ? "previewFailed" : "previewCutTimeout"), true);
        } else frameRequest = requestAnimationFrame(tick);
        return;
      }
      due.forEach(takePreparedCut);
      if (wasWaiting || frame > cutFrame) start = now - cutFrame * 1000 / FPS;
      cutWaitStarted = undefined;
      frame = cutFrame;
      firstFrameAfterCut = cutFrame + 1;
    } else if (cutWaitStarted !== undefined) {
      start = now - currentHead() * 1000 / FPS;
      cutWaitStarted = undefined;
      frame = currentHead();
    }
    setHead(frame);
    if (frame === end) stop();
    updateViewer(frame === end || wasWaiting);
    if (playing) frameRequest = requestAnimationFrame(tick);
  }
  frameRequest = requestAnimationFrame(tick);
}

function options(id: string, entries: Array<{ value: string; label: string }>) {
  const control = select(id);
  const value = control.value;
  control.replaceChildren(...entries.map(({ value, label }) => new Option(label, value)));
  if (entries.some((item) => item.value === value)) control.value = value;
}

function refreshCaptureOptions() {
  const monitors = captureSources.displays.map((display, index) => ({
    value: display.id, label: t("monitor") + " " + (index + 1) + " · " + display.width + " × " + display.height,
  }));
  options("capture-mode", [
    ...monitors.map((monitor) => ({ value: "monitor:" + monitor.value, label: monitor.label })),
    ...(monitors.length ? [{ value: "all", label: t("captureAll") }, { value: "region", label: t("captureRegion") }] : []),
    { value: "window", label: t("captureWindow") },
  ]);
  options("capture-monitor", monitors);
  options("capture-window", captureSources.windows.map((window) => ({ value: window.id, label: window.title })));
}

function selectedDisplay() {
  return captureSources.displays.find((display) => display.id === select("capture-monitor").value);
}

function captureRegion(): Region | undefined {
  const display = selectedDisplay();
  const [x, y, width, height] = regionFields.map((field) => input("capture-" + field).valueAsNumber);
  if (!display || ![x, y, width, height].every(Number.isInteger) || x < 0 || y < 0
    || width < 16 || height < 16 || x + width > display.width || y + height > display.height) return;
  return { x, y, width, height };
}

function recordingTarget(): CaptureTarget | undefined {
  const mode = select("capture-mode").value;
  if (mode.startsWith("monitor:")) return { kind: "monitor", display: mode.slice(8) };
  if (mode === "all") return { kind: "all" };
  if (mode === "window" && captureSources.windowSupported && select("capture-window").value) {
    return { kind: "window", window: select("capture-window").value };
  }
  if (mode === "region") {
    const display = selectedDisplay();
    const region = captureRegion();
    if (display && region) return { kind: "region", display: display.id, region };
  }
}

function updateRegionOutline() {
  const display = selectedDisplay();
  const region = captureRegion();
  const outline = el("region-outline");
  outline.hidden = !region;
  if (display && region) {
    outline.style.left = 100 * region.x / display.width + "%";
    outline.style.top = 100 * region.y / display.height + "%";
    outline.style.width = 100 * region.width / display.width + "%";
    outline.style.height = 100 * region.height / display.height + "%";
  }
  updateControls();
}

function resetRegion() {
  const display = selectedDisplay();
  el("region-preview").hidden = true;
  el<HTMLImageElement>("region-image").removeAttribute("src");
  for (const field of regionFields) {
    const control = input("capture-" + field);
    control.value = field === "x" || field === "y" ? "0" : "";
    if (display) control.max = String(field === "x" || field === "width" ? display.width : display.height);
  }
  updateRegionOutline();
}

function recordError(message = "") {
  el("record-error").textContent = message;
  el("record-error").hidden = !message;
}

function refreshRecordingClock() {
  if (recordStarted) {
    const elapsed = (recordPausedAt || Date.now()) - recordStarted - recordPausedMs;
    el("record-clock").textContent = timecode(Math.floor(elapsed * FPS / 1000));
  }
}

function recordingUI() {
  const mode = select("capture-mode").value;
  const active = Boolean(recordStarted);
  const control = button("record");
  control.classList.toggle("active", active);
  if (active) control.removeAttribute("aria-haspopup");
  else control.setAttribute("aria-haspopup", "dialog");
  el("record-label").textContent = t(recordStopping ? "recordSaving" : active ? "stopRecord" : "record");
  el("record-clock").hidden = !active || recordStopping;
  const pause = button("record-pause");
  pause.hidden = !active || recordStopping;
  pause.textContent = t(recordPausedAt ? "recordResume" : "recordPause");
  refreshRecordingClock();
  el("capture-window-field").hidden = mode !== "window" || !captureSources.windowSupported;
  el("capture-region-field").hidden = mode !== "region";
  button("capture-identify").hidden = captureSources.displays.length < 2;
  updateControls();
}

/** Windows paths from Rust may carry the `\\?\` long-path prefix, which is not meant for people. */
const shownPath = (path: string) => path.replace(/^\\\\\?\\UNC\\/, "\\\\").replace(/^\\\\\?\\/, "");

function applyRecordingLocation(location: RecordingLocation) {
  recordingLocation = location;
  const path = el("record-folder-path");
  path.textContent = path.title = shownPath(location.path);
  updateControls();
}

function changeRecordingFolder(reset: boolean) {
  return operation(async () => {
    recordError();
    try {
      const chosen = await invoke<RecordingLocation | null>("change_recording_location", { reset });
      if (chosen) applyRecordingLocation(chosen);
    } catch (error) {
      recordError(String(error));
    }
  });
}

function openRecordingFolder() {
  return operation(async () => {
    try {
      await invoke("open_recording_folder");
    } catch (error) {
      if (el<HTMLDialogElement>("recorder").open) recordError(String(error));
      else status(String(error), true);
    }
  });
}

function startRecording() {
  return operation(async () => {
    const target = recordingTarget();
    if (!target) return;
    recordError();
    const recorder = el<HTMLDialogElement>("recorder");
    stop();
    recorder.close();
    try {
      const unavailable = await invoke<string[]>("start_recording", { target, options: {
        systemAudio: input("record-system").checked,
        microphone: input("record-microphone").checked,
        cursor: input("record-cursor").checked,
      } });
      const now = new Date();
      recordStarted = now.getTime();
      el("record-clock").textContent = timecode(0);
      const two = (value: number) => String(value).padStart(2, "0");
      recordName = `${now.getFullYear()}-${two(now.getMonth() + 1)}-${two(now.getDate())}_${two(now.getHours())}-${two(now.getMinutes())}`;
      status([t("recording"), ...(unavailable?.length ? [t("recordingHotkeyUnavailable") + " · " + unavailable.join(", ")] : [])].join("\n"), Boolean(unavailable?.length));
    } catch (error) {
      recorder.showModal();
      recordError(String(error));
      status(String(error), true);
    } finally {
      recordingUI();
    }
  }, t("working"));
}

async function stopRecording() {
  if (!recordStarted || recordStopping) return;
  if (recordPausePending) { recordStopQueued = true; return; }
  recordStopping = true;
  recordingUI();
  status(t("recordSaving"));
  try {
    const result = await invoke<{ archive: string; media: Media[]; warnings: string[] }>("stop_recording", { name: recordName });
    const group = result.media.find(item => item.group)?.group;
    if (group) expandedGroups.add(group.id);
    addMedia(result.media);
    filter = "all";
    showSideTab(button("tab-media"));
    renderLibrary();
    if (group) el("media-grid").querySelector(`[data-group="${CSS.escape(group.id)}"]`)?.scrollIntoView({ block: "nearest" });
    const message = t("recordingSaved") + " " + shownPath(result.archive);
    status([message, ...result.warnings].join("\n"), result.warnings.length > 0);
  } catch (error) {
    status(String(error), true);
  } finally {
    recordStarted = 0;
    recordPausedAt = recordPausedMs = 0;
    recordStopping = false;
    recordingUI();
  }
}

async function toggleRecordingPause() {
  if (!recordStarted || recordStopping || recordPausePending) return;
  const requestedAt = Date.now();
  recordPausePending = true;
  recordingUI();
  try {
    const result = await invoke<{ paused: boolean; warning?: string }>("toggle_recording_pause");
    if (result.paused) recordPausedAt = requestedAt;
    else {
      recordPausedMs += Date.now() - recordPausedAt;
      recordPausedAt = 0;
    }
    status(result.warning || t(result.paused ? "recordingPaused" : "recording"), Boolean(result.warning));
  } catch (error) {
    status(String(error), true);
  } finally {
    recordPausePending = false;
    recordingUI();
    if (recordStopQueued) { recordStopQueued = false; void stopRecording(); }
  }
}

function showRecorder() {
  if (busy || recordStarted) return;
  const recorder = el<HTMLDialogElement>("recorder");
  recorder.showModal();
  recordError();
  recordingUI();
  void operation(async () => {
    const [sources, folder] = await Promise.allSettled([
      invoke<CaptureSources>("capture_sources", { includeWindows: select("capture-mode").value === "window" }),
      invoke<RecordingLocation>("recording_location"),
    ]);
    if (sources.status === "fulfilled") {
      captureSources = sources.value;
      refreshCaptureOptions();
      resetRegion();
      showCaptureHint();
    } else recordError(String(sources.reason));
    if (folder.status === "fulfilled") applyRecordingLocation(folder.value);
    else recordError(String(folder.reason));
    recordingUI();
  });
}

function showCaptureHint() {
  if (select("capture-mode").value !== "window") return;
  if (!captureSources.windowSupported) recordError(t("captureWindowRequiresOS"));
  else if (!captureSources.windows.length) recordError(t("captureWindowUnavailable"));
}

select("capture-mode").onchange = () => {
  recordError();
  recordingUI();
  if (select("capture-mode").value === "window" && captureSources.windowSupported) {
    void operation(async () => {
      try {
        captureSources = await invoke<CaptureSources>("capture_sources", { includeWindows: true });
        refreshCaptureOptions();
        showCaptureHint();
      } catch (error) {
        recordError(String(error));
      }
      recordingUI();
    });
  } else showCaptureHint();
};
select("capture-monitor").onchange = () => { recordError(); resetRegion(); };
for (const field of regionFields) input("capture-" + field).oninput = updateRegionOutline;

button("capture-identify").onclick = () => void operation(async () => {
  try {
    recordError();
    await invoke("identify_monitors", { korean: currentLang() === "ko" });
  } catch (error) {
    recordError(String(error));
  }
});
button("capture-preview").onclick = () => void operation(async () => {
  const display = selectedDisplay();
  if (!display) return;
  try {
    recordError();
    el<HTMLImageElement>("region-image").src = await invoke<string>("capture_preview", { display: display.id });
    el("region-preview").hidden = false;
  } catch (error) {
    recordError(String(error));
  }
});

const regionPreview = el("region-preview");
function regionPoint(event: PointerEvent) {
  const display = selectedDisplay();
  const bounds = regionPreview.getBoundingClientRect();
  if (!display || !bounds.width || !bounds.height) return;
  return {
    x: clamp(Math.round((event.clientX - bounds.left) * display.width / bounds.width), 0, display.width),
    y: clamp(Math.round((event.clientY - bounds.top) * display.height / bounds.height), 0, display.height),
  };
}
regionPreview.onpointerdown = (event) => {
  if (event.button !== 0 || busy) return;
  const point = regionPoint(event);
  if (!point) return;
  regionStart = { ...point, pointer: event.pointerId };
  regionPreview.setPointerCapture(event.pointerId);
};
function resizeRegion(event: PointerEvent) {
  if (!regionStart || regionStart.pointer !== event.pointerId) return;
  const point = regionPoint(event);
  if (!point) return;
  input("capture-x").value = String(Math.min(regionStart.x, point.x));
  input("capture-y").value = String(Math.min(regionStart.y, point.y));
  input("capture-width").value = String(Math.abs(regionStart.x - point.x));
  input("capture-height").value = String(Math.abs(regionStart.y - point.y));
  updateRegionOutline();
}
regionPreview.onpointermove = resizeRegion;
regionPreview.onpointerup = (event) => { resizeRegion(event); regionStart = undefined; };
regionPreview.onpointercancel = () => { regionStart = undefined; };

const aboutDialog = el<HTMLDialogElement>("about-dialog");
function showAbout() {
  if (document.querySelector("dialog[open]")) return;
  aboutDialog.showModal();
  void getVersion().then(version => { el("about-version").textContent = version; }).catch(() => undefined);
}
button("about").onclick = showAbout;
void listen("show-about", showAbout).catch(() => undefined);
for (const link of aboutDialog.querySelectorAll<HTMLAnchorElement>("[data-about-link]")) {
  link.onclick = (event) => {
    event.preventDefault();
    void invoke("open_about_link", { link: link.dataset.aboutLink }).catch(error => status(String(error), true));
  };
}

const interopDialog = el<HTMLDialogElement>("interop-dialog");
const hasCamtasiaMissing = () => project.media.some(media => media.camtasiaStream !== undefined);
button("project-options").onclick = () => {
  el("relink-field").hidden = !hasCamtasiaMissing();
  interopDialog.showModal();
};
type Cue = { start: number; end: number; text: string };
function decodeSubtitles(base64: string) {
  const bytes = Uint8Array.from(atob(base64), (character) => character.charCodeAt(0));
  if (bytes[0] === 0xff && bytes[1] === 0xfe) return new TextDecoder("utf-16le").decode(bytes);
  if (bytes[0] === 0xfe && bytes[1] === 0xff) return new TextDecoder("utf-16be").decode(bytes);
  // Older Korean subtitle files are often CP949; the browser decoder covers it as euc-kr.
  try { return new TextDecoder("utf-8", { fatal: true }).decode(bytes); } catch { return new TextDecoder("euc-kr").decode(bytes); }
}
// shortcut: each cue is a text object PNG, so very long files stop near the project's image budget; switch to a dedicated subtitle track type if needed.
const SUBTITLE_BUDGET = 6_000_000;
function addSubtitles(cues: Cue[]) {
  const [width, height] = canvasSize();
  const fit = Math.min(width / graphicWidth, height / graphicHeight);
  let budget = SUBTITLE_BUDGET - project.media.reduce((sum, media) => sum + (media.kind === "object" ? media.objectPng?.length ?? 0 : 0), 0);
  const media: Media[] = [];
  const clips: Clip[] = [];
  let end = 0;
  for (const cue of cues) {
    const start = Math.max(end, Math.round(cue.start * FPS / 1000));
    const length = Math.round(cue.end * FPS / 1000) - start;
    if (length < 1 || start + length > LIMIT) continue;
    const graphic: Graphic = { kind: "text", color: "#ffffff", text: cue.text.slice(0, 500), fontSize: 44, align: "center" };
    const objectPng = graphicPng(graphic);
    if (!objectPng || (budget -= objectPng.length) < 0) break;
    const item: Media = { id: clipId(), name: graphicName(graphic), kind: "object", path: "", frames: length, audio: false,
      width: graphicCanvas.width, height: graphicCanvas.height, missing: false, objectPng, graphic };
    media.push(item);
    clips.push({ id: clipId(), mediaId: item.id, track: 0, start, sourceIn: 0, length, volume: 100,
      transform: { x: { initial: 0, steps: [] }, y: { initial: Math.round(height * 0.38), steps: [] }, sx: { initial: fit, steps: [] }, sy: { initial: fit, steps: [] } } });
    end = start + length;
  }
  if (!clips.length) { status(t("subtitleNone"), true); return; }
  remember();
  for (const other of project.clips) other.track++;
  insertTrackSlots(0, ["active"]);
  setTrackName(0, t("subtitleTrack"));
  project.media.push(...media);
  project.clips.push(...clips);
  selection = undefined;
  showProgram();
  const limited = clips.length < cues.length;
  status(t(limited ? "subtitlesLimited" : "subtitlesImported").replace("{count}", String(clips.length)), limited);
}
button("import-subtitles").onclick = () => {
  interopDialog.close();
  void operation(async () => {
    const data = await invoke<string | null>("pick_subtitles");
    if (!data) return;
    const cues = await invoke<Cue[]>("parse_subtitles", { text: decodeSubtitles(data) });
    if (!cues.length) { status(t("subtitleNone"), true); return; }
    addSubtitles(cues);
  }, t("importing"));
};
button("export-subtitles").onclick = () => {
  interopDialog.close();
  const textClip = (clip: Clip) => findMedia(clip.mediaId)?.graphic?.kind === "text";
  const selected = selectedClip();
  const tracks = [...new Set(project.clips.filter(textClip).map((clip) => clip.track))].sort((a, b) => a - b);
  const track = selected && textClip(selected) ? selected.track : tracks[0];
  const cues = project.clips.filter((clip) => clip.track === track && textClip(clip)).sort((a, b) => a.start - b.start)
    .map((clip) => {
      const graphic = findMedia(clip.mediaId)!.graphic as Extract<Graphic, { text: string }>;
      return { start: Math.round(clip.start * 1000 / FPS), end: Math.round((clip.start + clip.length) * 1000 / FPS), text: graphic.text };
    });
  if (!cues.length) { status(t("noSubtitles"), true); return; }
  void operation(async () => {
    const path = await invoke<string | null>("export_subtitles", { cues });
    if (path) status(t("subtitlesExported") + " · " + shownPath(path));
  });
};
button("close-interop").onclick = () => interopDialog.close();
async function relinkCamtasia(earlierWarnings: string[] = []) {
  const result = await invoke<{ project: Project; count: number; warnings: string[] } | null>("relink_camtasia", { project });
  if (!result) return;
  if (result.count) {
    stop();
    remember();
    project = result.project;
    afterEdit();
  }
  const warnings = [...earlierWarnings, ...result.warnings];
  status([t("relinkDone").replace("{count}", String(result.count)), ...warnings].join("\n"), warnings.length > 0);
}
button("relink-camtasia").onclick = () => {
  interopDialog.close();
  void operation(() => relinkCamtasia(), t("importing"));
};
button("import-camtasia").onclick = async () => {
  interopDialog.close();
  if (!(await canDiscard())) return;
  void operation(async () => {
    type Annotation = Pick<Clip, "track" | "start" | "length" | "transform" | "transformOffset"> & { graphic: Graphic };
    const result = await invoke<{ project: Project; warnings: string[]; annotations?: Annotation[] } | null>("import_camtasia");
    if (!result) return;
    let skipped = false;
    for (const { graphic, ...time } of result.annotations ?? []) {
      const png = graphicPng(graphic, undefined, result.project.media);
      const [width, height] = graphic.layout?.size ?? [graphicCanvas.width, graphicCanvas.height];
      const media: Media = { id: clipId(), kind: "object", path: "", name: graphicName(graphic), missing: false,
        audio: false, frames: time.length, width, height, graphic, objectPng: png };
      const fixed = (initial: number) => ({ initial, steps: [] });
      const clip: Clip = { ...time, id: clipId(), mediaId: media.id, sourceIn: 0, volume: 100,
        transform: time.transform ?? { x: fixed(0), y: fixed(0), sx: fixed(1), sy: fixed(1) } };
      if (png && result.project.media.length < 2000 && result.project.clips.length < 2000 && validClip(clip, media, result.project.clips)) {
        result.project.media.push(media);
        result.project.clips.push(clip);
      } else skipped = true;
    }
    if (skipped) result.warnings.push(t("graphicTooLarge"));
    setProject(result.project);
    dirty = true;
    updateDirty();
    status(result.warnings.join("\n") || t("opened"), result.warnings.length > 0);
    if (hasCamtasiaMissing()) {
      const locate = await invoke<boolean>("confirm_choice", { message: t("relinkPrompt"), ok: t("relinkCamtasia"), cancel: t("later") });
      if (locate) await relinkCamtasia(result.warnings.filter(warning => !warning.endsWith(": File missing")));
    } else if (result.warnings.length) alert(result.warnings.join("\n"));
  }, t("importing"));
};
button("export-camtasia").onclick = () => {
  interopDialog.close();
  void operation(async () => {
    commitTitle();
    const path = await invoke<string | null>("export_camtasia", { project });
    const notes = [
      project.clips.some((clip) => clip.fadeIn || clip.fadeOut || clip.audioEffects || clip.transition) ? t("camtasiaFades") : "",
      project.clips.some((clip) => clip.crop || clip.rotation) ? t("camtasiaFraming") : "",
      project.clips.some((clip) => clip.morph?.keys.length) ? t("camtasiaMorph") : "",
    ].filter(Boolean);
    const note = notes.length ? " · " + notes.join(" ") : "";
    status(path ? t("exported") + " · " + shownPath(path) + note : t("ready"));
  }, t("working"));
};

const graphicCanvas = document.createElement("canvas");
const graphicLabels = { rectangle: "rectangleObject", ellipse: "ellipseObject", triangle: "triangleObject", arrow: "arrowObject",
  zoom: "zoomObject", blur: "blurObject" } as const;
const graphicName = (graphic: Graphic) => graphic.kind === "text" || graphic.kind === "callout"
  ? graphic.text.split("\n")[0].slice(0, 120) : t(graphicLabels[graphic.kind]);

/** Renders `graphic` to PNG base64, or undefined when it would exceed the project's object storage limits. */
function graphicPng(graphic: Graphic, replacing?: Media, items = project.media) {
  drawGraphic(graphic, graphicCanvas);
  const png = graphicCanvas.toDataURL("image/png").split(",")[1];
  const total = items.reduce((size, item) =>
    size + (item !== replacing && item.kind === "object" ? item.objectPng?.length ?? 0 : 0), png?.length ?? 0);
  return png && png.length <= 1_000_000 && total <= 8_000_000 ? png : undefined;
}

/** Inserts a default-sized shape or text box at `start` on `track`, adding a track above when that spot is taken. */
function insertShape(kind: GraphicKind, start = playhead, track = 0, point?: Point) {
  const graphic: Graphic = kind === "text" ? { kind, color: "#ffffff", text: t("defaultText"), fontSize: 76, align: "center" }
    : kind === "callout" ? { kind, color: "#ffd54a", text: t("defaultText"), fontSize: 64, align: "center" }
    : { kind, color: kind === "blur" ? "#ffffff" : "#8d72df" };
  const objectPng = graphicPng(graphic);
  if (!objectPng) { status(t("graphicTooLarge"), true); return; }
  const media: Media = { id: clipId(), name: graphicName(graphic), kind: "object", path: "", frames: FPS * 5, audio: false,
    width: graphicCanvas.width, height: graphicCanvas.height, missing: false, objectPng, graphic };
  const clip: Clip = { id: clipId(), mediaId: media.id, track, start: clamp(start, 0, LIMIT - media.frames), sourceIn: 0, length: media.frames, volume: 100 };
  remember();
  project.media.push(media);
  if (!validClip(clip, media, project.clips)) {
    for (const other of project.clips) if (other.track >= track) other.track++;
    insertTrackSlots(track, ["active"]);
  }
  if (point || isRegionKind(kind)) {
    const [width, height] = canvasSize();
    // Regions start at half the canvas so a fresh zoom doubles the view.
    const base = Math.min(width / media.width, height / media.height) * (isRegionKind(kind) ? 0.5 : 1);
    clip.transform = { x: { initial: point?.x ?? 0, steps: [] }, y: { initial: point?.y ?? 0, steps: [] }, sx: { initial: base, steps: [] }, sy: { initial: base, steps: [] } };
  }
  project.clips.push(clip);
  selection = clip.id;
  showProgram();
  status(t("ready"));
}

for (const shape of document.querySelectorAll<HTMLButtonElement>("[data-shape]")) {
  const kind = shape.dataset.shape as GraphicKind;
  shape.onpointerdown = (event) => startDrag(event, { type: "shape", kind });
  shape.onclick = () => insertShape(kind);
}
const sideTabs = [...document.querySelectorAll<HTMLButtonElement>(".side-tabs [role=tab]")];
function showSideTab(tab: HTMLButtonElement) {
  for (const other of sideTabs) {
    other.setAttribute("aria-selected", String(other === tab));
    other.tabIndex = other === tab ? 0 : -1;
    el(other.getAttribute("aria-controls")!).hidden = other !== tab;
  }
  if (tab.id === "tab-personal") {
    renderPersonalLibrary();
    if (!personalLoaded) void operation(async () => {
      const result = await invoke<ImportResult>("list_personal_media");
      personalLoaded = true;
      updatePersonalLibrary(result.media);
      if (result.errors.length) status(result.errors.join("\n"), true);
    });
  }
}
button("personal-import").onclick = () => void importPersonal();
button("save-personal").onclick = () => {
  const media = findMedia(selectedClip()?.mediaId);
  if (!media || media.missing || media.kind === "cursor") return;
  void operation(async () => {
    const stored = media.kind === "object"
      ? await invoke<Media>("save_personal_png", { name: media.name, png: media.objectPng })
      : await invoke<Media>("save_personal_copy", { path: media.path });
    updatePersonalLibrary([stored]);
    status(t("personalSaved"));
  }, t("working"));
};
sideTabs.forEach((tab, index) => {
  tab.onclick = () => showSideTab(tab);
  tab.onkeydown = (event) => {
    const step = { ArrowDown: 1, ArrowUp: -1 }[event.key];
    if (!step) return;
    event.preventDefault();
    const next = sideTabs[(index + step + sideTabs.length) % sideTabs.length];
    showSideTab(next);
    next.focus();
  };
});
function applyGraphic() {
  const media = findMedia(selectedClip()?.mediaId);
  if (!media?.graphic) return;
  const color = input("graphic-color").value;
  const text = el<HTMLTextAreaElement>("graphic-text").value.trim();
  const graphic: Graphic = media.graphic.kind === "text" || media.graphic.kind === "callout"
    ? { ...media.graphic, color, text: text || media.graphic.text,
      fontSize: clamp(Math.round(input("graphic-font").valueAsNumber || media.graphic.fontSize), media.graphic.layout ? 1 : 18, media.graphic.layout ? 512 : 108),
      align: select("graphic-align").value as TextAlignment }
    : { kind: media.graphic.kind, color };
  if (JSON.stringify(graphic) === JSON.stringify(media.graphic)) return;
  const objectPng = graphicPng(graphic, media);
  el("graphic-error").hidden = Boolean(objectPng);
  if (!objectPng) { el("graphic-error").textContent = t("graphicTooLarge"); return; }
  remember();
  Object.assign(media, { graphic, name: graphicName(graphic), objectPng });
  afterEdit();
}
for (const id of ["graphic-color", "graphic-font", "graphic-align"]) el(id).addEventListener("change", applyGraphic);
let graphicTyping = 0;
// Text applies after a short pause so each burst of typing is one undo step.
el("graphic-text").addEventListener("input", () => { clearTimeout(graphicTyping); graphicTyping = window.setTimeout(applyGraphic, 400); });
el("graphic-text").addEventListener("change", () => { clearTimeout(graphicTyping); applyGraphic(); });

const lang = select("lang");
setupLanguage(lang, messages);
lang.addEventListener("change", () => { render(); refreshCaptureOptions(); recordingUI(); status(t(recordPausedAt ? "recordingPaused" : recordStarted ? "recording" : "ready")); });
button("import").onclick = button("import-empty").onclick = () => void importMedia();
button("new").onclick = async () => {
  if (await canDiscard()) void operation(async () => { await invoke("new_project"); setProject(newProject()); status(t("ready")); });
};
button("open").onclick = async () => {
  if (await canDiscard()) void operation(async () => {
    const opened = await invoke<Project | null>("open_project");
    if (opened) {
      setProject(opened);
      status(t(opened.media.some((media) => media.missing) ? "missing" : "opened"), opened.media.some((media) => media.missing));
    }
  });
};
async function persistProject() {
  commitTitle();
  const saved = await invoke<{ folder: string; media: [string, string][] } | null>("save_project", { project });
  if (!saved) return null;
  if (saved.media.length) {
    // Media now lives in the project folder; point this session and its undo history at the copies.
    const moved = new Map(saved.media);
    for (const snapshot of [project, ...past, ...future]) {
      for (const media of snapshot.media) media.path = moved.get(media.id) ?? media.path;
    }
    render();
  }
  dirty = false; updateDirty(); status(t("saved") + " · " + shownPath(saved.folder));
  return saved.folder;
}

function saveProject() {
  return operation(async () => { await persistProject(); });
}
button("save").onclick = () => void saveProject();
button("save-frame").onclick = () => {
  if (sourcePreview || busy) return;
  if (playhead > duration(project.clips)) { status(t("frameOutside"), true); return; }
  stop();
  const frame = playhead;
  void operation(async () => {
    let path = await invoke<string | null>("save_frame", { project, frame });
    if (!path) {
      status(t("frameLocation"));
      if (!await persistProject()) return;
      path = await invoke<string | null>("save_frame", { project, frame });
    }
    if (path) status(t("frameSaved") + " · " + shownPath(path));
  }, t("working"));
};
const exportDialog = el<HTMLDialogElement>("export-dialog");
const exportProgressDialog = el<HTMLDialogElement>("export-progress-dialog");
const exportBar = el<HTMLProgressElement>("export-progress-bar");
exportProgressDialog.oncancel = event => event.preventDefault();
button("export-stop").onclick = () => void invoke("cancel_task");
type ExportProgress =
  | { phase: "rendering"; attempt: number; percent: number; encoder: string; recompressing: boolean }
  | { phase: "checking" | "saving" };

function updateExportProgress(event: ExportProgress) {
  if (!exportProgressDialog.open) return;
  button("export-stop").hidden = event.phase !== "rendering";
  if (event.phase === "rendering") {
    exportBar.value = event.percent;
    el("export-progress-percent").textContent = event.percent + "%";
    const label = event.recompressing ? "exportRecompressing" : "exportPass";
    el("export-progress-status").textContent = t(label).replace("{attempt}", String(event.attempt)) + " · " + event.encoder;
  } else {
    exportBar.value = 100;
    el("export-progress-percent").textContent = "100%";
    el("export-progress-status").textContent = t(event.phase === "checking" ? "exportVerifying" : "exportWriting");
  }
}

function updateExportLimit() {
  const limited = input("export-limit").checked;
  input("export-size").disabled = !limited;
  select("export-quality").disabled = limited;
}
type ExportOptions = { width: number; height: number; fps: number; quality: string; audioKbps: number; targetMb?: number; encoder?: string };
type ExportResult = { path: string; bytes: number; width: number; height: number; fps: number; audioKbps: number; encoder: string; cpuFallback: boolean };
let hardwareEncoders: string[] | undefined;
const savedExport = (): Partial<ExportOptions> & { limit?: boolean; gpu?: boolean; size?: number; preset?: string } => {
  try { return JSON.parse(localStorage.getItem("capstudio.export") ?? "{}"); } catch { return {}; }
};
/** `res` is the short side so a preset fits any canvas aspect ratio; built-ins leave the GPU choice alone. */
type ExportPreset = { id: string; name?: string; res: "original" | number; fps: number; quality: string; audioKbps: number; limit?: boolean; size?: number; gpu?: boolean };
const builtinPresets: ExportPreset[] = [
  { id: "original", res: "original", fps: 30, quality: "high", audioKbps: 320 },
  { id: "1080", res: 1080, fps: 30, quality: "high", audioKbps: 192 },
  { id: "720", res: 720, fps: 30, quality: "medium", audioKbps: 128 },
  { id: "limit100", res: 1080, fps: 30, quality: "high", audioKbps: 128, limit: true, size: 100 },
  { id: "small", res: 480, fps: 15, quality: "low", audioKbps: 96 },
];
const customPresets = (): ExportPreset[] => {
  try {
    const list = JSON.parse(localStorage.getItem("capstudio.exportPresets") ?? "[]");
    return Array.isArray(list) ? list.filter((item) => typeof item?.id === "string" && typeof item.name === "string") : [];
  } catch { return []; }
};
const allPresets = () => [...builtinPresets, ...customPresets()];
const presetName = (preset: ExportPreset) => preset.name ?? t(("preset_" + preset.id) as Key);
function renderPresets(selected: string) {
  const control = select("export-preset");
  control.replaceChildren(new Option(t("presetManual"), ""), ...allPresets().map((preset) => new Option(presetName(preset), preset.id)));
  control.value = allPresets().some((preset) => preset.id === selected) ? selected : "";
  updatePresetDelete();
}
function updatePresetDelete() {
  button("export-preset-delete").disabled = !customPresets().some((preset) => preset.id === select("export-preset").value);
}
function pickOption(id: string, value: unknown) {
  const control = select(id);
  if (value !== undefined && [...control.options].some((option) => option.value === String(value))) control.value = String(value);
}
function applyPreset(preset: ExportPreset) {
  const sizes = exportSizes();
  const [width, height] = preset.res === "original" ? sizes[0] : sizes.find(([w, h]) => Math.min(w, h) === preset.res) ?? sizes[0];
  pickOption("export-resolution", width + "x" + height);
  pickOption("export-fps", preset.fps);
  pickOption("export-quality", preset.quality);
  pickOption("export-audio", preset.audioKbps);
  input("export-limit").checked = Boolean(preset.limit);
  if (preset.size) input("export-size").value = String(preset.size);
  updateExportLimit();
  if (preset.gpu !== undefined && !input("export-gpu").disabled) input("export-gpu").checked = preset.gpu;
}
function currentPreset(id: string, name: string): ExportPreset {
  const control = select("export-resolution");
  const [width, height] = control.value.split("x").map(Number);
  return { id, name, res: control.selectedIndex === 0 ? "original" : Math.min(width, height), fps: Number(select("export-fps").value),
    quality: select("export-quality").value, audioKbps: Number(select("export-audio").value), limit: input("export-limit").checked,
    size: input("export-size").valueAsNumber || 100, gpu: input("export-gpu").checked };
}

/** The canvas size and smaller sizes with the same aspect ratio (short side 1440, 1080, 720, 480). */
function exportSizes(): [number, number][] {
  const [width, height] = canvasSize();
  const short = Math.min(width, height);
  const even = (value: number) => Math.round(value / 2) * 2;
  return [[width, height], ...[1440, 1080, 720, 480].filter((side) => side < short).map((side): [number, number] =>
    [even(width * side / short), even(height * side / short)])];
}

function updateGpuOption() {
  const gpu = input("export-gpu");
  gpu.disabled = !hardwareEncoders?.length;
  if (gpu.disabled) gpu.checked = false;
  el("export-gpu-label").textContent = !hardwareEncoders ? t("exportGpuChecking")
    : hardwareEncoders.length ? t("exportGpu") + " (" + hardwareEncoders[0] + ")" : t("exportGpuNone");
}

button("export").onclick = async () => {
  stop();
  const saved = savedExport();
  const sizes = exportSizes();
  select("export-resolution").replaceChildren(...sizes.map(([width, height], index) =>
    new Option(width + " × " + height + (index ? "" : " (" + t("exportOriginal") + ")"), width + "x" + height)));
  pickOption("export-resolution", saved.width && saved.width + "x" + saved.height);
  pickOption("export-fps", saved.fps);
  pickOption("export-quality", saved.quality);
  pickOption("export-audio", saved.audioKbps);
  input("export-limit").checked = Boolean(saved.limit);
  input("export-size").value = String(saved.size ?? 100);
  updateExportLimit();
  input("export-gpu").checked = Boolean(saved.gpu);
  updateGpuOption();
  input("export-preset-name").value = "";
  input("export-preset-name").placeholder = t("presetName");
  renderPresets(saved.preset ?? "");
  // The last preset is re-applied so its resolution follows the current canvas size.
  const last = allPresets().find((preset) => preset.id === saved.preset);
  if (last) applyPreset({ ...last, gpu: undefined });
  exportDialog.showModal();
  if (!hardwareEncoders) {
    hardwareEncoders = await invoke<string[]>("hardware_encoders").catch(() => []);
    updateGpuOption();
    input("export-gpu").checked = Boolean(saved.gpu) && !input("export-gpu").disabled;
  }
};
input("export-limit").onchange = updateExportLimit;
select("export-preset").onchange = () => {
  const preset = allPresets().find((item) => item.id === select("export-preset").value);
  if (preset) applyPreset(preset);
  updatePresetDelete();
};
// Any manual change detaches the dialog from the selected preset.
for (const id of ["export-resolution", "export-fps", "export-quality", "export-audio", "export-limit", "export-size", "export-gpu"]) {
  el(id).addEventListener("change", () => { select("export-preset").value = ""; updatePresetDelete(); });
}
function savePreset() {
  const field = input("export-preset-name");
  const name = field.value.trim();
  if (!name) { field.focus(); return; }
  const list = customPresets();
  const id = list.find((preset) => preset.name === name)?.id ?? "custom-" + Date.now();
  localStorage.setItem("capstudio.exportPresets", JSON.stringify([...list.filter((preset) => preset.id !== id), currentPreset(id, name)]));
  field.value = "";
  renderPresets(id);
  status(t("presetSaved"));
}
button("export-preset-save").onclick = savePreset;
input("export-preset-name").addEventListener("keydown", (event) => {
  if (event.key === "Enter") { event.preventDefault(); savePreset(); }
});
button("export-preset-delete").onclick = () => {
  const id = select("export-preset").value;
  localStorage.setItem("capstudio.exportPresets", JSON.stringify(customPresets().filter((preset) => preset.id !== id)));
  renderPresets("");
};
button("export-cancel").onclick = () => exportDialog.close();
el<HTMLFormElement>("export-form").onsubmit = (event) => {
  event.preventDefault();
  const [width, height] = select("export-resolution").value.split("x").map(Number);
  const limit = input("export-limit").checked;
  const size = input("export-size").valueAsNumber;
  if (limit && !(size >= 1)) { input("export-size").focus(); return; }
  const gpu = input("export-gpu").checked && Boolean(hardwareEncoders?.length);
  const options: ExportOptions = { width, height, fps: Number(select("export-fps").value), quality: select("export-quality").value,
    audioKbps: Number(select("export-audio").value), targetMb: limit ? size : undefined, encoder: gpu ? hardwareEncoders![0] : undefined };
  localStorage.setItem("capstudio.export", JSON.stringify({ ...options, limit, size, gpu, preset: select("export-preset").value || undefined }));
  exportDialog.close();
  void operation(async () => {
    const progress = new Channel<ExportProgress>(updateExportProgress);
    exportBar.removeAttribute("value");
    el("export-progress-percent").textContent = "";
    el("export-progress-status").textContent = t("exportChoosePath");
    button("export-stop").hidden = true;
    exportProgressDialog.showModal();
    let result: ExportResult | null;
    try {
      result = await invoke<ExportResult | null>("export_project", { project, options, progress });
    } catch (error) {
      if (String(error) !== CANCELLED) throw error;
      status(t("cancelled"));
      return;
    } finally {
      exportProgressDialog.close();
    }
    if (!result) { status(t("ready")); return; }
    const notes = [];
    if (options.targetMb && (result.fps !== options.fps || result.audioKbps !== options.audioKbps)) {
      notes.push(t("exportAdjusted").replace("{fps}", String(result.fps)).replace("{audio}", String(result.audioKbps)));
    }
    if (result.cpuFallback) notes.push(t("exportFallback"));
    status([t("exported"), shownPath(result.path), (result.bytes / 1_000_000).toFixed(1) + " MB", result.width + " × " + result.height,
      result.fps + " fps", result.encoder].join(" · ") + (notes.length ? "\n" + notes.join(" ") : ""));
  }, t("exporting"));
};
const CANCELLED = "Cancelled.";
const engineDialog = el<HTMLDialogElement>("engine-dialog");
let engineDownloading = false;
engineDialog.oncancel = event => { if (engineDownloading) event.preventDefault(); };
function setLabel(id: string, key: Parameters<typeof t>[0]) {
  button(id).dataset.i18n = key;
  button(id).textContent = t(key);
}
async function showEngineDialog() {
  const supported = await invoke<boolean>("engine_download_supported").catch(() => false);
  el("engine-text").textContent = t(supported ? "engineIntro" : "engineManualOnly");
  button("engine-download").hidden = !supported;
  el("engine-progress").hidden = true;
  if (!engineDialog.open) engineDialog.showModal();
}
button("engine").onclick = () => void showEngineDialog();
button("engine-later").onclick = () => {
  if (engineDownloading) void invoke("cancel_task");
  else engineDialog.close();
};
button("engine-folder").onclick = async () => {
  try {
    if (await invoke<boolean>("set_media_engine")) { engineDialog.close(); status(t("engineReady")); }
  } catch (error) { el("engine-text").textContent = String(error); }
};
button("engine-download").onclick = async () => {
  engineDownloading = true;
  setLabel("engine-later", "stop");
  button("engine-download").disabled = button("engine-folder").disabled = true;
  const bar = el<HTMLProgressElement>("engine-bar");
  bar.removeAttribute("value");
  el("engine-percent").textContent = "";
  el("engine-progress").hidden = false;
  const progress = new Channel<{ file: number; files: number; bytes: number; total?: number }>(event => {
    const done = event.total !== undefined && event.total !== null && event.bytes >= event.total;
    el("engine-text").textContent = done ? t("engineInstalling") : t("engineDownloading")
      .replace("{file}", String(event.file)).replace("{files}", String(event.files)).replace("{mb}", (event.bytes / 1_000_000).toFixed(1));
    if (event.total) {
      const percent = Math.min(100, Math.floor(event.bytes * 100 / event.total));
      bar.value = percent;
      el("engine-percent").textContent = percent + "%";
    }
  });
  try {
    await invoke("download_media_engine", { progress });
    engineDialog.close();
    status(t("engineReady"));
  } catch (error) {
    el("engine-text").textContent = String(error) === CANCELLED ? t("cancelled") : String(error);
    el("engine-progress").hidden = true;
  } finally {
    engineDownloading = false;
    setLabel("engine-later", "later");
    button("engine-download").disabled = button("engine-folder").disabled = false;
  }
};
button("return-program").onclick = showProgram;
button("record").onclick = () => { if (recordStarted) void stopRecording(); else showRecorder(); };
button("record-pause").onclick = () => { void toggleRecordingPause(); };
void listen("recording-toggle-pause", () => { void toggleRecordingPause(); }).catch(() => undefined);
void listen("recording-stop", () => { void stopRecording(); }).catch(() => undefined);
button("record-toggle").onclick = () => void startRecording();
button("record-change-folder").onclick = () => void changeRecordingFolder(false);
button("record-default-folder").onclick = () => void changeRecordingFolder(true);
button("record-open-folder").onclick = button("record-open-folder-setup").onclick = () => void openRecordingFolder();
button("record-close").onclick = () => el<HTMLDialogElement>("recorder").close();
window.setInterval(() => {
  refreshRecordingClock();
}, 100);
input("title").onchange = commitTitle;
select("format").onchange = () => {
  remember();
  if (select("format").value !== "custom") {
    project.size = select("format").value;
    project.canvas = undefined;
  }
  render();
};
el("filters").onclick = (event) => {
  const type = (event.target as HTMLElement).closest("button")?.dataset.type;
  if (type) { filter = type as Kind | "all"; renderLibrary(); }
};

for (const [id, key] of [["clip-start", "start"], ["clip-in", "sourceIn"], ["clip-length", "length"]] as const) {
  input(id).onchange = () => {
    if (input(id).value === "") { renderInspector(); return; }
    editClip({ [key]: Math.round(input(id).valueAsNumber * FPS) });
  };
}
select("clip-mask-mode").onchange = () => {
  const value = select("clip-mask-mode").value;
  const mask = (maskModes as readonly string[]).includes(value) ? (value as MaskMode) : undefined;
  editClip({ mask });
};
input("clip-speed").onchange = () => {
  const clip = selectedClip();
  const media = findMedia(clip?.mediaId);
  const value = input("clip-speed").valueAsNumber;
  if (!clip || !media || !Number.isFinite(value)) { renderInspector(); return; }
  const speed = Math.round(clamp(value, MIN_SPEED, MAX_SPEED) * 100) / 100;
  // Faster clips keep their source range by getting shorter on the timeline.
  const length = Math.max(1, Math.min(clip.length, Math.floor((media.frames - clip.sourceIn) / speed)));
  editClip({ speed: speed === 1 ? undefined : speed, length });
  renderInspector();
};
function setCursorFx(clip: Clip, change: CursorFx) {
  const next = { ...clip.cursorFx, ...change };
  const cursorFx = next.highlight || next.click || next.hidden || next.smooth || next.scale !== undefined ? next : undefined;
  selection = clip.id;
  editClip({ cursorFx });
  render();
}
for (const [id, key] of [["cursor-highlight", "highlight"], ["cursor-click", "click"], ["cursor-hidden", "hidden"], ["cursor-smooth", "smooth"]] as const) {
  input(id).onchange = () => { const clip = selectedClip(); if (clip) setCursorFx(clip, { [key]: input(id).checked }); };
}
input("cursor-scale").onchange = () => {
  const clip = selectedClip();
  const scale = input("cursor-scale").valueAsNumber;
  if (clip && scale >= 0.25 && scale <= 4) setCursorFx(clip, { scale: scale === 1 ? undefined : scale });
  else renderInspector();
};
const clipVolume = input("clip-volume");
clipVolume.oninput = () => {
  el("clip-volume-value").textContent = clipVolume.value + "%";
  const wave = waveforms.find(({ clip }) => clip.id === selection);
  if (wave) setWaveformVolume(wave.node, clipVolume.valueAsNumber);
};
clipVolume.onchange = () => editClip({ volume: clipVolume.valueAsNumber });
for (const key of ["fadeIn", "fadeOut"] as const) {
  const control = input("audio-" + key);
  control.onchange = () => {
    const clip = selectedClip();
    if (!clip || !Number.isFinite(control.valueAsNumber)) { renderInspector(); return; }
    const frames = clamp(Math.round(control.valueAsNumber * FPS), 0, clip.length - 1);
    editClip({ audioEffects: cleanAudioEffects({ ...clip.audioEffects, [key]: frames }, clip.length) });
    renderInspector();
  };
}
select("clip-transition-kind").onchange = () => {
  const clip = selectedClip();
  const active = activeTransition(clip);
  if (!clip || !active) return;
  const kind = select("clip-transition-kind").value as TransitionKind;
  const next = { kind, frames: active.transition.frames || recommendedFrames(kind, clip) };
  editClip(active.edge === "out" ? { transitionOut: next } : { transition: next });
  render();
};
select("clip-transition-option").onchange = () => {
  const clip = selectedClip();
  const active = activeTransition(clip);
  if (!clip || !active) return;
  const value = select("clip-transition-option").value;
  const { option: _, ...rest } = active.transition;
  const next: Transition = value === transitionOption(rest.kind) ? rest : { ...rest, option: value };
  editClip(active.edge === "out" ? { transitionOut: next } : { transition: next });
  render();
};
input("clip-transition-length").onchange = () => {
  const clip = selectedClip();
  const active = activeTransition(clip);
  const seconds = input("clip-transition-length").valueAsNumber;
  if (!clip || !active || !Number.isFinite(seconds)) { renderInspector(); return; }
  const next = { ...active.transition, frames: clamp(Math.round(seconds * FPS), 1, Math.min(clip.length, MAX_TRANSITION)) };
  editClip(active.edge === "out" ? { transitionOut: next } : { transition: next });
  render();
};
button("transition-remove").onclick = () => {
  const clip = selectedClip();
  const active = activeTransition(clip);
  transitionFor = undefined;
  if (clip && active) editClip(active.edge === "out" ? { transitionOut: undefined } : { transition: undefined });
  render();
};
button("open-transition").onclick = () => { transitionFor = selection ? { id: selection, edge: "in" } : undefined; render(); };
button("open-transition-out").onclick = () => { transitionFor = selection ? { id: selection, edge: "out" } : undefined; render(); };
/** Tile icons: the original seven keep their own, other kinds use their group's icon. */
const transitionIcons: Record<string, string> = {
  fade: `<svg viewBox="0 0 24 24" aria-hidden="true"><rect x="3" y="6" width="12" height="10" rx="1"/><rect x="9" y="9" width="12" height="10" rx="1" opacity=".55"/></svg>`,
  fadeblack: `<svg viewBox="0 0 24 24" aria-hidden="true"><rect x="2" y="7" width="7" height="10" rx="1"/><rect x="9" y="7" width="6" height="10" fill="currentColor"/><rect x="15" y="7" width="7" height="10" rx="1"/></svg>`,
  wipeleft: `<svg viewBox="0 0 24 24" aria-hidden="true"><rect x="3" y="6" width="18" height="12" rx="1"/><path d="M12 6v12M16 12h-6m2-2-2 2 2 2"/></svg>`,
  slideleft: `<svg viewBox="0 0 24 24" aria-hidden="true"><rect x="1" y="6" width="10" height="12" rx="1"/><rect x="13" y="6" width="10" height="12" rx="1"/><path d="M16 12h-5m2-2-2 2 2 2"/></svg>`,
  circleopen: `<svg viewBox="0 0 24 24" aria-hidden="true"><rect x="3" y="5" width="18" height="14" rx="1"/><circle cx="12" cy="12" r="4"/></svg>`,
  dissolve: `<svg viewBox="0 0 24 24" aria-hidden="true"><rect x="3" y="6" width="18" height="12" rx="1"/><path d="M7 9h1m3 0h1m3 0h1M9 12h1m3 0h1m3 0h1M7 15h1m3 0h1m3 0h1"/></svg>`,
  zoomin: `<svg viewBox="0 0 24 24" aria-hidden="true"><rect x="3" y="5" width="18" height="14" rx="1"/><rect x="8" y="9" width="8" height="6" rx="1"/><path d="M5 7l3 2m11-2-3 2M5 17l3-2m11 2-3-2"/></svg>`,
  subtle: `<svg viewBox="0 0 24 24" aria-hidden="true"><rect x="2" y="6" width="9" height="12" rx="1"/><rect x="13" y="6" width="9" height="12" rx="1" opacity=".55"/></svg>`,
  exciting: `<svg viewBox="0 0 24 24" aria-hidden="true"><rect x="3" y="6" width="18" height="12" rx="1"/><path d="M12 8l1.2 2.6 2.8.4-2 2 .5 2.8-2.5-1.4-2.5 1.4.5-2.8-2-2 2.8-.4z"/></svg>`,
  dynamic: `<svg viewBox="0 0 24 24" aria-hidden="true"><rect x="3" y="6" width="18" height="12" rx="1"/><path d="M7 15c2-4 8-4 10 0m-2-2 2 2-2.5 1"/></svg>`,
};
for (const group of ["subtle", "exciting", "dynamic"]) {
  const grid = element("div", "effect-grid");
  for (const info of transitionCatalog.filter((entry) => entry.group === group)) {
    const tile = element("button", "effect-tile");
    tile.type = "button";
    tile.dataset.transition = info.id;
    const label = element("span");
    label.dataset.i18n = "transition_" + info.id;
    label.textContent = t(("transition_" + info.id) as Key);
    tile.innerHTML = transitionIcons[info.id] ?? transitionIcons[group];
    tile.append(label);
    grid.append(tile);
  }
  const heading = element("h3", "transition-group");
  heading.dataset.i18n = "transitionGroup_" + group;
  heading.textContent = t(("transitionGroup_" + group) as Key);
  el("transition-tiles").append(heading, grid);
}
for (const tile of document.querySelectorAll<HTMLButtonElement>("[data-transition]")) {
  const kind = tile.dataset.transition as TransitionKind;
  tile.onpointerdown = (event) => startDrag(event, { type: "transition", kind });
  tile.onclick = () => {
    const clip = selectedClip();
    if (!clip || !visualClip(clip)) { status(t("transitionHint")); return; }
    const edge: TransitionEdge = transitionFor?.id === clip.id && transitionFor.edge === "out"
      ? "end"
      : visualClip(priorClip(clip))
        ? "cut"
        : playhead >= clip.start + clip.length / 2 && !visualClip(nextClip(clip)) ? "end" : "start";
    setTransition(clip, kind, edge);
  };
}
input("audio-denoise").onchange = () => {
  const clip = selectedClip();
  if (!clip) return;
  editClip({ audioEffects: cleanAudioEffects({ ...clip.audioEffects, denoise: input("audio-denoise").checked }, clip.length) });
  if (input("audio-denoise").checked) status(t("denoiseExport"));
};
for (const tile of document.querySelectorAll<HTMLButtonElement>("[data-effect]")) {
  const effect = tile.dataset.effect as EffectKind;
  tile.onpointerdown = (event) => startDrag(event, { type: "effect", effect });
  tile.onclick = () => {
    const clip = selectedClip();
    if (clip) applyEffect(clip, effect);
    else status(t("effectHint"));
  };
}
for (const key of fadeKeys) {
  const control = input("clip-" + key);
  control.onchange = () => {
    const clip = selectedClip();
    if (!clip || !Number.isFinite(control.valueAsNumber)) { renderInspector(); return; }
    const frames = clamp(Math.round(control.valueAsNumber * FPS), 0, clip.length - 1);
    editClip({ [key]: frames || undefined });
    renderInspector();
  };
}
button("morph-tool").onpointerdown = (event) => startDrag(event, { type: "morph" });
button("morph-tool").onclick = () => addMorph(selectedClip(), playhead);
input("morph-length").onchange = () => {
  const clip = selectedClip();
  const seconds = input("morph-length").valueAsNumber;
  if (!clip?.morph || !Number.isFinite(seconds)) { renderInspector(); return; }
  const { morph } = clip;
  const frames = clamp(Math.round(seconds * FPS), Math.max(1, morph.keys[morph.keys.length - 1]?.frame ?? 0),
    Math.min(LIMIT - Math.max(0, morph.start), Math.max(morph.frames, clip.length - morph.start)));
  editClip({ morph: { ...morph, frames } });
  renderInspector();
};
select("morph-points").onchange = () => {
  const clip = selectedClip();
  if (!clip?.morph) return;
  const value = select("morph-points").value;
  const key = value === "" ? undefined : Number(value);
  morphSelection = { id: clip.id, key };
  showProgram();
  if (key !== undefined) seek(clamp(clip.start + clip.morph.start + key, clip.start, clip.start + clip.length - 1));
};
function removeMorph(point: boolean) {
  const clip = selectedClip();
  if (!clip?.morph) return;
  const key = morphSelection?.id === clip.id ? morphSelection.key : undefined;
  if (point && key === undefined) return;
  morphSelection = point ? { id: clip.id } : undefined;
  editClip({ morph: point ? { ...clip.morph, keys: clip.morph.keys.filter(item => item.frame !== key) } : undefined });
}
button("morph-remove-point").onclick = () => removeMorph(true);
button("morph-remove").onclick = () => removeMorph(false);

input("clip-rotation").onchange = () => {
  const value = input("clip-rotation").valueAsNumber;
  if (Number.isFinite(value)) editFraming({ rotation: normalizeRotation(value) || undefined });
  renderInspector();
};
for (const side of cropSides) {
  const control = input("crop-" + side);
  control.onchange = () => {
    const clip = selectedClip();
    if (clip && Number.isFinite(control.valueAsNumber)) {
      const crop = !sourcePreview && !playing && morphOffset(clip, playhead) !== undefined ?
        morphPose(clip, playhead, 1).crop : clip.crop;
      editFraming({ crop: setClipCrop(setCrop(crop, side, control.valueAsNumber * 100)) });
    }
    renderInspector();
  };
}
button("reset-framing").onclick = () => editFraming({ crop: undefined, rotation: undefined });
select("motion-keyframes").onchange = () => {
  const keys = select("motion-keyframes");
  if (keys.value) seek(Number(keys.value));
  keys.value = "";
};
el<HTMLFormElement>("motion-form").onsubmit = (event) => {
  event.preventDefault();
  const clip = selectedClip();
  const media = findMedia(clip?.mediaId);
  if (!clip || !media || sourcePreview || playing || playhead < clip.start || playhead >= clip.start + clip.length) return;
  const base = defaultTransform(media);
  const transform = structuredClone(clip.transform ?? base);
  const offset = morphOffset(clip, playhead);
  const pose = morphPose(clip, playhead, base.sx.initial);
  const time = Math.max(0, motionTime(clip, playhead));
  for (const axis of motionAxes) {
    const control = input("motion-" + axis);
    if (!control.checkValidity() || !Number.isFinite(control.valueAsNumber)) return;
    const current = offset === undefined ? curveValue(transform[axis], time) : pose[axis];
    const scale = axis.startsWith("s") ? 100 : 1;
    const value = Number((current * scale).toFixed(4)) === control.valueAsNumber ? current : control.valueAsNumber / scale;
    if (offset !== undefined) {
      pose[axis] = value;
      continue;
    }
    transform[axis] = withKeyframe(transform[axis], time, value);
    if (transform[axis].steps.length > MAX_KEYFRAMES) { status(t("keyframeLimit"), true); return; }
  }
  if (offset !== undefined) {
    const draft = morphChange(clip, offset, morphPose(clip, playhead, base.sx.initial), pose);
    if (!draft) return;
    editClip(draft);
  } else editClip({ transform });
  status(t("keyframeSaved"));
};
button("reset-motion").onclick = () => editClip({ transform: undefined, transformOffset: undefined });
select("clip-track").onchange = () => editClip({ track: Number(select("clip-track").value) });
button("split").onclick = splitSelected;
button("delete").onclick = deleteSelected;
button("detach-audio").onclick = () => detachAudio(selectedClip());
button("undo").onclick = () => undoRedo(true);
button("redo").onclick = () => undoRedo(false);
button("play").onclick = play;
button("first").onclick = () => seek(0);
function closeMenu() { el("context-menu").hidden = true; }
function placeContextMenu(anchor: { x: number; y: number }) {
  const menu = el("context-menu");
  menu.hidden = false;
  menu.style.left = Math.max(4, Math.min(anchor.x, innerWidth - menu.offsetWidth - 4)) + "px";
  menu.style.top = Math.max(4, Math.min(anchor.y, innerHeight - menu.offsetHeight - 4)) + "px";
  const first = [...menu.querySelectorAll<HTMLButtonElement>("button")].find((item) => !item.hidden && !item.disabled);
  first?.focus();
}
function setMenuScope(scope: "clip" | "track" | "media") {
  for (const id of ["menu-clip-copy", "menu-clip-cut", "menu-clip-paste", "menu-cut-gap", "menu-cut-ripple"]) button(id).hidden = scope !== "clip";
  if (scope !== "clip") button("menu-detach-audio").hidden = true;
  for (const id of ["menu-track-up", "menu-track-down", "menu-track-duplicate", "menu-track-delete"]) button(id).hidden = scope !== "track";
  button("menu-media-remove-unused").hidden = scope !== "media";
}
function removeUnusedMedia() {
  const used = new Set(project.clips.map((clip) => clip.mediaId));
  const count = project.media.filter((media) => !used.has(media.id)).length;
  if (!count) { status(t("noUnusedMedia")); return; }
  remember();
  project.media = project.media.filter((media) => used.has(media.id));
  if (!previewMedia()) sourcePreview = undefined;
  afterEdit();
  status(t("unusedRemoved").replace("{count}", String(count)));
}
button("remove-unused").onclick = removeUnusedMedia;
button("menu-media-remove-unused").onclick = () => { closeMenu(); removeUnusedMedia(); };
el("pane-media").addEventListener("contextmenu", (event) => {
  event.preventDefault();
  const target = event.target as HTMLElement;
  setMenuScope("media");
  button("menu-media-remove-unused").disabled = busy || !project.media.length;
  placeContextMenu(event.clientX || event.clientY ? { x: event.clientX, y: event.clientY }
    : (({ left, bottom }) => ({ x: left, y: bottom }))(target.getBoundingClientRect()));
});
function openTrackMenu(index: number, anchor: { x: number; y: number }) {
  setMenuScope("track");
  const up = button("menu-track-up");
  const down = button("menu-track-down");
  const dup = button("menu-track-duplicate");
  const del = button("menu-track-delete");
  up.disabled = busy || index <= 0;
  down.disabled = busy || index >= project.muted.length - 1;
  dup.disabled = busy;
  del.disabled = busy || project.muted.length <= 1;
  up.onclick = () => { closeMenu(); moveTrack(index, index - 1); };
  down.onclick = () => { closeMenu(); moveTrack(index, index + 1); };
  dup.onclick = () => { closeMenu(); duplicateTrack(index); };
  del.onclick = () => { closeMenu(); deleteTrack(index); };
  placeContextMenu(anchor);
}
el("timeline-scroll").addEventListener("contextmenu", (event) => {
  event.preventDefault();
  const target = event.target as HTMLElement;
  // Keyboard-opened menus report (0, 0); anchor those to the focused element instead.
  const anchor = event.clientX || event.clientY ? { x: event.clientX, y: event.clientY }
    : (({ left, bottom }) => ({ x: left, y: bottom }))(target.getBoundingClientRect());
  const trackLabel = target.closest<HTMLElement>(".track-label");
  if (trackLabel) {
    openTrackMenu(Number(trackLabel.dataset.trackLabel), anchor);
    return;
  }
  setMenuScope("clip");
  const disabled = !activeRange();
  const row = target.closest<HTMLElement>(".track[data-track]");
  const clipIdHit = target.closest<HTMLElement>(".clip")?.dataset.clip;
  const hitClip = project.clips.find(item => item.id === clipIdHit);
  const clip = hitClip ?? selectedClip();
  const copyBtn = button("menu-clip-copy");
  const cutBtn = button("menu-clip-cut");
  const pasteBtn = button("menu-clip-paste");
  copyBtn.disabled = cutBtn.disabled = busy || !clip;
  pasteBtn.disabled = busy || !clipClipboard;
  copyBtn.onclick = () => { closeMenu(); copySelected(clip); };
  cutBtn.onclick = () => { closeMenu(); cutSelected(clip); };
  pasteBtn.onclick = () => {
    closeMenu();
    pasteClip(row ? rowTrack(row) : undefined, !hitClip && row ? timelineFrame(anchor.x) : undefined);
  };
  const detach = button("menu-detach-audio");
  detach.hidden = !canDetachAudio(hitClip);
  detach.disabled = busy;
  detach.onclick = () => { closeMenu(); detachAudio(hitClip); };
  button("menu-cut-gap").disabled = button("menu-cut-ripple").disabled = disabled;
  placeContextMenu(anchor);
});
button("menu-cut-gap").onclick = () => { closeMenu(); cutRange(false); };
button("menu-cut-ripple").onclick = () => { closeMenu(); cutRange(true); };
document.addEventListener("pointerdown", (event) => {
  if (!el("context-menu").hidden && !el("context-menu").contains(event.target as Node)) closeMenu();
}, true);
window.addEventListener("blur", closeMenu);
// Double-clicking inside the range (or on the playhead) collapses the handles back beside the playhead.
el("time-grid").addEventListener("dblclick", (event) => {
  const range = activeRange();
  const frame = timelineFrame(event.clientX);
  if (range && frame >= range[0] && frame <= range[1]) clearRange();
});
function clipNavigationStops() {
  let previous: number | undefined;
  let next: number | undefined;
  if (previewMedia()) return { previous, next };
  for (const clip of project.clips) {
    const points = [clip.start, clip.start + clip.length - 1];
    const span = morphSpan(clip);
    if (span) points.push(clip.start + span.start, clip.start + span.end);
    for (const frame of points) {
      if (frame < playhead && (previous === undefined || frame > previous)) previous = frame;
      if (frame > playhead && (next === undefined || frame < next)) next = frame;
    }
  }
  return { previous, next };
}
function seekClipPoint(forward: boolean) {
  const { previous, next } = clipNavigationStops();
  const frame = forward ? next : previous;
  if (frame !== undefined) seek(frame);
}
button("clip-head").onclick = () => seekClipPoint(false);
button("clip-tail").onclick = () => seekClipPoint(true);
button("back").onclick = () => seek(currentHead() - 1);
button("forward").onclick = () => seek(currentHead() + 1);
button("last").onclick = () => seek(shownDuration());
input("preview-volume").oninput = () => { monitorVolume = input("preview-volume").valueAsNumber / 100; updateViewer(false); };
const zoom = input("zoom");
const manualMinZoom = Number(zoom.min);
function updateZoomButtons() {
  button("zoom-out").disabled = scale <= Number(zoom.min) + 1e-6;
  button("zoom-in").disabled = scale >= Number(zoom.max) - 1e-6;
}
function setZoom(next: number) {
  scale = clamp(next, Number(zoom.min), Number(zoom.max));
  zoom.value = String(scale);
  updateZoomButtons();
  renderTimeline();
  updateViewer(false);
}
zoom.oninput = () => setZoom(zoom.valueAsNumber);
button("zoom-out").onclick = () => setZoom(Math.min(scale / 1.25, scale - 1));
button("zoom-in").onclick = () => setZoom(Math.max(scale * 1.25, scale + 1));
button("zoom-fit").onclick = () => {
  const end = Math.max(duration(project.clips), playhead);
  const width = timelineViewWidth();
  if (!end || width <= 2) return;
  scale = Math.min(Number(zoom.max), (width - timelineMargin(width) - 1) * FPS / end);
  zoom.min = String(Math.min(manualMinZoom, scale));
  zoom.value = String(scale);
  updateZoomButtons();
  renderTimeline();
  el("timeline-scroll").scrollLeft = 0;
  updateViewer(false);
};
for (const id of timelineHandles) {
  const control = button(id);
  let grabOffset = 0;
  control.onpointerdown = (event) => {
    if (event.button !== 0 || !event.isPrimary) return;
    event.stopPropagation();
    const { frame } = timelineHandleBounds(id, duration(project.clips));
    grabOffset = event.clientX - el("time-grid").getBoundingClientRect().left - frame * scale / FPS;
    control.setPointerCapture(event.pointerId);
    if (id === "playhead-handle") {
      document.documentElement.classList.add("playhead-dragging");
      showProgram();
    }
  };
  control.onpointermove = (event) => {
    if (!control.hasPointerCapture(event.pointerId)) return;
    const x = event.clientX - grabOffset;
    if (id === "playhead-handle") {
      playhead = playheadFrame(x, event.altKey);
      updateViewer(true);
    } else {
      const end = duration(project.clips);
      moveRangeHandle(id, timelineFrame(x, end), end);
    }
  };
  control.onlostpointercapture = () => {
    if (id === "playhead-handle") document.documentElement.classList.remove("playhead-dragging");
    else clearCollapsedRange();
  };
  control.onkeydown = (event) => {
    const end = duration(project.clips);
    const { frame, min, max } = timelineHandleBounds(id, end);
    let next: number;
    switch (event.key) {
      case "ArrowLeft":
      case "ArrowDown": next = frame - 1; break;
      case "ArrowRight":
      case "ArrowUp": next = frame + 1; break;
      case "Home": next = min; break;
      case "End": next = id === "playhead-handle" ? end : max; break;
      default: return;
    }
    event.preventDefault();
    if (id === "playhead-handle") {
      playhead = clamp(next, min, max);
      showProgram();
    } else {
      moveRangeHandle(id, next, end);
      clearCollapsedRange();
    }
  };
}
el("ruler").onpointerdown = (event) => {
  if (event.button !== 0) return;
  const ruler = el("ruler");
  ruler.setPointerCapture(event.pointerId);
  playhead = playheadFrame(event.clientX, event.altKey);
  showProgram();
};
el("ruler").onpointermove = (event) => {
  if (el("ruler").hasPointerCapture(event.pointerId)) {
    playhead = playheadFrame(event.clientX, event.altKey);
    updateViewer(true);
  }
};
button("add-track").onclick = () => {
  remember();
  insertTrackSlots(project.muted.length, ["active"]);
  render();
};
function watchPlayer(player: HTMLMediaElement) {
  player.addEventListener("loadedmetadata", () => { if (player.isConnected && cutWaitStarted === undefined) updateViewer(true); });
  player.addEventListener("canplay", () => { if (player.isConnected && playing && cutWaitStarted === undefined) updateViewer(false); });
  player.addEventListener("error", () => {
    const source = player.getAttribute("src");
    if (source && !previewErrors.has(source)) {
      previewErrors.add(source);
      status(t("previewFailed"), true);
    }
  });
}
const screen = el("screen");
// Canvas zoom is relative to the fitted size and changes the real width; the pan is a translate offset.
// getBoundingClientRect includes both, so pointer math on the screen rect stays valid.
const viewer = screen.parentElement!;
let canvasZoom = 1, panX = 0, panY = 0;
const [MIN_CANVAS_ZOOM, MAX_CANVAS_ZOOM] = [.1, 16];
function setCanvasPan(x: number, y: number) {
  const area = viewer.getBoundingClientRect(), box = screen.getBoundingClientRect();
  // Keep at least 40 px of the canvas inside the viewer so it cannot be lost.
  const limit = (outer: number, inner: number) => Math.max(0, (outer + inner) / 2 - 40);
  panX = clamp(x, -limit(area.width, box.width), limit(area.width, box.width));
  panY = clamp(y, -limit(area.height, box.height), limit(area.height, box.height));
  screen.style.setProperty("--pan-x", panX + "px");
  screen.style.setProperty("--pan-y", panY + "px");
}
function setCanvasZoom(next: number, x?: number, y?: number) {
  const before = screen.getBoundingClientRect(), area = viewer.getBoundingClientRect();
  x ??= area.left + area.width / 2;
  y ??= area.top + area.height / 2;
  const fx = (x - before.left) / before.width, fy = (y - before.top) / before.height;
  canvasZoom = clamp(next, MIN_CANVAS_ZOOM, MAX_CANVAS_ZOOM);
  screen.style.setProperty("--canvas-zoom", String(canvasZoom));
  const after = screen.getBoundingClientRect();
  setCanvasPan(panX + x - after.left - fx * after.width, panY + y - after.top - fy * after.height);
  button("canvas-zoom-fit").textContent = Math.round(canvasZoom * 100) + "%";
  button("canvas-zoom-out").disabled = canvasZoom <= MIN_CANVAS_ZOOM + 1e-6;
  button("canvas-zoom-in").disabled = canvasZoom >= MAX_CANVAS_ZOOM - 1e-6;
}
button("canvas-zoom-out").onclick = () => setCanvasZoom(canvasZoom / 1.25);
button("canvas-zoom-in").onclick = () => setCanvasZoom(canvasZoom * 1.25);
button("canvas-zoom-fit").onclick = () => { setCanvasPan(0, 0); setCanvasZoom(1); };
// Ctrl/Cmd+wheel and trackpad pinch (reported as ctrl+wheel) zoom around the pointer; a plain wheel pans.
viewer.addEventListener("wheel", (event) => {
  event.preventDefault();
  const unit = event.deltaMode ? 16 : 1;
  if (event.ctrlKey || event.metaKey) {
    setCanvasZoom(canvasZoom * Math.exp(-event.deltaY * unit * .002), event.clientX, event.clientY);
  } else if (event.shiftKey && !event.deltaX) {
    setCanvasPan(panX - event.deltaY * unit, panY);
  } else {
    setCanvasPan(panX - event.deltaX * unit, panY - event.deltaY * unit);
  }
}, { passive: false });
// Canvas snap grid (2×2..5×5, always keeping center line) and dashed overlay.
const SNAP_GRID_KEY = "capstudio.snapGrid";
const SHOW_GRID_KEY = "capstudio.showGrid";
function parseSnapGrid(raw: string | null): SnapGrid {
  const n = Number(raw);
  return (SNAP_GRID_OPTIONS as readonly number[]).includes(n) ? (n as SnapGrid) : 2;
}
let snapGrid: SnapGrid = parseSnapGrid(localStorage.getItem(SNAP_GRID_KEY));
let showGrid = localStorage.getItem(SHOW_GRID_KEY) !== "false";
function renderCanvasGrid() {
  const grid = el("canvas-grid");
  grid.hidden = !showGrid;
  button("canvas-grid-toggle").setAttribute("aria-pressed", String(showGrid));
  select("canvas-grid-size").value = String(snapGrid);
  if (!showGrid) { grid.replaceChildren(); return; }
  const lines = snapLines(100, snapGrid).filter((value) => Math.abs(value) < 49.9);
  const nodes: HTMLElement[] = [];
  for (const axis of ["x", "y"] as const) {
    for (const value of lines) {
      const line = document.createElement("span");
      line.className = `canvas-grid-line ${axis}`;
      if (value === 0) line.setAttribute("data-center", "");
      line.style[axis === "x" ? "left" : "top"] = `${50 + value}%`;
      nodes.push(line);
    }
  }
  grid.replaceChildren(...nodes);
}
button("canvas-grid-toggle").onclick = () => {
  showGrid = !showGrid;
  localStorage.setItem(SHOW_GRID_KEY, String(showGrid));
  renderCanvasGrid();
};
select("canvas-grid-size").onchange = () => {
  snapGrid = parseSnapGrid(select("canvas-grid-size").value);
  localStorage.setItem(SNAP_GRID_KEY, String(snapGrid));
  if (!showGrid) {
    showGrid = true;
    localStorage.setItem(SHOW_GRID_KEY, "true");
  }
  renderCanvasGrid();
};
renderCanvasGrid();

// Moving objects and moving the view are separate: the left button pans only in pan mode; the middle button always pans.
let panMode = false;
button("canvas-pan").onclick = () => {
  panMode = !panMode;
  button("canvas-pan").setAttribute("aria-pressed", String(panMode));
  viewer.toggleAttribute("data-pan", panMode);
  screen.removeAttribute("data-movable");
};
viewer.addEventListener("pointerdown", (event) => {
  if (!event.isPrimary || canvasDrag || !(event.button === 1 || (event.button === 0 && panMode))) return;
  event.preventDefault();
  const start = { x: event.clientX - panX, y: event.clientY - panY };
  viewer.setPointerCapture(event.pointerId);
  viewer.setAttribute("data-panning", "");
  const move = (e: PointerEvent) => setCanvasPan(e.clientX - start.x, e.clientY - start.y);
  const end = () => {
    viewer.removeAttribute("data-panning");
    viewer.removeEventListener("pointermove", move);
    viewer.removeEventListener("pointerup", end);
    viewer.removeEventListener("pointercancel", end);
  };
  viewer.addEventListener("pointermove", move);
  viewer.addEventListener("pointerup", end);
  viewer.addEventListener("pointercancel", end);
});
function nudgeSelectedCanvasItems(dx: number, dy: number) {
  if (busy || playing || sourcePreview) return;
  const items = selectedCanvasItems();
  if (!items.length) return;
  const updates: { clip: Clip; next: Clip }[] = [];
  for (const item of items) {
    const change = canvasTransform(item, {
      x: clamp(item.pose.x + dx, -16_384, 16_384),
      y: clamp(item.pose.y + dy, -16_384, 16_384),
    });
    if (!change) continue;
    const next = { ...item.clip, ...change };
    if (JSON.stringify(item.clip) !== JSON.stringify(next)) updates.push({ clip: item.clip, next });
  }
  if (!updates.length) return;
  remember();
  for (const { clip, next } of updates) Object.assign(clip, next);
  afterEdit();
  status(t("ready"));
}

function alignSelectedCanvasItems(action: AlignAction) {
  if (busy || playing || sourcePreview) return;
  const items = selectedCanvasItems();
  if (items.length < 2) return;
  if ((action === "distribute-h" || action === "distribute-v") && items.length < 3) return;
  const deltas = computeAlignDeltas(
    items.map((item) => ({ id: item.clip.id, box: poseBox(item.pose, canvasBounds(item)) })),
    action,
  );
  const updates: { clip: Clip; next: Clip }[] = [];
  for (const item of items) {
    const delta = deltas.get(item.clip.id);
    if (!delta || (Math.abs(delta.x) < 1e-6 && Math.abs(delta.y) < 1e-6)) continue;
    const change = canvasTransform(item, {
      x: clamp(item.pose.x + delta.x, -16_384, 16_384),
      y: clamp(item.pose.y + delta.y, -16_384, 16_384),
    });
    if (!change) continue;
    const next = { ...item.clip, ...change };
    if (JSON.stringify(item.clip) !== JSON.stringify(next)) updates.push({ clip: item.clip, next });
  }
  if (!updates.length) return;
  remember();
  for (const { clip, next } of updates) Object.assign(clip, next);
  afterEdit();
  status(t("ready"));
}

el("canvas-align").addEventListener("pointerdown", (event) => event.stopPropagation());
for (const btn of el("canvas-align").querySelectorAll<HTMLButtonElement>("button[data-align]")) {
  btn.onclick = () => alignSelectedCanvasItems(btn.dataset.align as AlignAction);
}

screen.onpointerdown = (event) => {
  if (event.button !== 0 || !event.isPrimary || busy || sourcePreview || canvasDrag || panMode) return;
  const grip = (event.target as HTMLElement).dataset.canvasHandle as CanvasGrip | undefined;
  const point = monitorPoint(event);
  const item = grip ? selectedCanvasItem() : hitCanvas(point);
  const toggle = !grip && (event.shiftKey || event.metaKey || event.ctrlKey);
  if (!item) {
    if (!toggle && (selection || multi.size)) { multi = new Set(); selection = undefined; render(); }
    return;
  }
  event.preventDefault();
  screen.focus({ preventScroll: true });
  stop();
  if (toggle) {
    const ids = selectedIds();
    if (ids.has(item.clip.id)) ids.delete(item.clip.id);
    else ids.add(item.clip.id);
    cropMode = undefined;
    selectClips(ids, ids.has(item.clip.id) ? item.clip.id : selection === item.clip.id ? undefined : selection);
    return;
  }
  if (selection !== item.clip.id || multi.size > 1) {
    multi = new Set([item.clip.id]);
    selection = item.clip.id;
    cropMode = undefined;
    renderTimeline();
    renderInspector();
    updateControls();
  }
  canvasDrag = { item, bounds: canvasBounds(item), point, pointer: event.pointerId, grip: grip ?? "move" };
  screen.setPointerCapture(event.pointerId);
  updateViewer(false);
};
screen.onpointermove = (event) => {
  const point = monitorPoint(event);
  if (!canvasDrag) {
    screen.toggleAttribute("data-movable", !busy && !sourcePreview && !panMode && Boolean(hitCanvas(point)));
    return;
  }
  if (canvasDrag.pointer !== event.pointerId) return;
  if (canvasDrag.grip === "tail") {
    const media = findMedia(canvasDrag.item.clip.mediaId);
    if (!media?.graphic || media.graphic.kind !== "callout" || media.graphic.layout) return;
    const local = sourcePoint(canvasDrag.item.pose, point);
    const nextTail: [number, number] = [
      clamp(Math.round(local.x * graphicWidth), 16, graphicWidth - 16),
      clamp(Math.round(local.y * graphicHeight), 16, graphicHeight - 16),
    ];
    canvasDrag.tail = nextTail;
    const previewPng = graphicPng({ ...media.graphic, tailX: nextTail[0], tailY: nextTail[1] }, media);
    if (previewPng) layers[canvasDrag.item.clip.track].image.src = "data:image/png;base64," + previewPng;
    refreshCanvasSelection();
    return;
  }
  const units = canvasSize()[0] / screen.getBoundingClientRect().width;
  if (!canvasDrag.change && Math.hypot(point.x - canvasDrag.point.x, point.y - canvasDrag.point.y) < 3 * units) return;
  // Holding Alt (Option) turns snapping off for fine placement.
  canvasDrag.change = changeCanvas(canvasDrag, point, event.shiftKey, event.altKey ? 0 : 8 * units);
  screen.toggleAttribute("data-dragging", canvasDrag.grip === "move" && Boolean(canvasDrag.change));
  updateViewer(false);
};
function endCanvasDrag(commit: boolean) {
  const drag = canvasDrag;
  if (!drag) return;
  canvasDrag = undefined;
  showSnapGuides();
  screen.removeAttribute("data-dragging");
  if (screen.hasPointerCapture(drag.pointer)) screen.releasePointerCapture(drag.pointer);
  if (drag.grip === "tail") {
    const media = findMedia(drag.item.clip.mediaId);
    if (commit && drag.tail && media?.graphic?.kind === "callout" && !media.graphic.layout) {
      const nextGraphic: Graphic = { ...media.graphic, tailX: drag.tail[0], tailY: drag.tail[1] };
      if (JSON.stringify(nextGraphic) !== JSON.stringify(media.graphic)) {
        const objectPng = graphicPng(nextGraphic, media);
        if (objectPng) {
          remember();
          Object.assign(media, { graphic: nextGraphic, objectPng });
          afterEdit();
          return;
        }
      }
    }
    updateViewer(false);
    return;
  }
  if (commit && drag.change && selectedClip() === drag.item.clip) editClip(drag.change);
  updateViewer(false);
}
screen.onpointerup = (event) => { if (canvasDrag?.pointer === event.pointerId) endCanvasDrag(true); };
screen.onlostpointercapture = (event) => { if (canvasDrag?.pointer === event.pointerId) endCanvasDrag(false); };
function hasTransform(clip?: Clip) {
  const media = findMedia(clip?.mediaId);
  if (!clip || !media || !visualClip(clip)) return false;
  const offset = !sourcePreview && !playing ? morphOffset(clip, playhead) : undefined;
  if (offset !== undefined) {
    const base = originalPose(media);
    return poseDiffers(morphPose(clip, playhead, base.sx), base);
  }
  return Boolean(clip.transform || clip.rotation || clip.crop);
}

function resetTransform() {
  const clip = selectedClip();
  const media = findMedia(clip?.mediaId);
  if (busy || !clip || !media || !visualClip(clip) || !hasTransform(clip)) return;
  stop();
  cropMode = undefined;
  const offset = !sourcePreview && !playing ? morphOffset(clip, playhead) : undefined;
  if (offset !== undefined) {
    const base = originalPose(media);
    const draft = morphChange(clip, offset, morphPose(clip, playhead, base.sx), base);
    if (!draft) return;
    morphSelection = { id: clip.id, key: offset };
    editClip(draft);
  } else {
    morphSelection = undefined;
    editClip({ transform: undefined, transformOffset: undefined, crop: undefined, rotation: undefined });
  }
  status(t("transformReset"));
}

button("canvas-reset").onclick = button("reset-transform").onclick = resetTransform;
button("canvas-crop").onclick = () => {
  cropMode = cropMode === selection ? undefined : selection;
  refreshCanvasSelection();
};
new ResizeObserver(refreshCanvasSelection).observe(screen);

const editorSplit = el("editor-split");
const editorMain = editorSplit.parentElement!;
const TIMELINE_HEIGHT_KEY = "capstudio.timelineHeight";
function timelineHeightBounds() {
  return { min: 130, max: Math.max(130, Math.floor(editorMain.getBoundingClientRect().height - editorSplit.offsetHeight - 180)) };
}
function applyTimelineHeight(height: number | undefined, save = false) {
  if (height === undefined) {
    editorMain.style.removeProperty("--timeline-height");
    editorSplit.removeAttribute("aria-valuenow");
    if (save) localStorage.removeItem(TIMELINE_HEIGHT_KEY);
    return;
  }
  const { min, max } = timelineHeightBounds();
  const clamped = clamp(Math.round(height), min, max);
  editorMain.style.setProperty("--timeline-height", clamped + "px");
  editorSplit.ariaValueMin = String(min);
  editorSplit.ariaValueMax = String(max);
  editorSplit.ariaValueNow = String(clamped);
  if (save) localStorage.setItem(TIMELINE_HEIGHT_KEY, String(clamped));
}
const savedTimelineHeight = Number(localStorage.getItem(TIMELINE_HEIGHT_KEY));
if (Number.isFinite(savedTimelineHeight) && savedTimelineHeight >= 130) {
  editorMain.style.setProperty("--timeline-height", Math.round(savedTimelineHeight) + "px");
  editorSplit.ariaValueNow = String(Math.round(savedTimelineHeight));
}
let splitPointer: number | undefined;
editorSplit.onpointerdown = (event) => {
  if (event.button !== 0 || !event.isPrimary) return;
  event.preventDefault();
  splitPointer = event.pointerId;
  editorSplit.classList.add("dragging");
  editorSplit.setPointerCapture(event.pointerId);
};
editorSplit.onpointermove = (event) => {
  if (splitPointer !== event.pointerId) return;
  const bottom = editorMain.getBoundingClientRect().bottom;
  applyTimelineHeight(bottom - event.clientY - editorSplit.offsetHeight / 2, true);
};
function endEditorSplit(event: PointerEvent) {
  if (splitPointer !== event.pointerId) return;
  splitPointer = undefined;
  editorSplit.classList.remove("dragging");
  if (editorSplit.hasPointerCapture(event.pointerId)) editorSplit.releasePointerCapture(event.pointerId);
}
editorSplit.onpointerup = editorSplit.onlostpointercapture = endEditorSplit;
editorSplit.ondblclick = () => applyTimelineHeight(undefined, true);
editorSplit.onkeydown = (event) => {
  const step = event.shiftKey ? 64 : 24;
  if (event.key !== "ArrowUp" && event.key !== "ArrowDown") return;
  event.preventDefault();
  const current = el("timeline-scroll").parentElement!.getBoundingClientRect().height;
  applyTimelineHeight(current + (event.key === "ArrowUp" ? step : -step), true);
};

new ResizeObserver(() => { renderTimeline(); updateViewer(false); }).observe(el("timeline-scroll"));
const clipboardEditable = (target: EventTarget | null) =>
  (target instanceof Element && Boolean(target.closest("input, select, textarea, [contenteditable]"))) || Boolean(window.getSelection()?.toString());
document.addEventListener("keydown", (event) => {
  if (document.querySelector("dialog[open]")) return;
  if (canvasDrag) {
    if (event.key === "Escape") endCanvasDrag(false);
    return;
  }
  if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === "s") {
    event.preventDefault();
    button("save").click();
    return;
  }
  if (!el("context-menu").hidden && event.key === "Escape") { closeMenu(); return; }
  if ((event.metaKey || event.ctrlKey) && !event.altKey && !clipboardEditable(event.target)) {
    if (event.code === "KeyC" && selectedClip()) { event.preventDefault(); copySelected(); return; }
    if (event.code === "KeyX" && selectedClip()) { event.preventDefault(); cutSelected(); return; }
    if (event.code === "KeyV" && clipClipboard) { event.preventDefault(); pasteClip(); return; }
    if (event.code === "KeyA" && project.clips.length) { event.preventDefault(); selectClips(project.clips.map((clip) => clip.id), selection); return; }
  }
  const focused = event.target as HTMLElement;
  if ((event.key === "Delete" || event.key === "Backspace") && !focused.closest("input, select, textarea") &&
      morphSelection?.id === selection && selectedClip()?.morph) {
    event.preventDefault();
    removeMorph(morphSelection!.key !== undefined);
    return;
  }
  // Range edits also work while a timeline button has focus; they have no button default to override.
  if (!(event.target as HTMLElement).closest("input, select, textarea")) {
    if (event.altKey && event.code === "KeyX") { event.preventDefault(); cutRange(true); return; }
    if ((event.key === "Delete" || event.key === "Backspace") && activeRange()) { event.preventDefault(); cutRange(false); return; }
  }
  if ((event.target as HTMLElement).closest("input, select, textarea, button")) return;
  if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === "z") {
    event.preventDefault();
    undoRedo(!event.shiftKey);
  } else if (event.key === " ") {
    event.preventDefault();
    play();
  } else if (document.activeElement === el("screen") && !playing && !sourcePreview && !busy &&
      ["ArrowLeft", "ArrowRight", "ArrowUp", "ArrowDown"].includes(event.key) && selectedCanvasItems().length) {
    event.preventDefault();
    const step = event.shiftKey ? 10 : 1;
    const dx = event.key === "ArrowLeft" ? -step : event.key === "ArrowRight" ? step : 0;
    const dy = event.key === "ArrowUp" ? -step : event.key === "ArrowDown" ? step : 0;
    nudgeSelectedCanvasItems(dx, dy);
  } else if (["ArrowLeft", "ArrowRight"].includes(event.key)) {
    event.preventDefault();
    seek(currentHead() + (event.key === "ArrowLeft" ? -1 : 1));
  } else if (event.key === "Delete" || event.key === "Backspace") {
    event.preventDefault();
    deleteSelected();
  } else if (event.key.toLowerCase() === "s") {
    splitSelected();
  }
});
let closing = false;
void listen("close-requested", async () => {
  if (closing || busy) return;
  closing = true;
  try {
    if (await canDiscard()) await invoke("quit_app");
  } finally { closing = false; }
}).catch(() => undefined);
document.addEventListener("copy", (event) => {
  if (document.querySelector("dialog[open]") || clipboardEditable(event.target) || !selectedClip()) return;
  event.preventDefault();
  copySelected();
});
document.addEventListener("cut", (event) => {
  if (document.querySelector("dialog[open]") || clipboardEditable(event.target) || !selectedClip()) return;
  event.preventDefault();
  cutSelected();
});
document.addEventListener("paste", (event) => {
  if (document.querySelector("dialog[open]") || clipboardEditable(event.target) || !clipClipboard) return;
  event.preventDefault();
  pasteClip();
});
const modLabel = /Mac|iPhone|iPad/i.test(navigator.platform) ? "⌘" : "Ctrl+";
for (const kbd of document.querySelectorAll<HTMLElement>("#context-menu kbd[data-mod-key]")) {
  kbd.textContent = modLabel + kbd.dataset.modKey;
}
render();
recordingUI();
status(t("ready"));

async function recoverUnsaved() {
  const recovered = await invoke<Project | null>("read_recovery").catch(() => null);
  if (!recovered) return;
  const accept = await invoke<boolean>("confirm_choice",
    { message: t("recoverAsk"), ok: t("recover"), cancel: t("discardRecovery") }).catch(() => false);
  if (!accept) { await invoke("discard_recovery"); return; }
  await invoke("accept_recovery");
  setProject(recovered);
  dirty = true;
  updateDirty();
  status(t(recovered.media.some((media) => media.missing) ? "missing" : "recovered"), recovered.media.some((media) => media.missing));
}

let autosaved = "";
window.setInterval(() => {
  if (!dirty || busy || recordStarted) return;
  const snapshot = JSON.stringify(project);
  if (snapshot === autosaved) return;
  void invoke("write_recovery", { project }).then(() => { autosaved = snapshot; }).catch(() => undefined);
}, 60_000);

void (async () => {
  await recoverUnsaved();
  if (!await invoke<boolean>("media_engine_ready").catch(() => true)) {
    if (el("status").textContent === t("ready")) status(t("needEngine"));
    void showEngineDialog();
  }
})();
