import type { Graphic } from "./graphics";
import { validTransitionChoice } from "./transitions";

export const FPS = 30;
export const LIMIT = 24 * 60 * 60 * FPS;
export const TRACKS = 3;
export const MAX_KEYFRAMES = 128;
export const MAX_SCALE = 7680;
export type Kind = "video" | "image" | "audio" | "object" | "cursor";

export function isStill(kind: Kind): boolean {
  return kind === "image" || kind === "object";
}

export interface Media {
  graphic?: Graphic;
  cursorEvents?: { ns: number; x: number; y: number; visible: boolean; buttons: number }[];
  id: string; name: string; path: string; kind: Kind; frames: number;
  width: number; height: number; audio: boolean; alpha?: boolean; missing: boolean; thumbnail?: string; waveform?: string; objectPng?: string;
  group?: MediaGroup;
  camtasiaStream?: "default" | "video" | { audio: number } | { videoAudio: number };
}
/** Membership in a recording archive; `offset` (frames) and `order` (track) keep the members in sync. */
export type MediaGroup = { id: string; name: string; archive: string; offset: number; order: number };
export type Curve = { initial: number; steps: { start: number; end: number; value: number }[] };
export type Transform = { x: Curve; y: Curve; sx: Curve; sy: Curve };
export const motionAxes = ["x", "y", "sx", "sy"] as const;

export function curveValue(curve: Curve, seconds: number): number {
  let previous = curve.initial;
  for (const step of curve.steps) {
    if (seconds < step.start) break;
    if (seconds < step.end) return previous + (step.value - previous) * (seconds - step.start) / (step.end - step.start);
    previous = step.value;
  }
  return previous;
}

export function withKeyframe(curve: Curve, time: number, value: number): Curve {
  const steps = [...curve.steps];
  let index = steps.findIndex((step) => step.end >= time);
  while (steps[index + 1]?.end === time) index++;
  const next = steps[index];
  if (next?.end === time) {
    steps[index] = { ...next, value };
  } else if (time === 0) {
    return { initial: value, steps };
  } else if (next && next.start < time) {
    steps.splice(index, 1, { start: next.start, end: time, value }, { ...next, start: time });
  } else {
    const at = index === -1 ? steps.length : index;
    steps.splice(at, 0, { start: steps[at - 1]?.end ?? 0, end: time, value });
  }
  return { initial: curve.initial, steps };
}

export const outputSizes: Record<string, [number, number]> = {
  "720": [1280, 720], "1080": [1920, 1080], "2160": [3840, 2160], vertical: [1080, 1920], square: [1080, 1080],
};

export const cropSides = ["left", "top", "right", "bottom"] as const;
export type CropSide = typeof cropSides[number];
export type Crop = Record<CropSide, number>;
export const emptyCrop: Crop = { left: 0, top: 0, right: 0, bottom: 0 };

export type MorphPose = Record<typeof motionAxes[number] | "rotation", number> & { crop: Crop };
export type Morph = { start: number; frames: number; keys: (MorphPose & { frame: number })[] };
export const DEFAULT_MORPH = 5 * FPS;

export function motionTime(clip: Clip, frame: number) {
  return (frame - clip.start) / FPS + (clip.transformOffset ?? 0);
}

export function basePose(clip: Clip, frame: number, fit: number): MorphPose {
  const time = motionTime(clip, frame);
  const transform = clip.transform;
  return { x: transform ? curveValue(transform.x, time) : 0, y: transform ? curveValue(transform.y, time) : 0,
    sx: transform ? curveValue(transform.sx, time) : fit, sy: transform ? curveValue(transform.sy, time) : fit,
    rotation: clip.rotation ?? 0, crop: clip.crop ?? emptyCrop };
}

export function morphPose(clip: Clip, frame: number, fit: number): MorphPose {
  const morph = clip.morph;
  const first = clip.start + (morph?.start ?? 0);
  if (!morph?.keys.length || frame < first) return basePose(clip, frame, fit);
  const local = frame - first;
  let before = basePose(clip, first, fit);
  let start = 0;
  for (const after of morph.keys) {
    if (local < after.frame) {
      const progress = (local - start) / (after.frame - start);
      const eased = progress * progress * (3 - 2 * progress);
      const blend = (a: number, b: number) => a + (b - a) * eased;
      const angle = before.rotation + ((after.rotation - before.rotation + 540) % 360 - 180);
      return { x: blend(before.x, after.x), y: blend(before.y, after.y),
        sx: blend(before.sx, after.sx), sy: blend(before.sy, after.sy), rotation: blend(before.rotation, angle),
        crop: { left: blend(before.crop.left, after.crop.left), top: blend(before.crop.top, after.crop.top),
          right: blend(before.crop.right, after.crop.right), bottom: blend(before.crop.bottom, after.crop.bottom) } };
    }
    before = after;
    start = after.frame;
  }
  return before;
}

export function morphSpan(clip: Clip) {
  if (!clip.morph) return;
  const start = Math.max(0, clip.morph.start);
  const end = Math.min(clip.length - 1, clip.morph.start + clip.morph.frames);
  if (start <= end) return { start, end };
}

export function morphOffset(clip: Clip, frame: number) {
  const span = morphSpan(clip);
  const local = frame - clip.start;
  return span && local >= span.start && local <= span.end ? local - clip.morph!.start : undefined;
}

export function withMorphKey(morph: Morph, frame: number, pose: MorphPose): Morph {
  const keys = morph.keys.filter(key => key.frame !== frame);
  keys.push({ ...pose, frame });
  keys.sort((a, b) => a.frame - b.frame);
  return { ...morph, keys };
}

export const maskModes = ["alpha", "alphaInvert", "luminosity", "luminosityInvert"] as const;
export type MaskMode = typeof maskModes[number];

export interface Clip {
  id: string; mediaId: string; track: number; start: number;
  sourceIn: number; length: number; volume: number; transform?: Transform; transformOffset?: number;
  fadeIn?: number; fadeOut?: number;
  crop?: Crop; rotation?: number; audioEffects?: AudioEffects; transition?: Transition; transitionOut?: Transition; morph?: Morph; stream?: "video" | "audio";
  mask?: MaskMode;
  /** Playback speed of video and audio clips; the clip reads `length × speed` source frames. */
  speed?: number;
  cursorFx?: CursorFx;
}
export type CursorFx = { highlight?: boolean; click?: boolean; hidden?: boolean; smooth?: boolean; scale?: number };

export function cursorSample(events: NonNullable<Media["cursorEvents"]>, index: number, smooth: boolean) {
  const event = events[index];
  if (!event || !smooth) return event;
  const before = events[index - 1], after = events[index + 1];
  if (!before?.visible || !after?.visible || !event.visible || before.buttons || after.buttons || event.buttons ||
      event.ns - before.ns > 90_000_000 || after.ns - event.ns > 90_000_000) return event;
  return { ...event, x: (before.x + 2 * event.x + after.x) / 4, y: (before.y + 2 * event.y + after.y) / 4 };
}
export const MIN_SPEED = 0.25;
export const MAX_SPEED = 4;
export const clipSpeed = (clip: Clip) => clip.speed ?? 1;
/** Source frames read by the first `frames` timeline frames of a clip. */
export const sourceSpan = (clip: Clip, frames = clip.length) => Math.round(frames * clipSpeed(clip));
export const speedable = (media: Media) => media.kind === "video" || media.kind === "audio";
export const clipKind = (clip: Clip, media: Media): Kind => clip.stream ?? media.kind;
export const clipAudio = (clip: Clip, media: Media) => media.audio && clip.stream !== "video";
export const defaultClipVolume = (media: Media) => media.audio ? 50 : 100;

/** Transition into a clip (or across a connected cut), and optional outgoing transition on a clip's end. */
export { transitionKinds } from "./transitions";
export type TransitionKind = string;
/** `option` is omitted for the kind's first (default) option. */
export type Transition = { kind: TransitionKind; frames: number; option?: string };
export const MAX_TRANSITION = 5 * FPS;

export function cutTransitionSplit(frames: number, priorLength: number, clipLength: number) {
  const before = Math.min(Math.floor(frames / 2), priorLength);
  const after = Math.min(frames - before, clipLength);
  return { before: before + after < frames ? Math.min(frames - after, priorLength) : before, after };
}
export type AudioEffects = { fadeIn?: number; fadeOut?: number; denoise?: boolean };
export const audioEffectKinds = ["fadeIn", "fadeOut", "denoise"] as const;
export type AudioEffectKind = typeof audioEffectKinds[number];

/** Drops empty fields; undefined when no effect remains. Fades are clamped to the clip. */
export function cleanAudioEffects(fx: AudioEffects | undefined, length: number): AudioEffects | undefined {
  const fadeIn = Math.min(fx?.fadeIn ?? 0, length - 1);
  const fadeOut = Math.min(fx?.fadeOut ?? 0, length - 1);
  const next = { ...(fadeIn > 0 ? { fadeIn } : {}), ...(fadeOut > 0 ? { fadeOut } : {}), ...(fx?.denoise ? { denoise: true } : {}) };
  return Object.keys(next).length ? next : undefined;
}

/** Preview gain factor for the clip's audio fades at a timeline frame. */
export function audioFade(clip: Clip, frame: number): number {
  const fx = clip.audioEffects;
  if (!fx) return 1;
  const local = frame - clip.start;
  const enter = Math.min(fx.fadeIn ?? 0, clip.length - 1);
  const exit = Math.min(fx.fadeOut ?? 0, clip.length - 1);
  return clamp01(enter ? local / enter : 1) * clamp01(exit ? (clip.length - 1 - local) / exit : 1);
}
const clamp01 = (value: number) => Math.min(1, Math.max(0, value));
export const fadeKeys = ["fadeIn", "fadeOut"] as const;
export type FadeKey = typeof fadeKeys[number];

export function fadeFrames(clip: Clip, key: FadeKey): number {
  return Math.min(clip[key] ?? 0, clip.length - 1);
}

export function clipOpacity(clip: Clip, frame: number): number {
  const local = frame - clip.start;
  const enter = fadeFrames(clip, "fadeIn");
  const exit = fadeFrames(clip, "fadeOut");
  return (enter ? Math.min(1, local / enter) : 1) *
    (exit ? Math.min(1, (clip.length - 1 - local) / exit) : 1);
}

export const trackModes = ["active", "muteAudio", "muteVideo", "off"] as const;
export type TrackMode = typeof trackModes[number];

export interface Project {
  version: 1; title: string; size: string; canvas?: [number, number];
  muted: boolean[]; trackModes?: TrackMode[]; trackNames?: string[];
  media: Media[]; clips: Clip[];
}

export function getTrackMode(project: Project, track: number): TrackMode {
  return project.trackModes?.[track] ?? (project.muted[track] ? "off" : "active");
}

export function newProject(): Project {
  return { version: 1, title: "", size: "1080", muted: Array.from({ length: TRACKS }, () => false), media: [], clips: [] };
}

export function duration(clips: Clip[]): number {
  return clips.reduce((end, clip) => Math.max(end, clip.start + clip.length), 0);
}

export function timecode(frames: number): string {
  const n = Math.max(0, Math.floor(frames));
  return [Math.floor(n / (3600 * FPS)), Math.floor(n / (60 * FPS)) % 60, Math.floor(n / FPS) % 60, n % FPS]
    .map((part) => String(part).padStart(2, "0")).join(":");
}

export function validClip(clip: Clip, media: Media, clips: Clip[]): boolean {
  const visual = clipKind(clip, media) !== "audio" && media.kind !== "cursor";
  const validTransition = (value: Transition | undefined) => !value || (validTransitionChoice(value.kind, value.option) &&
    Number.isInteger(value.frames) && value.frames >= 1 && value.frames <= Math.min(clip.length, MAX_TRANSITION) && visual);
  return Number.isInteger(clip.track) && clip.track >= 0 &&
    [clip.start, clip.sourceIn, clip.length, clip.volume].every(Number.isInteger) &&
    clip.start >= 0 && clip.sourceIn >= 0 && clip.length > 0 && clip.start + clip.length <= LIMIT &&
    clip.volume >= 0 && clip.volume <= 100 &&
    (!clip.stream || (media.kind === "video" && media.audio)) &&
    (clip.speed === undefined || (speedable(media) && clip.speed >= MIN_SPEED && clip.speed <= MAX_SPEED)) &&
    (!clip.cursorFx || (media.kind === "cursor" && (clip.cursorFx.scale === undefined ||
      (clip.cursorFx.scale >= 0.25 && clip.cursorFx.scale <= 4)))) &&
    (!clip.mask || (maskModes.includes(clip.mask) && visual)) &&
    validTransition(clip.transition) && validTransition(clip.transitionOut) &&
    (!clip.audioEffects || (clipAudio(clip, media) && [clip.audioEffects.fadeIn ?? 0, clip.audioEffects.fadeOut ?? 0]
      .every((frames) => Number.isInteger(frames) && frames >= 0 && frames < clip.length))) &&
    (isStill(media.kind) ? clip.sourceIn === 0 : clip.sourceIn + sourceSpan(clip) <= media.frames) &&
    !clips.some((other) => other.id !== clip.id && other.track === clip.track &&
      other.start < clip.start + clip.length && clip.start < other.start + other.length);
}

export function placement(id: string, media: Media, track: number, start: number, clips: Clip[]): Clip | undefined {
  const clip: Clip = { id, mediaId: media.id, track, start, sourceIn: 0, length: media.frames, volume: defaultClipVolume(media) };
  const occupied = clips.filter((other) => other.track === track).sort((a, b) => a.start - b.start);
  for (const other of occupied) {
    if (clip.start + clip.length <= other.start) break;
    if (clip.start < other.start + other.length) clip.start = other.start + other.length;
  }
  return validClip(clip, media, clips) ? clip : undefined;
}

export function splitClip(clip: Clip, media: Media, frame: number, id: string): [Clip, Clip] | undefined {
  const offset = frame - clip.start;
  if (offset <= 0 || offset >= clip.length) return;
  return [
    { ...clip, length: offset, fadeIn: Math.min(clip.fadeIn ?? 0, offset - 1) || undefined, fadeOut: undefined,
      audioEffects: cleanAudioEffects({ ...clip.audioEffects, fadeOut: 0 }, offset),
      transition: clip.transition && { ...clip.transition, frames: Math.min(clip.transition.frames, offset) },
      transitionOut: undefined },
    { ...clip, id, start: frame, length: clip.length - offset,
      fadeIn: undefined, fadeOut: Math.min(clip.fadeOut ?? 0, clip.length - offset - 1) || undefined,
      audioEffects: cleanAudioEffects({ ...clip.audioEffects, fadeIn: 0 }, clip.length - offset), transition: undefined,
      transitionOut: clip.transitionOut && { ...clip.transitionOut, frames: Math.min(clip.transitionOut.frames, clip.length - offset) },
      sourceIn: isStill(media.kind) ? 0 : clip.sourceIn + sourceSpan(clip, offset),
      ...(clip.transform ? { transformOffset: (clip.transformOffset ?? 0) + offset / FPS } : {}),
      ...(clip.morph ? { morph: { ...clip.morph, start: clip.morph.start - offset } } : {}) },
  ];
}

/**
 * Moves one edge of a clip toward `frame` with the other edge fixed. The edge stops at the source media bounds,
 * the neighbouring clips on its track and the timeline limits, so a clip with nothing left to reveal only shrinks.
 */
export function trimClip(clip: Clip, media: Media, side: "start" | "end", frame: number, clips: Clip[]): Clip {
  const end = clip.start + clip.length;
  const still = isStill(media.kind);
  const speed = clipSpeed(clip);
  const others = clips.filter((other) => other.id !== clip.id && other.track === clip.track);
  const fit = (next: Clip): Clip => ({ ...next,
    transition: next.transition && { ...next.transition, frames: Math.min(next.transition.frames, next.length) },
    transitionOut: next.transitionOut && { ...next.transitionOut, frames: Math.min(next.transitionOut.frames, next.length) },
    audioEffects: cleanAudioEffects(next.audioEffects, next.length) });
  if (side === "end") {
    const max = Math.min(LIMIT, still ? LIMIT : clip.start + Math.floor((media.frames - clip.sourceIn) / speed),
      ...others.filter((other) => other.start >= end).map((other) => other.start));
    return fit({ ...clip, length: Math.max(clip.start + 1, Math.min(max, Math.round(frame))) - clip.start });
  }
  const min = Math.max(0, still ? 0 : clip.start - Math.floor(clip.sourceIn / speed),
    ...others.filter((other) => other.start + other.length <= clip.start).map((other) => other.start + other.length));
  // Rounding the source span of a sped-up clip can overrun the media by a frame; give that frame back.
  for (let start = Math.min(end - 1, Math.max(min, Math.round(frame))); ; start++) {
    const offset = start - clip.start;
    const next: Clip = { ...clip, start, length: end - start,
      sourceIn: still ? 0 : clip.sourceIn + sourceSpan(clip, offset),
      ...(clip.transform ? { transformOffset: (clip.transformOffset ?? 0) + offset / FPS } : {}),
      ...(clip.morph ? { morph: { ...clip.morph, start: clip.morph.start - offset } } : {}) };
    if (still || start >= end - 1 || next.sourceIn + sourceSpan(next) <= media.frames) return fit(next);
  }
}

/** Canvas rectangle a region object covers: its whole 1280×720 graphic frame at the clip's first frame. */
export function regionRect(clip: Clip, canvas: [number, number]) {
  const fit = Math.min(canvas[0] / 1280, canvas[1] / 720);
  const pose = basePose(clip, clip.start, fit);
  return { cx: canvas[0] / 2 + pose.x, cy: canvas[1] / 2 + pose.y, width: 1280 * Math.abs(pose.sx), height: 720 * Math.abs(pose.sy) };
}

export type ZoomKey = { frame: number; z: number; cx: number; cy: number };
export const MAX_ZOOM = 8;
const ZOOM_EASE = 15;

/**
 * Camera keys for zoom regions (sorted, non-overlapping): ease in from the base view, hold, ease out.
 * A region starting where the previous one ends pans from it instead. Must match `zoom_keys` in render.rs.
 */
export function zoomKeys(regions: { start: number; end: number; cx: number; cy: number; width: number; height: number }[], canvas: [number, number]): ZoomKey[] {
  const [width, height] = canvas;
  const base = { z: 1, cx: width / 2, cy: height / 2 };
  const keys: ZoomKey[] = [];
  let lastEnd = -1;
  const kept = [...regions].sort((a, b) => a.start - b.start).filter((region) => {
    if (region.start < lastEnd || region.end <= region.start) return false;
    lastEnd = region.end;
    return true;
  });
  kept.forEach((region, index) => {
    const ease = Math.max(1, Math.min(ZOOM_EASE, Math.floor((region.end - region.start) / 3)));
    const z = Math.min(MAX_ZOOM, Math.max(1, Math.min(width / Math.max(1, region.width), height / Math.max(1, region.height))));
    const target = { z, cx: region.cx, cy: region.cy };
    if (kept[index - 1]?.end !== region.start) keys.push({ frame: region.start, ...base });
    keys.push({ frame: region.start + ease, ...target });
    if (kept[index + 1]?.start === region.end) keys.push({ frame: region.end, ...target });
    else keys.push({ frame: region.end - ease, ...target }, { frame: region.end, ...base });
  });
  return keys;
}

/** Zoom and visible top-left corner of the camera at a frame, kept inside the canvas. */
export function zoomView(keys: ZoomKey[], frame: number, canvas: [number, number]) {
  const [width, height] = canvas;
  let state = { z: 1, cx: width / 2, cy: height / 2 };
  for (let i = 0; i + 1 < keys.length; i++) {
    const [a, b] = [keys[i], keys[i + 1]];
    if (frame >= a.frame && frame < b.frame) {
      const p = (frame - a.frame) / (b.frame - a.frame);
      const e = p * p * (3 - 2 * p);
      state = { z: a.z + (b.z - a.z) * e, cx: a.cx + (b.cx - a.cx) * e, cy: a.cy + (b.cy - a.cy) * e };
      break;
    }
  }
  const viewWidth = width / state.z;
  const viewHeight = height / state.z;
  const x = Math.min(Math.max(state.cx - viewWidth / 2, 0), width - viewWidth);
  const y = Math.min(Math.max(state.cy - viewHeight / 2, 0), height - viewHeight);
  return { z: state.z, x, y };
}

export type ReplaceMode = "start" | "end" | "ripple";

/**
 * Replaces `targetId` in `clips` with `source` using `mode`:
 * - `start`: aligns the replacement start to the target start, trimmed to target length if longer.
 * - `end`: aligns the replacement end to the target end, taking the tail if longer.
 * - `ripple`: keeps the replacement's full length and shifts later clips on the same track.
 */
export function replaceClipInTimeline(
  clips: Clip[],
  targetId: string,
  source: { media: Media; clip?: Clip },
  mode: ReplaceMode,
  keepEffects = true,
): { clips: Clip[]; replacedId: string } | undefined {
  const target = clips.find((clip) => clip.id === targetId);
  if (!target || source.clip?.id === targetId || source.media.missing) return;
  const still = isStill(source.media.kind);
  const srcClip = source.clip;
  const baseStart = srcClip ? srcClip.sourceIn : 0;
  const avail = srcClip ? srcClip.length : Math.max(1, source.media.frames);
  let start = target.start;
  let length = target.length;
  let sourceIn = baseStart;
  if (mode === "start") {
    length = still ? target.length : Math.min(target.length, avail);
    sourceIn = still ? 0 : baseStart;
  } else if (mode === "end") {
    length = still ? target.length : Math.min(target.length, avail);
    start = target.start + target.length - length;
    const trimHead = Math.max(0, avail - length);
    sourceIn = still ? 0 : baseStart + (srcClip ? sourceSpan(srcClip, trimHead) : trimHead);
  } else {
    length = Math.max(1, avail);
    sourceIn = still ? 0 : baseStart;
  }
  if (start < 0 || length < 1 || start + length > LIMIT) return;

  const replaced: Clip = {
    id: target.id,
    mediaId: source.media.id,
    track: target.track,
    start,
    sourceIn,
    length,
    volume: keepEffects ? target.volume : (srcClip ? srcClip.volume : defaultClipVolume(source.media)),
    ...(srcClip?.stream ? { stream: srcClip.stream } : {}),
    ...(srcClip?.speed && !still ? { speed: srcClip.speed } : {}),
  };
  const isVisual = clipKind(replaced, source.media) !== "audio" && source.media.kind !== "cursor";
  const hasAudio = clipAudio(replaced, source.media);
  if (keepEffects) {
    if (isVisual) {
      if (target.transform) replaced.transform = structuredClone(target.transform);
      if (target.transformOffset) replaced.transformOffset = target.transformOffset;
      if (target.crop) replaced.crop = { ...target.crop };
      if (target.rotation) replaced.rotation = target.rotation;
      if (target.fadeIn) replaced.fadeIn = Math.min(target.fadeIn, length);
      if (target.fadeOut) replaced.fadeOut = Math.min(target.fadeOut, length);
      if (target.transition) replaced.transition = { ...target.transition, frames: Math.min(target.transition.frames, length, MAX_TRANSITION) };
      if (target.transitionOut) replaced.transitionOut = { ...target.transitionOut, frames: Math.min(target.transitionOut.frames, length, MAX_TRANSITION) };
      if (target.morph) replaced.morph = structuredClone(target.morph);
      if (target.mask) replaced.mask = target.mask;
    }
    if (hasAudio && target.audioEffects) {
      const cleaned = cleanAudioEffects(target.audioEffects, length);
      if (cleaned) replaced.audioEffects = cleaned;
    }
  } else if (srcClip) {
    if (srcClip.transform) replaced.transform = structuredClone(srcClip.transform);
    if (srcClip.transformOffset) replaced.transformOffset = srcClip.transformOffset;
    if (srcClip.crop) replaced.crop = { ...srcClip.crop };
    if (srcClip.rotation) replaced.rotation = srcClip.rotation;
    if (srcClip.fadeIn) replaced.fadeIn = Math.min(srcClip.fadeIn, length);
    if (srcClip.fadeOut) replaced.fadeOut = Math.min(srcClip.fadeOut, length);
    if (srcClip.transition) replaced.transition = { ...srcClip.transition, frames: Math.min(srcClip.transition.frames, length) };
    if (srcClip.transitionOut) replaced.transitionOut = { ...srcClip.transitionOut, frames: Math.min(srcClip.transitionOut.frames, length) };
    if (srcClip.morph) replaced.morph = structuredClone(srcClip.morph);
    if (srcClip.audioEffects) {
      const cleaned = cleanAudioEffects(srcClip.audioEffects, length);
      if (cleaned) replaced.audioEffects = cleaned;
    }
    if (srcClip.cursorFx) replaced.cursorFx = { ...srcClip.cursorFx };
  }

  const targetEnd = target.start + target.length;
  const shift = mode === "ripple" ? length - target.length : 0;
  const nextClips: Clip[] = [];
  for (const clip of clips) {
    if (srcClip && clip.id === srcClip.id) continue;
    if (clip.id === target.id) {
      nextClips.push(replaced);
      continue;
    }
    if (shift !== 0 && clip.track === target.track && clip.start >= targetEnd) {
      const shiftedStart = clip.start + shift;
      if (shiftedStart < 0 || shiftedStart + clip.length > LIMIT) return;
      nextClips.push({ ...clip, start: shiftedStart });
    } else {
      nextClips.push(clip);
    }
  }
  if (!validClip(replaced, source.media, nextClips)) return;
  return { clips: nextClips, replacedId: replaced.id };
}
