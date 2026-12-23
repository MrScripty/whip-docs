const DAY = new Intl.DateTimeFormat(undefined, { day: 'numeric', month: 'long', year: 'numeric' });
const DAY_NEAR = new Intl.DateTimeFormat(undefined, { day: 'numeric', month: 'long' });
const TIME = new Intl.DateTimeFormat(undefined, { hour: '2-digit', minute: '2-digit' });

export function day(at: number): string {
  return DAY.format(at);
}

/** As a person would say it: the time for today, the year only when it is another. */
export function when(at: number, now = Date.now()): string {
  const [then, today] = [new Date(at), new Date(now)];
  if (then.toDateString() === today.toDateString()) return `Today, ${TIME.format(then)}`;
  const day = then.getFullYear() === today.getFullYear() ? DAY_NEAR : DAY;
  return `${day.format(then)}, ${TIME.format(then)}`;
}
