import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import { FPS, clipSpeed, sourceSpan } from "./project";
import type { Clip, Media } from "./project";

type TimelineWaveform = {
  node: HTMLElement;
  clip: Clip;
  media: Media;
  tiles: Map<number, SVGSVGElement>;
};

const svgNamespace = "http://www.w3.org/2000/svg";
const cache = new Map<string, Promise<number[] | null>>();
const overviewCache = new Map<string, Promise<string | null>>();
const overviewResolved = new Map<string, string | null>();

export function clearWaveformCache() {
  cache.clear();
  overviewCache.clear();
  overviewResolved.clear();
}

export function setWaveformVolume(node: HTMLElement, volume: number) {
  node.style.setProperty("--waveform-volume", volume + "%");
}

function setOverviewImage(node: HTMLElement, file: string, clip: Clip, media: Media) {
  node.style.backgroundImage = "url(" + JSON.stringify(convertFileSrc(file)) + ")";
  const span = sourceSpan(clip);
  node.style.backgroundSize = Math.max(100, 100 * media.frames / span) + "% var(--waveform-volume, 100%)";
  node.style.backgroundPositionX = (media.frames > span ? 100 * clip.sourceIn / (media.frames - span) : 0) + "%";
}

function overview(media: Media, denoise: boolean): Promise<string | null> {
  const key = (denoise ? "denoise:" : "source:") + media.path;
  const cached = overviewCache.get(key);
  if (cached) return cached;
  const pending = invoke<string | null>("waveform_preview", denoise
    ? { path: media.path, frames: media.frames, denoise: true }
    : { path: media.path, frames: media.frames })
    .catch(() => null)
    .then((file: string | null) => {
      overviewResolved.set(key, file);
      if (file && !denoise) media.waveform = file;
      return file;
    });
  overviewCache.set(key, pending);
  return pending;
}

/** Whole-source waveform, made after import because it reads the entire file. */
export function sourceOverview(media: Media): Promise<string | null> {
  return media.waveform ? Promise.resolve(media.waveform) : overview(media, false);
}

export function timelineWaveform(clip: Clip, media: Media): TimelineWaveform {
  const node = document.createElement("span");
  node.className = "clip-waveform";
  node.setAttribute("aria-hidden", "true");
  setWaveformVolume(node, clip.volume);
  const denoise = Boolean(clip.audioEffects?.denoise);
  const key = "denoise:" + media.path;
  const initial = (denoise ? overviewResolved.get(key) : undefined) ?? media.waveform;
  if (initial) setOverviewImage(node, initial, clip, media);
  if (denoise ? !overviewResolved.has(key) : !media.waveform) {
    void overview(media, denoise).then((file) => {
      if (file && node.isConnected) setOverviewImage(node, file, clip, media);
    });
  }
  return { node, clip, media, tiles: new Map() };
}

function mediaPeaks(path: string, start: number, frames: number, columns: number, denoise: boolean) {
  const key = JSON.stringify([path, start, frames, columns, denoise]);
  let peaks = cache.get(key);
  if (peaks) cache.delete(key);
  else {
    const pending: Promise<number[] | null> = invoke<number[]>("read_waveform", denoise
      ? { path, start, frames, columns, denoise: true }
      : { path, start, frames, columns })
      .catch(() => null)
      .then(result => {
        if (!result?.length && cache.get(key) === pending) cache.delete(key);
        return result;
      });
    peaks = pending;
  }
  cache.set(key, peaks);
  if (cache.size > 96) cache.delete(cache.keys().next().value!);
  return peaks;
}

function shape(peaks: number[], width: number) {
  const path = document.createElementNS(svgNamespace, "path");
  let trace = "M0 100";
  let previous = 100;
  for (let x = 0; x < width; x++) {
    const from = Math.floor(x * peaks.length / width);
    const to = Math.ceil((x + 1) * peaks.length / width);
    let peak = 0;
    for (let index = from; index < to; index++) peak = Math.max(peak, peaks[index]);
    const y = 100 - Math.round(100 * Math.sqrt(peak / 127));
    if (y !== previous) {
      trace += `H${x}V${y}`;
      previous = y;
    }
  }
  path.setAttribute("d", trace + `H${width}V100Z`);
  return path;
}

export function drawTimelineWaveforms(waves: TimelineWaveform[], viewport: HTMLElement, width: number, scale: number) {
  // shortcut: very wide Fit views use the whole-source preview until zoomed in, add lower-resolution tiles if detailed overview editing is needed.
  if (scale < 6 || width <= 0) return;
  const pxPerFrame = scale / FPS;
  const tileFrames = FPS * 2 ** Math.floor(Math.log2(768 / scale));
  const start = viewport.scrollLeft / pxPerFrame;
  const end = (viewport.scrollLeft + width) / pxPerFrame;
  const bounds = viewport.getBoundingClientRect();
  for (const wave of waves) {
    const { clip, media, node, tiles } = wave;
    const speed = clipSpeed(clip);
    const updateDetail = () =>
      node.toggleAttribute("data-detail", tiles.size > 0 && [...tiles.values()].every(tile => tile.firstChild));
    let first = Infinity;
    let last = -Infinity;
    const from = Math.max(0, start - clip.start);
    const to = Math.min(clip.length, end - clip.start);
    if (from < to) {
      const rect = node.getBoundingClientRect();
      if (rect.bottom > bounds.top && rect.top < bounds.bottom) {
        first = Math.floor((clip.sourceIn + from * speed) / tileFrames) * tileFrames;
        last = Math.ceil((clip.sourceIn + to * speed) / tileFrames) * tileFrames;
      }
    }
    for (const [at, tile] of tiles) {
      if (at >= first && at < last) continue;
      tile.remove();
      tiles.delete(at);
    }
    const denoise = Boolean(clip.audioEffects?.denoise);
    for (let at = first; at < last; at += tileFrames) {
      if (tiles.has(at)) continue;
      const frames = Math.min(tileFrames, media.frames - at);
      if (frames <= 0) continue;
      const cssWidth = frames * pxPerFrame / speed;
      const pixels = Math.max(1, Math.ceil(cssWidth * Math.min(devicePixelRatio, 3)));
      const tile = document.createElementNS(svgNamespace, "svg");
      tile.setAttribute("viewBox", `0 0 ${pixels} 100`);
      tile.setAttribute("preserveAspectRatio", "none");
      tile.style.left = (at - clip.sourceIn) * pxPerFrame / speed + "px";
      tile.style.width = cssWidth + "px";
      node.append(tile);
      tiles.set(at, tile);
      void mediaPeaks(media.path, at, frames, Math.min(frames * 16, 2048), denoise).then(peaks => {
        if (!tile.isConnected) return;
        if (peaks?.length) tile.append(shape(peaks, pixels));
        else {
          node.replaceChildren();
          tiles.clear();
        }
        updateDetail();
      });
    }
    updateDetail();
  }
}
