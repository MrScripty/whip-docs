import type { Kind } from '../wire/Kind.ts';

/**
 * Board, wood and acrylic, as in an architect's model. Material says what sort of thing
 * a part is; the only strong colours are the ones that mean something.
 */
export interface Palette {
  ground: string;
  /** Terraces, from the lowest to the highest. */
  board: readonly string[];
  file: string;
  wood: string;
  acrylic: string;
  type: string;
  ink: string;
  pencil: string;
  /** Changed since the last commit, or right now. */
  red: string;
  /** The body of something changed, under its red line. */
  changed: string;
  /** Your words. */
  paper: string;
  /** What came of your words, as a line. */
  consequence: string;
  /** What the selection relies on, and what relies on it. */
  relies: string;
  used: string;
  shadow: number;
}

export const LIGHT: Palette = {
  ground: '#c9d3d9',
  board: ['#c3ced5', '#cfd9df', '#dae2e7', '#e3eaee', '#eaf0f2'],
  file: '#ffffff',
  wood: '#e2c48d',
  acrylic: '#8fb0c2',
  type: '#eef1f2',
  ink: '#1d2a33',
  pencil: '#6b7b86',
  red: '#d6382c',
  changed: '#e88a6b',
  paper: '#ffdf5e',
  consequence: '#a87a00',
  relies: '#2257c9',
  used: '#0b7f72',
  shadow: 0.34,
};

export const DARK: Palette = {
  ground: '#1a2329',
  board: ['#1f2a31', '#26333b', '#2f3e48', '#384a55', '#40535f'],
  file: '#465964',
  wood: '#a58d62',
  acrylic: '#6b8796',
  type: '#3f515c',
  ink: '#e6edf1',
  pencil: '#8fa1ad',
  red: '#ff6b57',
  changed: '#c4694f',
  paper: '#f2cf4a',
  consequence: '#f2cf4a',
  relies: '#79a5ff',
  used: '#4cc4b2',
  shadow: 0.5,
};

export function material(palette: Palette, kind: Kind, depth: number): string {
  switch (kind) {
    case 'directory':
      return palette.board[Math.min(depth, palette.board.length - 1)] ?? palette.file;
    case 'file':
      return palette.file;
    case 'function':
    case 'method':
      return palette.wood;
    case 'data':
      return palette.acrylic;
    default:
      return palette.type;
  }
}
