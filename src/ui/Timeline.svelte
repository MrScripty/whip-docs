<script lang="ts">
  import { day, when } from './dates.ts';
  import type { Session } from './session.svelte.ts';
  import { indexOf, track } from './track.ts';

  let { session }: { session: Session } = $props();

  const HIGH = 30;
  let width = $state(600);
  const moments = $derived(session.timeline.moments);
  const drawn = $derived(track(moments, width));
  const count = $derived(moments.length);
  /** Counted from the oldest; past the last one lies the present. */
  const at = $derived(session.moment === null ? count : count - 1 - moments.findIndex(({ commit }) => commit === session.moment));
  const shown = $derived(session.moment === null ? null : moments[count - 1 - at]);
  /** Commits that changed what is selected stay strong, the rest steps back. */
  const touched = $derived(session.past && session.selection?.parent !== null ? new Set(session.past.changes.map(({ commit }) => commit)) : null);
  const lines = $derived.by(() => {
    const draw = (ticks: typeof drawn.ticks) => ticks.map(({ x, height }) => `M${x + 1.5} ${HIGH}v${-height * (HIGH - 9)}`).join('');
    const strong = touched ? drawn.ticks.filter(({ commits }) => commits.some((commit) => touched.has(commit))) : drawn.ticks;
    return { faint: touched ? draw(drawn.ticks) : '', strong: draw(strong) };
  });
  const said = $derived.by(() => {
    const { selection, project } = session;
    return session.words.quotes.map((quote) => ({
      id: quote.id,
      x: drawn.at(indexOf(moments, quote.at)),
      about: !selection || !project || quote.about.some(({ now }) => project.contains(selection.id, project.nearest(now).id)),
    }));
  });

  function go(index: number): void {
    void session.travel(index >= count ? null : (moments[count - 1 - index]?.commit ?? null));
  }
</script>

<div class="timeline">
  <p class="shown">
    {#if shown}
      <strong>{when(shown.at)}</strong>
      <span>{shown.subject}</span>
      <button type="button" onclick={() => go(count)}>Back to now</button>
    {/if}
  </p>
  <div class="track" bind:clientWidth={width}>
    <svg {width} height={HIGH + 16} aria-hidden="true">
      <path class="faint" d={lines.faint} />
      <path class={{ strong: true, touched: touched !== null }} d={lines.strong} />
      {#each said as { id, x, about } (id)}
        <rect class={{ about }} x={x - 3} y="0" width="7" height="6" />
      {/each}
      {#each drawn.dates as { x, text } (x)}
        <text x={x + 1} y={HIGH + 13}>{text}</text>
      {/each}
      {#if drawn.dates.length === 0 && moments.length > 0}
        <text class="since" x={drawn.at(0) - 10} y={HIGH}>Since {day(moments.at(-1)?.at ?? 0)}</text>
      {/if}
      <text class="now" x={width} y={HIGH + 13}>Now</text>
      <path class="here" d="M{Math.min(drawn.at(at) + 1.5, width - 1)} 0v{HIGH + 1}" />
    </svg>
    <input
      type="range"
      min="0"
      max={count}
      value={at}
      aria-label="Moment that is shown"
      aria-valuetext={shown ? `${when(shown.at)}, ${shown.subject}` : 'Now'}
      style:left="{drawn.at(0) - 8}px"
      oninput={(event) => go(event.currentTarget.valueAsNumber)}
    />
    <div class="focus" style:left="{drawn.at(0) - 8}px"></div>
  </div>
</div>

<style>
  .timeline {
    flex: 1;
    min-width: 0;
    pointer-events: auto;
  }

  .track {
    position: relative;
    height: 46px;
  }

  .shown {
    display: flex;
    gap: 12px;
    justify-content: flex-end;
    min-height: 22px;
    margin-bottom: 4px;
    color: var(--ink);
  }

  .shown strong {
    font-weight: 620;
    white-space: nowrap;
  }

  .shown span {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .shown button {
    flex: none;
    text-decoration: underline;
    text-underline-offset: 3px;
  }

  svg {
    position: absolute;
    inset: 0;
    overflow: visible;
  }

  path {
    fill: none;
    stroke: var(--pencil);
    stroke-width: 2;
  }

  .faint {
    opacity: 0.28;
  }

  .strong {
    opacity: 0.75;
  }

  .touched {
    stroke: var(--ink);
    opacity: 1;
  }

  .here {
    stroke: var(--ink);
    stroke-width: 2.5;
  }

  rect {
    fill: light-dark(#ffdf5e, #f2cf4a);
    stroke: light-dark(#a87a00, transparent);
    stroke-width: 0.6;
    opacity: 0.35;
  }

  .about {
    opacity: 1;
  }

  text {
    font: 440 12px var(--ui);
    font-stretch: 88%;
    fill: var(--pencil);
  }

  .since {
    text-anchor: end;
  }

  .now {
    text-anchor: end;
    fill: var(--ink);
  }

  /* The drawing above is the control; this makes it one for pointer, keys and names. */
  input {
    position: absolute;
    top: -4px;
    right: -8px;
    height: 40px;
    margin: 0;
    opacity: 0;
    cursor: ew-resize;
  }

  input:focus-visible ~ .focus {
    outline: 2px solid var(--ink);
  }

  .focus {
    position: absolute;
    top: -5px;
    right: -8px;
    height: 56px;
    pointer-events: none;
  }
</style>
