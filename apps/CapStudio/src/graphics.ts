export const graphicKinds = ["text", "rectangle", "ellipse", "triangle", "arrow", "callout", "zoom", "blur"] as const;
/** Kinds that carry text, and region kinds whose whole 1280×720 frame marks a canvas area instead of drawing. */
export const textKinds = ["text", "callout"] as const;
export const regionKinds = ["zoom", "blur"] as const;
export const isTextKind = (kind: string): kind is typeof textKinds[number] => (textKinds as readonly string[]).includes(kind);
export const isRegionKind = (kind: string): kind is typeof regionKinds[number] => (regionKinds as readonly string[]).includes(kind);
export const textAlignments = ["left", "center", "right"] as const;
export type GraphicKind = typeof graphicKinds[number];
export type TextAlignment = typeof textAlignments[number];
export type Graphic = { color: string; layout?: { size: [number, number]; background?: string } } & (
  { kind: "text"; text: string; fontSize: number; align: TextAlignment } |
  { kind: "callout"; text: string; fontSize: number; align: TextAlignment; tailX?: number; tailY?: number } |
  { kind: Exclude<GraphicKind, typeof textKinds[number]> }
);

export const graphicWidth = 1280;
export const graphicHeight = 720;
export const DEFAULT_CALLOUT_TAIL: readonly [number, number] = [300, 680];

export function calloutTail(graphic: Extract<Graphic, { kind: "callout" }>): [number, number] {
  const x = graphic.tailX ?? DEFAULT_CALLOUT_TAIL[0];
  const y = graphic.tailY ?? DEFAULT_CALLOUT_TAIL[1];
  return [
    Math.min(graphicWidth - 16, Math.max(16, Math.round(x))),
    Math.min(graphicHeight - 16, Math.max(16, Math.round(y))),
  ];
}

function textLines(context: CanvasRenderingContext2D, text: string, maxWidth: number) {
  return text.split("\n").flatMap((paragraph) => {
    const lines: string[] = [];
    let line = "";
    for (const token of paragraph.match(/\S+|\s+/gu) ?? []) {
      if (line && context.measureText(line + token).width > maxWidth) {
        lines.push(line.trimEnd());
        line = "";
      }
      if (context.measureText(token).width <= maxWidth) {
        line += line ? token : token.trimStart();
        continue;
      }
      for (const character of token.trimStart()) {
        if (line && context.measureText(line + character).width > maxWidth) {
          lines.push(line);
          line = "";
        }
        line += character;
      }
    }
    return [...lines, line.trimEnd()];
  });
}

export function drawGraphic(graphic: Graphic, canvas: HTMLCanvasElement) {
  const [width, height] = graphic.layout?.size ?? [graphicWidth, graphicHeight];
  canvas.width = width;
  canvas.height = height;
  const context = canvas.getContext("2d");
  if (!context) return;
  if (graphic.layout && (graphic.kind === "text" || graphic.kind === "callout")) {
    const inset = Math.min(8, width / 10, height / 10);
    if (graphic.layout.background) {
      context.fillStyle = graphic.layout.background;
      context.beginPath();
      context.roundRect(0, 0, width, height, graphic.kind === "callout" ? inset : 0);
      context.fill();
    }
    let font = Math.min(graphic.fontSize, Math.max(1, Math.floor(height)));
    let lines: string[];
    do {
      context.font = font + "px system-ui, sans-serif";
      lines = textLines(context, graphic.text, Math.max(1, width - inset * 2));
      if (lines.length * font * 1.1 <= height) break;
      font--;
    } while (font > 1);
    context.fillStyle = graphic.color;
    context.textAlign = graphic.align;
    context.textBaseline = "middle";
    const x = { left: inset, center: width / 2, right: width - inset }[graphic.align];
    lines.forEach((line, i) => context.fillText(line, x, height / 2 + (i - (lines.length - 1) / 2) * font * 1.1));
    return;
  }
  context.fillStyle = graphic.color;
  if (graphic.kind === "zoom" || graphic.kind === "blur") {
    // Editor-only outline; the renderer uses the frame as a region and never draws this image.
    context.fillStyle = graphic.kind === "blur" ? "rgba(255,255,255,.14)" : "rgba(141,114,223,.10)";
    context.fillRect(0, 0, graphicWidth, graphicHeight);
    context.setLineDash([36, 22]);
    context.lineWidth = 12;
    context.strokeStyle = graphic.color;
    context.strokeRect(6, 6, graphicWidth - 12, graphicHeight - 12);
    return;
  }
  if (graphic.kind === "callout") {
    const [tx, ty] = calloutTail(graphic);
    const cx = 640;
    const cy = 312;
    const vx = tx - cx;
    const vy = ty - cy;
    const len = Math.hypot(vx, vy);
    if (len > 1) {
      const nx = -vy / len;
      const ny = vx / len;
      const halfBase = 84;
      context.beginPath();
      context.moveTo(cx + nx * halfBase, cy + ny * halfBase);
      context.lineTo(tx, ty);
      context.lineTo(cx - nx * halfBase, cy - ny * halfBase);
      context.closePath();
      context.fill();
    }
    context.beginPath();
    context.roundRect(96, 96, 1088, 432, 64);
    context.fill();
    context.fillStyle = luminance(graphic.color) > 0.55 ? "#161620" : "#ffffff";
  }
  if (graphic.kind === "text" || graphic.kind === "callout") {
    const callout = graphic.kind === "callout";
    let font = graphic.fontSize;
    let lines: string[];
    do {
      context.font = "600 " + font + "px system-ui, sans-serif";
      lines = textLines(context, graphic.text, callout ? 960 : 1120);
      if (lines.length * font * 1.2 <= (callout ? 380 : 620)) break;
      font--;
    } while (font > 0);
    const spacing = font * 1.2;
    const x = callout ? { left: 160, center: 640, right: 1120 }[graphic.align] : { left: 80, center: 640, right: 1200 }[graphic.align];
    context.textAlign = graphic.align;
    context.textBaseline = "middle";
    context.lineWidth = Math.max(1, font / 12);
    context.lineJoin = "round";
    context.strokeStyle = "#161620";
    lines.forEach((line, index) => {
      const y = (callout ? 312 : 360) + (index - (lines.length - 1) / 2) * spacing;
      if (!callout) context.strokeText(line, x, y);
      context.fillText(line, x, y);
    });
  } else if (graphic.kind === "rectangle") {
    context.fillRect(384, 216, 512, 288);
  } else if (graphic.kind === "ellipse") {
    context.beginPath();
    context.ellipse(640, 360, 256, 144, 0, 0, 2 * Math.PI);
    context.fill();
  } else {
    const points = graphic.kind === "triangle"
      ? [[640, 216], [896, 504], [384, 504]]
      : [[384, 306], [704, 306], [704, 216], [896, 360], [704, 504], [704, 414], [384, 414]];
    context.beginPath();
    for (const [x, y] of points) context.lineTo(x, y);
    context.closePath();
    context.fill();
  }
}

function luminance(hex: string) {
  const [r, g, b] = [1, 3, 5].map((at) => parseInt(hex.slice(at, at + 2), 16) / 255);
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}
