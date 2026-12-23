/** Names on the model, on a flat layer above it. Names never overlap: the more
 * important one stays and the other waits until there is room. */
export interface Label {
  text: string;
  x: number;
  y: number;
  /** Larger is placed first. */
  rank: number;
  style: LabelStyle;
  color: string;
  /** The surface it lies on, drawn around it to keep it readable over threads. */
  halo: string;
  alpha: number;
  /** Writes on paper instead of on the model. */
  paper?: string;
}

export type LabelStyle = 'region' | 'place' | 'part' | 'detail' | 'words';

/** Wide for regions and narrow for details, as on a map. */
const FONT: Record<LabelStyle, { font: string; size: number }> = {
  region: { font: '600 semi-expanded 13px "Archivo Variable"', size: 13 },
  place: { font: '560 12.5px "Archivo Variable"', size: 12.5 },
  part: { font: '500 semi-condensed 12px "Archivo Variable"', size: 12 },
  detail: { font: '440 condensed 11.5px "Archivo Variable"', size: 11.5 },
  words: { font: '460 14px "Source Serif 4 Variable"', size: 14 },
};

export class Labels {
  private readonly context: CanvasRenderingContext2D;
  private readonly widths = new Map<string, number>();
  private readonly canvas: HTMLCanvasElement;

  constructor(canvas: HTMLCanvasElement) {
    const context = canvas.getContext('2d');
    if (!context) throw new Error('This view cannot show names.');
    this.canvas = canvas;
    this.context = context;
  }

  /** Fonts can arrive after the first drawing; measured widths are then wrong. */
  forget(): void {
    this.widths.clear();
  }

  draw(labels: Label[], width: number, height: number, ratio: number): void {
    const { canvas, context } = this;
    if (canvas.width !== Math.round(width * ratio) || canvas.height !== Math.round(height * ratio)) {
      canvas.width = Math.round(width * ratio);
      canvas.height = Math.round(height * ratio);
    }
    context.setTransform(ratio, 0, 0, ratio, 0, 0);
    context.clearRect(0, 0, width, height);
    context.textAlign = 'center';
    context.textBaseline = 'middle';
    context.lineJoin = 'round';
    const taken = new Taken(width, height);
    labels.sort((a, b) => b.rank - a.rank);
    for (const label of labels) {
      if (label.alpha < 0.05) continue;
      if (label.paper) {
        this.write(label, label.paper, taken);
        continue;
      }
      const { font, size } = FONT[label.style];
      const wide = this.measure(label.text, font);
      if (!taken.claim(label.x - wide / 2 - 4, label.y - size * 0.62, wide + 8, size * 1.24)) continue;
      context.font = font;
      context.globalAlpha = label.alpha;
      context.strokeStyle = label.halo;
      context.lineWidth = 3.4;
      context.strokeText(label.text, label.x, label.y);
      context.fillStyle = label.color;
      context.fillText(label.text, label.x, label.y);
    }
    context.globalAlpha = 1;
  }

  /** A few lines on a sheet whose lower left corner is the given point. */
  private write(label: Label, paper: string, taken: Taken): void {
    const { context } = this;
    const { font, size } = FONT[label.style];
    const lines = wrap(label.text, 210, 4, (text) => this.measure(text, font));
    const wide = Math.max(...lines.map((line) => this.measure(line, font))) + 20;
    const high = lines.length * size * 1.36 + 14;
    if (!taken.claim(label.x, label.y - high, wide, high)) return;
    context.globalAlpha = label.alpha;
    context.fillStyle = paper;
    context.fillRect(label.x, label.y - high, wide, high);
    context.fillStyle = label.color;
    context.font = font;
    context.textAlign = 'left';
    lines.forEach((line, at) => context.fillText(line, label.x + 10, label.y - high + 7 + size * 1.36 * (at + 0.5)));
    context.textAlign = 'center';
  }

  private measure(text: string, font: string): number {
    const key = font + text;
    const known = this.widths.get(key);
    if (known !== undefined) return known;
    this.context.font = font;
    const width = this.context.measureText(text).width;
    if (this.widths.size > 20_000) this.widths.clear();
    this.widths.set(key, width);
    return width;
  }
}

/** Breaks text into lines of a width, and ends with an ellipsis when it does not fit. */
export function wrap(text: string, width: number, most: number, measure: (text: string) => number): string[] {
  const lines: string[] = [];
  let line = '';
  const words = text.trim().split(/\s+/);
  for (const [at, word] of words.entries()) {
    const longer = line ? `${line} ${word}` : word;
    if (measure(longer) <= width || !line) {
      line = longer;
      continue;
    }
    if (lines.length === most - 1) return [...lines, `${line} …`];
    lines.push(line);
    line = words[at] ?? '';
  }
  return [...lines, line];
}

/** Space already used, looked up by coarse cells. */
export class Taken {
  private readonly cells = new Map<number, [number, number, number, number][]>();
  private readonly width: number;
  private readonly height: number;

  constructor(width: number, height: number) {
    this.width = width;
    this.height = height;
  }

  claim(x: number, y: number, w: number, h: number): boolean {
    if (x + w < 0 || y + h < 0 || x > this.width || y > this.height) return false;
    const keys: number[] = [];
    for (let cx = Math.floor(x / CELL); cx <= Math.floor((x + w) / CELL); cx += 1) {
      for (let cy = Math.floor(y / CELL); cy <= Math.floor((y + h) / CELL); cy += 1) {
        const key = cx * 4096 + cy;
        for (const [ox, oy, ow, oh] of this.cells.get(key) ?? []) {
          if (x < ox + ow && ox < x + w && y < oy + oh && oy < y + h) return false;
        }
        keys.push(key);
      }
    }
    for (const key of keys) {
      const cell = this.cells.get(key);
      if (cell) cell.push([x, y, w, h]);
      else this.cells.set(key, [[x, y, w, h]]);
    }
    return true;
  }
}

const CELL = 64;
