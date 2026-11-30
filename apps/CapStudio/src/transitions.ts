/**
 * Clip transitions shared with the FFmpeg renderer (`transitions.json`, read by src-tauri/src/transitions.rs).
 * An effect is an FFmpeg xfade name, a mask expression in FFmpeg syntax (1 incoming, 0 outgoing),
 * or layer pieces whose 3D poses both sides project with the same formula.
 */
import spec from "./transitions.json";

type Value = number | string;
type Pose = Partial<Record<"x" | "y" | "z" | "rx" | "ry" | "rz" | "s" | "o" | "k", Value>>;
export type Piece = {
  src: string; rect?: Value[]; origin?: Value[]; t?: number[]; ot?: number[]; show?: number[]; ease?: string; from?: Pose; to?: Pose;
};
type Fx = { xfade?: string; mask?: string; layers?: Piece[] };
export type TransitionInfo = { id: string; group: string; seconds: number; options: string[] };

export const transitionCatalog: TransitionInfo[] = spec.kinds;
export const transitionKinds = transitionCatalog.map((info) => info.id);
const effects = spec.fx as Record<string, Fx>;
const directions = spec.dirs as Record<string, number[]>;

export const transitionInfo = (kind: string) => transitionCatalog.find((info) => info.id === kind);
/** The stored option, or the kind's first option when none is stored. */
export const transitionOption = (kind: string, option?: string) => option ?? transitionInfo(kind)?.options[0];
export const validTransitionChoice = (kind: string, option?: string) => {
  const info = transitionInfo(kind);
  return Boolean(info) && kind !== "random" && (option === undefined || info!.options.includes(option));
};
/** A concrete kind and option for the Random tile. */
export function randomTransition() {
  const choices = transitionCatalog.filter((info) => info.id !== "random");
  const info = choices[Math.floor(Math.random() * choices.length)];
  const option = info.options.length ? info.options[Math.floor(Math.random() * info.options.length)] : undefined;
  return { kind: info.id, option: option === info.options[0] ? undefined : option };
}

function resolve(kind: string, option?: string) {
  const chosen = transitionOption(kind, option);
  const fx = effects[`${kind}:${chosen}`] ?? effects[kind];
  const [dx, dy] = (chosen && directions[chosen]) || [0, 0];
  return { fx, dx, dy };
}

// ---------- FFmpeg expression subset ----------

type Scope = Record<string, number>;
type Node = (scope: Scope, registers: number[]) => number;
const functions: Record<string, (...args: number[]) => number> = {
  gt: (x, y) => +(x > y), gte: (x, y) => +(x >= y), lt: (x, y) => +(x < y), lte: (x, y) => +(x <= y), eq: (x, y) => +(x === y),
  between: (x, a, b) => +(x >= a && x <= b), not: (x) => +(x === 0), abs: Math.abs, floor: Math.floor, ceil: Math.ceil,
  sqrt: Math.sqrt, sin: Math.sin, cos: Math.cos, atan2: Math.atan2, hypot: Math.hypot, min: Math.min, max: Math.max,
  clip: (x, a, b) => Math.min(Math.max(x, a), b), mod: (x, y) => x - y * Math.floor(x / y),
};
const compiled = new Map<string, Node>();

/** Compiles the FFmpeg expression subset used by transitions.json; binary operands evaluate left to right like FFmpeg. */
export function compileExpression(source: string): Node {
  const cached = compiled.get(source);
  if (cached) return cached;
  const tokens = source.match(/\d*\.?\d+(?:e[+-]?\d+)?|[A-Za-z_]\w*|[-+*/^(),;]/g) ?? [];
  let at = 0;
  const peek = () => tokens[at];
  const take = (expected?: string) => {
    const token = tokens[at++];
    if (expected && token !== expected) throw new Error(`expected ${expected} in ${source}`);
    return token;
  };
  const sequence = (): Node => {
    const parts = [sum()];
    while (peek() === ";") { take(); parts.push(sum()); }
    return parts.length === 1 ? parts[0] : (s, r) => { let value = 0; for (const part of parts) value = part(s, r); return value; };
  };
  const sum = (): Node => {
    let left = product();
    while (peek() === "+" || peek() === "-") {
      const op = take(), l = left, right = product();
      left = op === "+" ? (s, r) => l(s, r) + right(s, r) : (s, r) => l(s, r) - right(s, r);
    }
    return left;
  };
  const product = (): Node => {
    let left = power();
    while (peek() === "*" || peek() === "/") {
      const op = take(), l = left, right = power();
      left = op === "*" ? (s, r) => l(s, r) * right(s, r) : (s, r) => l(s, r) / right(s, r);
    }
    return left;
  };
  const power = (): Node => {
    const base = unary();
    if (peek() !== "^") return base;
    take();
    const exponent = unary();
    return (s, r) => base(s, r) ** exponent(s, r);
  };
  const unary = (): Node => {
    if (peek() === "-") { take(); const inner = unary(); return (s, r) => -inner(s, r); }
    if (peek() === "+") { take(); return unary(); }
    return atom();
  };
  const atom = (): Node => {
    const token = take();
    if (token === undefined) throw new Error(`unexpected end of ${source}`);
    if (token === "(") { const inner = sequence(); take(")"); return inner; }
    if (/^[\d.]/.test(token)) { const value = Number(token); return () => value; }
    if (peek() === "(") {
      take("(");
      const args: Node[] = [];
      if (peek() !== ")") { args.push(sequence()); while (peek() === ",") { take(); args.push(sequence()); } }
      take(")");
      if (token === "if") {
        const [condition, yes, no] = args;
        return (s, r) => condition(s, r) !== 0 ? yes(s, r) : no ? no(s, r) : 0;
      }
      if (token === "st") { const [index, value] = args; return (s, r) => (r[index(s, r)] = value(s, r)); }
      if (token === "ld") { const [index] = args; return (s, r) => r[index(s, r)] ?? 0; }
      const fn = functions[token];
      if (!fn) throw new Error(`unknown function ${token}`);
      return (s, r) => fn(...args.map((arg) => arg(s, r)));
    }
    if (token === "PI") return () => Math.PI;
    return (s) => {
      const value = s[token];
      if (value === undefined) throw new Error(`unknown variable ${token}`);
      return value;
    };
  };
  const node = sequence();
  if (at !== tokens.length) throw new Error(`unexpected ${peek()} in ${source}`);
  compiled.set(source, node);
  return node;
}

const evaluate = (value: Value, scope: Scope) => typeof value === "number" ? value : compileExpression(value)(scope, []);

// ---------- Layer poses ----------

const easings: Record<string, (e: number) => number> = {
  linear: (e) => e, in: (e) => e * e, out: (e) => e * (2 - e), inOut: (e) => e * e * (3 - 2 * e),
  back: (e) => 1 + 2.70158 * (e - 1) ** 3 + 1.70158 * (e - 1) ** 2,
};
const defaults: Record<string, number> = { x: 0, y: 0, z: 0, rx: 0, ry: 0, rz: 0, s: 1, o: 1, k: 1 };
const progress = (p: number, [t0, t1]: number[] = [0, 1]) => Math.min(Math.max((p - t0) / (t1 - t0), 0), 1);

/** Pose of a piece at progress p; o and k change linearly over `ot`, the rest follow `ease` over `t`. */
export function piecePose(piece: Piece, p: number, scope: Scope) {
  const eased = easings[piece.ease ?? "linear"](progress(p, piece.t));
  const linear = progress(p, piece.ot ?? piece.t);
  const pose: Record<string, number> = {};
  for (const key of Object.keys(defaults)) {
    const from = evaluate(piece.from?.[key as keyof Pose] ?? defaults[key], scope);
    const to = evaluate(piece.to?.[key as keyof Pose] ?? defaults[key], scope);
    pose[key] = from + (to - from) * (key === "o" || key === "k" ? linear : eased);
  }
  return pose;
}

/** Screen point of canvas point (u, v) on a posed piece; matches transitions.rs `corner`. */
export function projectPoint(u: number, v: number, pose: Record<string, number>, origin: number[], width: number, height: number) {
  const [ox, oy, oz] = origin;
  const rad = Math.PI / 180;
  const x = (u - ox) * width * pose.s, y = (v - oy) * height * pose.s, z = -oz * width;
  const x2 = x * Math.cos(pose.rz * rad) - y * Math.sin(pose.rz * rad), y2 = x * Math.sin(pose.rz * rad) + y * Math.cos(pose.rz * rad);
  const y3 = y2 * Math.cos(pose.rx * rad) - z * Math.sin(pose.rx * rad), z3 = y2 * Math.sin(pose.rx * rad) + z * Math.cos(pose.rx * rad);
  const x4 = x2 * Math.cos(pose.ry * rad) + z3 * Math.sin(pose.ry * rad), z4 = -x2 * Math.sin(pose.ry * rad) + z3 * Math.cos(pose.ry * rad);
  const px = ox * width + x4 + pose.x * width, py = oy * height + y3 + pose.y * height, pz = oz * width + z4 + pose.z * width;
  const depth = 1.5 * width;
  const factor = depth / (depth + pz);
  return [width / 2 + (px - width / 2) * factor, height / 2 + (py - height / 2) * factor];
}

/** CSS matrix3d mapping a width×height box onto the quad (top-left, top-right, bottom-right, bottom-left). */
function quadMatrix(quad: number[][], width: number, height: number) {
  const [[x0, y0], [x1, y1], [x2, y2], [x3, y3]] = quad;
  const sx = x0 - x1 + x2 - x3, sy = y0 - y1 + y2 - y3;
  let g = 0, h = 0;
  if (Math.abs(sx) > 1e-9 || Math.abs(sy) > 1e-9) {
    const dx1 = x1 - x2, dx2 = x3 - x2, dy1 = y1 - y2, dy2 = y3 - y2, den = dx1 * dy2 - dx2 * dy1;
    g = (sx * dy2 - dx2 * sy) / den;
    h = (dx1 * sy - sx * dy1) / den;
  }
  const a = x1 - x0 + g * x1, b = x3 - x0 + h * x3, d = y1 - y0 + g * y1, e = y3 - y0 + h * y3;
  return `matrix3d(${a / width},${d / width},0,${g / width},${b / height},${e / height},0,${h / height},0,0,1,0,${x0},${y0},0,1)`;
}

// ---------- Preview ----------

/** Clears what `previewTransition` sets on a preview layer. */
export function resetTransitionStyle(node: HTMLElement) {
  Object.assign(node.style, { transform: "", transformOrigin: "", clipPath: "", filter: "" });
  for (const name of ["mask-image", "-webkit-mask-image", "mask-size", "-webkit-mask-size"]) node.style.removeProperty(name);
}

const fadeTo = (node: HTMLElement, factor: number) => { node.style.opacity = String(Number(node.style.opacity || 1) * factor); };
const setMask = (node: HTMLElement, url: string) => {
  for (const prefix of ["", "-webkit-"]) {
    node.style.setProperty(prefix + "mask-image", `url("${url}")`);
    node.style.setProperty(prefix + "mask-size", "100% 100%");
  }
};
let maskCanvas: HTMLCanvasElement | undefined;

/**
 * Styles the outgoing layer `a` and incoming layer `b` (either may be absent) at progress p.
 * Returns true when the outgoing layer must be drawn above the incoming one.
 */
export function previewTransition(kind: string, option: string | undefined, p: number, a: HTMLElement | null, b: HTMLElement | null) {
  const { fx, dx, dy } = resolve(kind, option);
  if (!fx) return false;
  const sized = a ?? b!;
  const width = sized.offsetWidth || 1, height = sized.offsetHeight || 1;
  const scope: Scope = { dx, dy, a: width / height };
  if (fx.xfade) {
    const ramp = (node: HTMLElement | null, value: number) => node && (node.style.filter = `brightness(${value})`);
    switch (fx.xfade) {
      case "fade": case "dissolve": if (b) fadeTo(b, p); else if (a) fadeTo(a, 1 - p); break;
      case "fadeblack": case "fadewhite": {
        const curve = (t: number) => fx.xfade === "fadeblack" ? 1 - t : 1 + 8 * t;
        if (p < 0.5) { if (b) fadeTo(b, 0); ramp(a, curve(2 * p)); }
        else { if (a) fadeTo(a, 0); ramp(b, curve(2 - 2 * p)); }
        break;
      }
      case "zoomin":
        if (a) { a.style.transform = `scale(${1 + p})`; fadeTo(a, 1 - p); }
        if (b) fadeTo(b, p);
        break;
    }
    return false;
  }
  if (fx.mask) {
    const node = b ?? a!;
    const shows = b ? 1 : 0;
    const expression = compileExpression(fx.mask);
    maskCanvas ??= document.createElement("canvas");
    const columns = 160, rows = Math.max(1, Math.round(columns / scope.a));
    maskCanvas.width = columns;
    maskCanvas.height = rows;
    const context = maskCanvas.getContext("2d")!;
    const image = context.createImageData(columns, rows);
    const registers: number[] = [];
    const pixel: Scope = { ...scope, q: p, u: 0, v: 0 };
    for (let row = 0; row < rows; row++) {
      for (let column = 0; column < columns; column++) {
        pixel.u = (column + 0.5) / columns;
        pixel.v = (row + 0.5) / rows;
        if (expression(pixel, registers) === shows) image.data[(row * columns + column) * 4 + 3] = 255;
      }
    }
    context.putImageData(image, 0, 0);
    setMask(node, maskCanvas.toDataURL());
    return false;
  }
  const pieces = fx.layers ?? [];
  for (const [src, node] of [["a", a], ["b", b]] as const) {
    if (!node) continue;
    const active = pieces.map((piece) => ({ piece, pose: piecePose(piece, p, scope) })).filter(({ piece, pose }) => {
      const [s0, s1] = piece.show ?? [0, 1];
      return piece.src === src && p >= s0 && (p < s1 || s1 === 1) && pose.o > 0;
    });
    if (!active.length) { fadeTo(node, 0); continue; }
    const quad = (item: typeof active[number]) => {
      const origin = (item.piece.origin ?? [0.5, 0.5, 0]).map((value) => evaluate(value, scope));
      const [u0, v0, u1, v1] = (item.piece.rect ?? [0, 0, 1, 1]).map((value) => evaluate(value, scope));
      return [[u0, v0], [u1, v0], [u1, v1], [u0, v1]].map(([u, v]) => projectPoint(u, v, item.pose, origin, width, height));
    };
    const last = active[active.length - 1];
    fadeTo(node, Math.max(...active.map((item) => item.pose.o)));
    if (last.pose.k < 1) node.style.filter = `brightness(${last.pose.k})`;
    if (active.length === 1) {
      const whole = { ...last, piece: { ...last.piece, rect: undefined } };
      node.style.transformOrigin = "0 0";
      node.style.transform = quadMatrix(quad(whole), width, height);
      if (last.piece.rect) {
        const [u0, v0, u1, v1] = last.piece.rect.map((value) => evaluate(value, scope));
        node.style.clipPath = `inset(${v0 * 100}% ${(1 - u1) * 100}% ${(1 - v1) * 100}% ${u0 * 100}%)`;
      }
    } else {
      // Pieces of one layer cannot move separately in the preview; show their projected outlines instead.
      const path = active.map((item) => "M" + quad(item).map(([x, y]) => `${x.toFixed(1)} ${y.toFixed(1)}`).join("L") + "Z").join("");
      setMask(node, "data:image/svg+xml," + encodeURIComponent(
        `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${width} ${height}" preserveAspectRatio="none"><path d="${path}"/></svg>`));
    }
  }
  // The topmost visible piece decides the layer order.
  const visible = pieces.filter((piece) => {
    const [s0, s1] = piece.show ?? [0, 1];
    return (piece.src === "a" ? a : b) && p >= s0 && (p < s1 || s1 === 1);
  });
  return Boolean(a && b) && visible.length > 0 && visible[visible.length - 1].src === "a";
}
