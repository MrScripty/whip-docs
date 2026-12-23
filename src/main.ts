import { mount } from 'svelte';

import type { Link } from './link/link.ts';
import App from './ui/App.svelte';
import './ui/base.css';

const target = document.getElementById('app');
if (!target) throw new Error('The page has no place for the interface.');

/** `vite build --mode bridge` makes the build that browser tests use. */
const link: Link =
  import.meta.env.MODE === 'bridge'
    ? (await import('./link/bridge.ts')).bridge(new URL(location.href))
    : (await import('./link/desktop.ts')).desktop;

mount(App, { target, props: { link } });
