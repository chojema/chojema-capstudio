import { emptyCrop, MAX_SCALE } from "./project";
import type { Crop, CropSide } from "./project";

export type Point = { x: number; y: number };
export type Pose = Point & { sx: number; sy: number; rotation: number; width: number; height: number };
export type Bounds = { left: number; top: number; right: number; bottom: number };
export const fullBounds: Bounds = { left: 0, top: 0, right: 1, bottom: 1 };

export function clamp(value: number, min: number, max: number) {
  return Math.min(max, Math.max(min, value));
}

export function cropBounds(crop = emptyCrop): Bounds {
  return { left: crop.left / 10_000, top: crop.top / 10_000, right: 1 - crop.right / 10_000, bottom: 1 - crop.bottom / 10_000 };
}

export function intersect(a: Bounds, b: Bounds): Bounds {
  return { left: Math.max(a.left, b.left), top: Math.max(a.top, b.top), right: Math.min(a.right, b.right), bottom: Math.min(a.bottom, b.bottom) };
}

export function contains(bounds: Bounds, point: Point) {
  return point.x >= bounds.left && point.x < bounds.right && point.y >= bounds.top && point.y < bounds.bottom;
}

const radians = (degrees: number) => degrees * Math.PI / 180;

// Rotation acts in source coordinates so the preview and FFmpeg use the same scaling axes.
export function canvasPoint(pose: Pose, point: Point): Point {
  const x = (point.x - .5) * pose.width;
  const y = (point.y - .5) * pose.height;
  const angle = radians(pose.rotation);
  const cos = Math.cos(angle);
  const sin = Math.sin(angle);
  return { x: pose.x + (x * cos - y * sin) * pose.sx, y: pose.y + (x * sin + y * cos) * pose.sy };
}

export function sourcePoint(pose: Pose, point: Point): Point {
  const x = (point.x - pose.x) / pose.sx;
  const y = (point.y - pose.y) / pose.sy;
  const angle = radians(pose.rotation);
  const cos = Math.cos(angle);
  const sin = Math.sin(angle);
  return { x: .5 + (x * cos + y * sin) / pose.width, y: .5 + (-x * sin + y * cos) / pose.height };
}

export function cssTransform(pose: Pose) {
  const angle = radians(pose.rotation);
  const cos = Math.cos(angle);
  const sin = Math.sin(angle);
  return `translate(-50%, -50%) matrix(${cos}, ${sin * pose.sy / pose.sx}, ${-sin * pose.sx / pose.sy}, ${cos}, 0, 0)`;
}

export function limitedPose(pose: Pose): Pose {
  const angle = radians(pose.rotation);
  const cos = Math.abs(Math.cos(angle));
  const sin = Math.abs(Math.sin(angle));
  return { ...pose, sx: Math.min(pose.sx, 7680 / (pose.width * cos + pose.height * sin)),
    sy: Math.min(pose.sy, 7680 / (pose.width * sin + pose.height * cos)) };
}

export function setCrop(crop: Crop | undefined, side: CropSide, amount: number): Crop {
  const current = crop ?? emptyCrop;
  const opposite = { left: "right", right: "left", top: "bottom", bottom: "top" } as const;
  return { ...current, [side]: clamp(Math.round(amount), 0, 9900 - current[opposite[side]]) };
}

export function resizeFactor(corner: Point, anchor: Point, delta: Point) {
  const dx = corner.x - anchor.x;
  const dy = corner.y - anchor.y;
  return 1 + (delta.x * dx + delta.y * dy) / (dx * dx + dy * dy);
}

// Uniform scaling about a fixed canvas point; every canvas point p moves to anchor + (p - anchor) * factor.
export function scalePose(pose: Pose, anchor: Point, scale: number) {
  const factor = clamp(scale, Math.max(.001 / pose.sx, .001 / pose.sy), Math.min(MAX_SCALE / pose.sx, MAX_SCALE / pose.sy));
  const sized = limitedPose({ ...pose, sx: pose.sx * factor, sy: pose.sy * factor });
  return {
    x: clamp(anchor.x + (pose.x - anchor.x) * sized.sx / pose.sx, -16_384, 16_384),
    y: clamp(anchor.y + (pose.y - anchor.y) * sized.sy / pose.sy, -16_384, 16_384),
    sx: sized.sx, sy: sized.sy,
  };
}

export function poseBox(pose: Pose, box: Bounds): Bounds {
  const points = [[box.left, box.top], [box.right, box.top], [box.left, box.bottom], [box.right, box.bottom]]
    .map(([x, y]) => canvasPoint(pose, { x, y }));
  const xs = points.map((point) => point.x);
  const ys = points.map((point) => point.y);
  return { left: Math.min(...xs), top: Math.min(...ys), right: Math.max(...xs), bottom: Math.max(...ys) };
}

export const SNAP_GRID_OPTIONS = [2, 3, 4, 5] as const;
export type SnapGrid = (typeof SNAP_GRID_OPTIONS)[number];

// Edges, equal grid divisions and always the centre (0) along one axis of size `size`.
export function snapLines(size: number, divisions: SnapGrid = 2): number[] {
  const lines: number[] = [];
  for (let i = 0; i <= divisions; i++) {
    lines.push(i * 2 === divisions ? 0 : -size / 2 + (size * i) / divisions);
  }
  if (divisions % 2 === 1) {
    lines.push(0);
    lines.sort((a, b) => a - b);
  }
  return lines;
}

/** Closest (target - value) within `threshold`, or undefined. */
export function snapOffset(values: number[], targets: number[], threshold: number) {
  let best: { offset: number; target: number } | undefined;
  for (const value of values) for (const target of targets) {
    const offset = target - value;
    if (Math.abs(offset) <= threshold && (!best || Math.abs(offset) < Math.abs(best.offset))) best = { offset, target };
  }
  return best;
}

export type AlignAction =
  | "left"
  | "center"
  | "right"
  | "top"
  | "middle"
  | "bottom"
  | "distribute-h"
  | "distribute-v";

export type AlignBox = { id: string; box: Bounds };

/** Returns per-item canvas delta (dx, dy) to align or evenly space `items`. */
export function computeAlignDeltas(items: AlignBox[], action: AlignAction): Map<string, Point> {
  const deltas = new Map<string, Point>();
  if (items.length < 2) return deltas;
  if (action === "distribute-h" || action === "distribute-v") {
    if (items.length < 3) return deltas;
    const horizontal = action === "distribute-h";
    const startKey = horizontal ? "left" : "top";
    const endKey = horizontal ? "right" : "bottom";
    const ordered = [...items].sort((a, b) => {
      const ca = (a.box[startKey] + a.box[endKey]) / 2;
      const cb = (b.box[startKey] + b.box[endKey]) / 2;
      return ca - cb || a.box[startKey] - b.box[startKey];
    });
    const firstStart = ordered[0].box[startKey];
    const lastEnd = ordered[ordered.length - 1].box[endKey];
    const totalSize = ordered.reduce((sum, item) => sum + (item.box[endKey] - item.box[startKey]), 0);
    const gap = (lastEnd - firstStart - totalSize) / (ordered.length - 1);
    let cursor = firstStart;
    for (const item of ordered) {
      const size = item.box[endKey] - item.box[startKey];
      const delta = cursor - item.box[startKey];
      deltas.set(item.id, horizontal ? { x: delta, y: 0 } : { x: 0, y: delta });
      cursor += size + gap;
    }
    return deltas;
  }
  const minLeft = Math.min(...items.map((item) => item.box.left));
  const maxRight = Math.max(...items.map((item) => item.box.right));
  const midX = (minLeft + maxRight) / 2;
  const minTop = Math.min(...items.map((item) => item.box.top));
  const maxBottom = Math.max(...items.map((item) => item.box.bottom));
  const midY = (minTop + maxBottom) / 2;
  for (const { id, box } of items) {
    let x = 0;
    let y = 0;
    if (action === "left") x = minLeft - box.left;
    else if (action === "center") x = midX - (box.left + box.right) / 2;
    else if (action === "right") x = maxRight - box.right;
    else if (action === "top") y = minTop - box.top;
    else if (action === "middle") y = midY - (box.top + box.bottom) / 2;
    else if (action === "bottom") y = maxBottom - box.bottom;
    deltas.set(id, { x, y });
  }
  return deltas;
}

export function angleAt(pose: Pose, point: Point) {
  return Math.atan2((point.y - pose.y) / pose.sy, (point.x - pose.x) / pose.sx) * 180 / Math.PI;
}

export function normalizeRotation(degrees: number) {
  return Math.round((((degrees + 180) % 360 + 360) % 360 - 180) * 10) / 10;
}

type Alpha = { source: string; bounds: Bounds; data: Uint8Array; width: number; height: number };
const alphaCache = new WeakMap<HTMLImageElement, Alpha>();
export function objectAlpha(image: HTMLImageElement | undefined): Alpha | undefined {
  if (!image?.complete || !image.naturalWidth) return;
  const source = image.src;
  const cached = alphaCache.get(image);
  if (cached?.source === source) return cached;
  const canvas = document.createElement("canvas");
  const width = canvas.width = image.naturalWidth;
  const height = canvas.height = image.naturalHeight;
  const ctx = canvas.getContext("2d", { willReadFrequently: true });
  if (!ctx) return;
  ctx.drawImage(image, 0, 0);
  const pixels = ctx.getImageData(0, 0, width, height).data;
  const data = new Uint8Array(width * height);
  let left = width, top = height, right = 0, bottom = 0;
  for (let y = 0; y < height; y++) {
    for (let x = 0; x < width; x++) {
      const at = y * width + x;
      data[at] = pixels[at * 4 + 3];
      if (data[at] === 0) continue;
      left = Math.min(left, x);
      top = Math.min(top, y);
      right = Math.max(right, x + 1);
      bottom = Math.max(bottom, y + 1);
    }
  }
  const alpha = { source, data, width, height, bounds: { left: left / width, top: top / height, right: right / width, bottom: bottom / height } };
  alphaCache.set(image, alpha);
  return alpha;
}
