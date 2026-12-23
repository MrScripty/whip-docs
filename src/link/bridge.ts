import type { Event } from '../wire/Event.ts';
import type { Reply } from '../wire/Reply.ts';
import { toRefused, type Link } from './link.ts';

/** Reaches the backend through `whip-bridge`, for tests in a browser. */
export function bridge(address: URL): Link {
  const token = address.searchParams.get('token') ?? '';
  return {
    async ask(request) {
      const response = await fetch('/request', { method: 'POST', headers: { 'x-whip-token': token }, body: JSON.stringify(request) });
      if (response.status === 422) throw toRefused(await response.json());
      if (!response.ok) throw new Error(`The bridge answered ${response.status}.`);
      return (await response.json()) as Reply;
    },
    async listen(hear) {
      const events = new EventSource(`/events?token=${token}`);
      events.onmessage = ({ data }: MessageEvent<string>) => hear(JSON.parse(data) as Event);
      await new Promise((resolve, reject) => {
        events.onopen = resolve;
        events.onerror = reject;
      });
      return () => events.close();
    },
    chooseFolder: async () => address.searchParams.get('open'),
    say: () => {},
  };
}
