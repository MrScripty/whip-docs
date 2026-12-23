import type { Moment } from '../wire/Moment.ts';

/** One upright line of the timeline. Neighbouring commits share one when space is short. */
export interface Tick {
  x: number;
  /** 0 to 1, by the number of files changed. */
  height: number;
  commits: string[];
}

export interface Track {
  ticks: Tick[];
  /** Months or years, where there is room to name them. */
  dates: { x: number; text: string }[];
  /** Position of a moment, counted from the oldest; the count itself is the present. */
  at(index: number): number;
}

const WIDEST = 16;
const TICK = 3;

/** Commits stand in order and evenly spaced: what matters is before and after. */
export function track(moments: readonly Moment[], width: number): Track {
  const oldest = moments.toReversed();
  const step = Math.min(WIDEST, width / Math.max(1, oldest.length));
  const start = width - step * oldest.length;
  const at = (index: number) => start + step * index;
  const bins = new Map<number, { files: number; commits: string[] }>();
  oldest.forEach((moment, index) => {
    const x = step >= TICK ? at(index) : Math.floor(at(index) / TICK) * TICK;
    const bin = bins.get(x);
    if (bin) {
      bin.files += moment.files;
      bin.commits.push(moment.commit);
    } else bins.set(x, { files: moment.files, commits: [moment.commit] });
  });
  const most = Math.max(1, ...[...bins.values()].map((bin) => Math.log2(bin.files + 1)));
  const ticks = [...bins].map(([x, { files, commits }]) => ({ x, height: 0.18 + (0.82 * Math.log2(files + 1)) / most, commits }));

  const dates: Track['dates'] = [];
  const span = (oldest.at(-1)?.at ?? 0) - (oldest[0]?.at ?? 0);
  const years = span > 3 * 365 * 86_400_000;
  const name = new Intl.DateTimeFormat(undefined, years ? { year: 'numeric' } : { month: 'short', year: 'numeric' });
  let last = '';
  let end = -Infinity;
  oldest.forEach((moment, index) => {
    const text = name.format(moment.at);
    if (text === last) return;
    last = text;
    const x = at(index);
    if (x < end || x > width - 90) return;
    dates.push({ x, text });
    end = x + text.length * 7 + 26;
  });
  return { ticks, dates, at };
}

/** Where a time falls among the moments, counted from the oldest. */
export function indexOf(moments: readonly Moment[], at: number): number {
  let [low, high] = [0, moments.length];
  while (low < high) {
    const middle = (low + high) >> 1;
    // Moments come newest first.
    if ((moments[middle]?.at ?? 0) > at) low = middle + 1;
    else high = middle;
  }
  return moments.length - low;
}
