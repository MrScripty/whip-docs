import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { open } from '@tauri-apps/plugin-dialog';

import type { Event } from '../wire/Event.ts';
import type { Reply } from '../wire/Reply.ts';
import { toRefused, type Link } from './link.ts';

export const desktop: Link = {
  async ask(request) {
    try {
      return await invoke<Reply>('request', { request });
    } catch (cause) {
      throw toRefused(cause);
    }
  },
  listen: (hear) => listen<Event>('happened', ({ payload }) => hear(payload)),
  async chooseFolder() {
    return open({ directory: true, multiple: false, title: 'Open a project folder' });
  },
  say: (text) => void invoke('say', { text }),
};
