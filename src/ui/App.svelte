<script lang="ts">
  import { onMount } from 'svelte';

  import type { Link } from '../link/link.ts';
  import type { SiteScene } from '../scene/SiteScene.ts';
  import Finder from './Finder.svelte';
  import Key from './Key.svelte';
  import Model from './Model.svelte';
  import Outline from './Outline.svelte';
  import Panel from './Panel.svelte';
  import { Session } from './session.svelte.ts';
  import Timeline from './Timeline.svelte';
  import Trail from './Trail.svelte';
  import Working from './Working.svelte';

  let { link }: { link: Link } = $props();

  // svelte-ignore state_referenced_locally
  const session = new Session(link);
  const PANEL = 360;
  let width = $state(1280);
  let outline = $state(false);
  let flat = $state(false);
  let key = $state(false);
  let scene = $state.raw<SiteScene | null>(null);
  let finder = $state<Finder>();
  const inset = $derived(session.selection ? Math.min(0.6, PANEL / width) : 0);

  /** Files that are shown but not read yet. */
  const left = $derived.by(() => {
    void session.revision;
    let count = 0;
    for (const node of session.project?.nodes.values() ?? []) if (node.unread === 'later') count += 1;
    return count;
  });

  onMount(() => {
    let stop = () => {};
    let gone = false;
    session.start().then(
      (listening) => {
        if (gone) listening();
        else stop = listening;
      },
      (cause: unknown) => (session.trouble = cause instanceof Error ? cause.message : String(cause)),
    );
    return () => {
      gone = true;
      stop();
    };
  });

  function back(): void {
    if (session.followed) session.letGo();
    else {
      const parent = session.path.at(-2);
      const leaving = session.selected !== null;
      session.select(parent && parent.parent !== null ? parent.id : null);
      if (leaving && session.selected === null) scene?.whole();
    }
  }

  function press(event: KeyboardEvent): void {
    const typing = event.target instanceof HTMLInputElement || event.target instanceof HTMLTextAreaElement;
    if ((event.key === 'k' && (event.ctrlKey || event.metaKey)) || (event.key === '/' && !typing)) finder?.focus();
    else if (event.key === 'Escape' && !typing) back();
    else return;
    event.preventDefault();
  }

  $effect(() => session.tell(session.trouble ?? ''));
</script>

<svelte:window bind:innerWidth={width} onkeydown={press} />

<main class={{ flat }}>
  {#if !flat}
    <Model {session} {inset} ready={(made) => (scene = made)} unable={() => (flat = outline = true)} />
  {/if}

  {#if session.project}
    <header>
      <button type="button" class="fold" aria-expanded={outline} onclick={() => (outline = !outline)}>Outline</button>
      <Trail {session} whole={() => scene?.whole()} />
      <div class="right" style:margin-right="{session.selection ? PANEL : 0}px">
        <Finder {session} bind:this={finder} />
      </div>
    </header>
    <div class="working" style:left="{outline ? 310 : 20}px"><Working {session} /></div>
    {#if outline}
      <aside class="outline"><Outline {session} /></aside>
    {/if}
    {#if session.selection}
      <aside class="panel" style:width="{PANEL}px" aria-label="About {session.selection.name}">
        <button type="button" class="close" aria-label="Close" onclick={() => session.select(null)}>
          <svg viewBox="0 0 12 12" width="12" height="12" aria-hidden="true"><path d="M1 1l10 10M11 1L1 11" /></svg>
        </button>
        <Panel {session} />
      </aside>
    {/if}
  {:else}
    <section class="welcome">
      {#if session.busy}
        <h1>Reading the project</h1>
        {#if session.reading}
          <p>{session.reading.done.toLocaleString('en')} of {session.reading.total.toLocaleString('en')} files</p>
        {/if}
      {:else}
        <h1>See what your software is made of</h1>
        <p>Open a folder of source code. It is read on this computer and stays there.</p>
        <button type="button" class="open" onclick={() => session.choose()}>Open a folder</button>
      {/if}
    </section>
  {/if}

  <footer style:margin-right="{session.selection ? PANEL : 0}px">
    <p role="status" class={{ unseen: !session.trouble && !session.truncated && left === 0 }}>
      {#if session.trouble}{session.trouble}
      {:else if session.truncated}This project is very large, so only its first files are shown.
      {:else if left > 0}{left.toLocaleString('en')} paler files are read when you come near them.
      {/if}
    </p>
    {#if session.project}
      {#if key}<div class="keyed"><Key /></div>{/if}
      <button type="button" aria-expanded={key} aria-controls="key" onclick={() => (key = !key)}>Key</button>
      <button type="button" onclick={() => session.choose()}>Open another folder</button>
      {#if session.timeline.moments.length > 0}<Timeline {session} />{/if}
    {/if}
  </footer>
</main>

<style>
  main {
    position: relative;
    height: 100%;
    overflow: hidden;
  }

  header {
    position: absolute;
    inset: 0 0 auto 0;
    display: flex;
    align-items: baseline;
    gap: 22px;
    padding: 12px 20px 22px;
    pointer-events: none;
    isolation: isolate;
  }

  header::before {
    content: '';
    position: absolute;
    inset: 0 0 auto;
    height: 66px;
    background: linear-gradient(var(--ground) 62%, transparent);
    z-index: -1;
  }

  .working {
    position: absolute;
    top: 62px;
    pointer-events: none;
  }

  .fold,
  .right,
  header > :global(nav) {
    pointer-events: auto;
  }

  .right {
    margin-left: auto;
  }

  .fold {
    color: var(--pencil);
    padding: 6px 0;
  }

  .fold:hover,
  .fold[aria-expanded='true'] {
    color: var(--ink);
  }

  aside {
    position: absolute;
    background: var(--sheet);
    overflow: auto;
    overscroll-behavior: contain;
  }

  .outline {
    top: 56px;
    left: 0;
    bottom: 48px;
    width: 290px;
    padding: 8px 0;
    border: solid var(--line);
    border-width: 1px 1px 1px 0;
  }

  .panel {
    inset: 0 0 0 auto;
    max-width: 100%;
    padding: 18px 20px 28px;
    border-left: 1px solid var(--line);
  }

  .close {
    position: absolute;
    top: 14px;
    right: 12px;
    padding: 8px;
  }

  .close path {
    stroke: var(--pencil);
    stroke-width: 1.4;
  }

  .close:hover path {
    stroke: var(--ink);
  }

  .welcome {
    position: absolute;
    left: clamp(24px, 9vw, 140px);
    bottom: clamp(70px, 18vh, 200px);
    max-width: 460px;
    pointer-events: none;
  }

  h1 {
    margin: 0 0 10px;
    font-size: 38px;
    font-weight: 640;
    font-stretch: 116%;
    line-height: 1.08;
    letter-spacing: -0.01em;
  }

  .open {
    margin-top: 20px;
    padding: 9px 18px;
    background: var(--ink);
    color: var(--ground);
    font-weight: 560;
    pointer-events: auto;
  }

  footer {
    position: absolute;
    left: 20px;
    right: 20px;
    bottom: 12px;
    display: flex;
    gap: 24px;
    align-items: end;
    color: var(--pencil);
    pointer-events: none;
    isolation: isolate;
  }

  footer::before {
    content: '';
    position: absolute;
    inset: -16px -20px -12px;
    background: linear-gradient(transparent, var(--ground) 34%);
    z-index: -1;
  }

  .keyed {
    position: absolute;
    left: 0;
    bottom: 34px;
    pointer-events: auto;
  }

  footer button[aria-expanded='true'],
  footer button:hover {
    color: var(--ink);
  }

  footer button {
    pointer-events: auto;
  }

  .flat .outline {
    width: auto;
    right: 0;
    border-width: 1px 0;
  }
</style>
