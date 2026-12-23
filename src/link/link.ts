import type { Event } from '../wire/Event.ts';
import type { Refusal } from '../wire/Refusal.ts';
import type { RefusalCode } from '../wire/RefusalCode.ts';
import type { Reply } from '../wire/Reply.ts';
import type { Request } from '../wire/Request.ts';

/** The one way to the backend: ask, or listen to what happens. */
export interface Link {
  ask(request: Request): Promise<Reply>;
  listen(hear: (event: Event) => void): Promise<() => void>;
  /** A folder the person picked, or nothing when they changed their mind. */
  chooseFolder(): Promise<string | null>;
  /** Has a screen reader say what a live region now holds, where the window does not do so itself. */
  say(text: string): void;
}

export class Refused extends Error {
  readonly code: RefusalCode;

  constructor(refusal: Refusal) {
    super(refusal.message);
    this.code = refusal.code;
  }
}

type Is = Reply['is'];
type ValueOf<K extends Is> = Extract<Reply, { is: K; value: unknown }>['value'];

/** Asks for something that has one kind of answer. */
export async function get<K extends Extract<Reply, { value: unknown }>['is']>(link: Link, request: Request, is: K): Promise<ValueOf<K>> {
  const reply = await link.ask(request);
  if (reply.is !== is) throw new Error(`Asked for ${is} and was given ${reply.is}.`);
  return (reply as Extract<Reply, { is: K; value: unknown }>).value as ValueOf<K>;
}

export function toRefused(cause: unknown): unknown {
  const refusal = cause as Partial<Refusal> | null;
  return typeof refusal === 'object' && refusal !== null && typeof refusal.code === 'string' && typeof refusal.message === 'string'
    ? new Refused(refusal as Refusal)
    : cause;
}
