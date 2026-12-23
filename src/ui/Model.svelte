<script lang="ts">
  import { onMount } from 'svelte';

  import { SiteScene, type Beyond } from '../scene/SiteScene.ts';
  import type { Session } from './session.svelte.ts';

  let { session, inset, ready, unable }: { session: Session; inset: number; ready: (scene: SiteScene) => void; unable: () => void } = $props();

  let host: HTMLDivElement;
  let canvas: HTMLCanvasElement;
  let names: HTMLCanvasElement;
  let beyond = $state<Beyond>({ left: 0, right: 0, top: 0, bottom: 0 });
  let scene = $state.raw<SiteScene | null>(null);

  onMount(() => {
    let made: SiteScene;
    try {
      made = new SiteScene(canvas, names, {
        pick: (id, more) => (more && id !== null ? session.toggle(id) : session.select(id)),
        pickNote: (id) => session.read(id),
        pickValue: (step) => void session.follow(step, 'origin'),
        hover: () => {},
        wantInside: async (id) => {
          const node = session.project?.nodes.get(id);
          const trace = node && (await session.inside(node.key));
          if (trace) made.showInside(id, trace);
        },
        beyond: (sides) => {
          if (Object.keys(sides).some((side) => Math.abs(sides[side as keyof Beyond] - beyond[side as keyof Beyond]) > 0.02)) beyond = sides;
        },
      });
    } catch {
      unable();
      return;
    }
    const still = matchMedia('(prefers-reduced-motion: reduce)');
    const dark = matchMedia('(prefers-color-scheme: dark)');
    const adapt = () => {
      made.setStill(still.matches);
      made.setTheme(dark.matches);
    };
    adapt();
    still.addEventListener('change', adapt);
    dark.addEventListener('change', adapt);
    const size = new ResizeObserver(() => made.resize(host.clientWidth, host.clientHeight, devicePixelRatio));
    size.observe(host);
    made.resize(host.clientWidth, host.clientHeight, devicePixelRatio);
    session.onopen = (project) => made.open(project);
    session.onpatch = (patch) => made.update(patch);
    session.ontravel = (patch, home) => made.travel(patch, home);
    if (session.project) made.open(session.project);
    scene = made;
    if (import.meta.env.MODE === 'bridge') Object.assign(globalThis, { whipScene: made });
    ready(made);
    return () => {
      session.onopen = () => {};
      session.onpatch = () => {};
      session.ontravel = () => {};
      size.disconnect();
      still.removeEventListener('change', adapt);
      dark.removeEventListener('change', adapt);
      made.dispose();
    };
  });

  $effect(() => scene?.setInset(inset));
  $effect(() => scene?.select(session.selected));
  $effect(() => scene?.choose(session.also));
  $effect(() => {
    const { project, notes, quote } = session;
    if (!project) return;
    const changed = (keys: string[]) => [...new Set(keys.map((key) => project.nearest(key).id))];
    scene?.pin(
      notes.map(({ quote: said, on }) => ({ id: said.id, text: said.text, on, changed: changed(said.outcomes.flatMap((outcome) => outcome.changed)) })),
      quote,
    );
  });
  $effect(() => {
    const { project, runs } = session;
    if (!project) return;
    void session.revision;
    const busy = runs.flatMap(({ id, status, doing }) =>
      status === null && doing?.key ? [{ id, on: project.nearest(doing.key).id, changing: doing.kind === 'changing' }] : [],
    );
    scene?.showWorkers(busy, session.following);
  });
  $effect(() => scene?.showTrace(session.followed?.trace ?? null));

  function key(event: KeyboardEvent): void {
    if (!scene || event.ctrlKey || event.metaKey || event.altKey) return;
    const arrows: Record<string, [number, number]> = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] };
    const arrow = arrows[event.key];
    if (arrow) {
      const next = event.shiftKey ? null : scene.neighbour(...arrow);
      if (next !== null) session.select(next);
      else scene.nudge(...arrow, 1);
    } else if (event.key === 'Enter') {
      const first = scene.firstInside();
      if (first !== null) session.select(first);
    } else if (event.key === '+' || event.key === '=') scene.nudge(0, 0, 0.72);
    else if (event.key === '-') scene.nudge(0, 0, 1.4);
    else if (event.key === '0') scene.whole();
    else return;
    event.preventDefault();
  }
</script>

<!-- The model is one control: arrow keys walk it, as they do in a map. -->
<!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
<div
  class="model"
  bind:this={host}
  tabindex="0"
  role="application"
  aria-label="Model of the project"
  aria-describedby="model-help"
  onkeydown={key}
>
  <canvas bind:this={canvas}></canvas>
  <canvas class="names" bind:this={names} aria-hidden="true"></canvas>
  <p id="model-help" class="unseen">
    Arrow keys move between neighbouring parts, Enter goes inside, Escape goes back out. Plus and minus zoom, zero shows the whole project. The outline lists the same parts as text.
  </p>
  {#each ['left', 'right', 'top', 'bottom'] as const as side (side)}
    <div class="beyond {side}" style:opacity={beyond[side] * 0.4} style:right={side === 'right' ? `${inset * 100}%` : null}></div>
  {/each}
</div>

<style>
  .model,
  canvas {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
  }

  canvas {
    touch-action: none;
    cursor: grab;
  }

  .model:focus-visible::after {
    content: '';
    position: absolute;
    inset: 3px;
    border: 2px solid var(--pencil);
    pointer-events: none;
  }

  .model:focus-visible {
    outline: 0;
  }

  .names,
  .beyond {
    pointer-events: none;
  }

  /* Work that is out of view warms the edge it lies beyond. */
  .beyond {
    position: absolute;
    transition: opacity 1.2s;
    --warm: var(--red);
  }

  .left,
  .right {
    top: 0;
    bottom: 0;
    width: 44px;
  }

  .top,
  .bottom {
    left: 0;
    right: 0;
    height: 44px;
  }

  .left {
    left: 0;
    background: linear-gradient(to right, var(--warm), transparent);
  }

  .right {
    right: 0;
    background: linear-gradient(to left, var(--warm), transparent);
  }

  .top {
    background: linear-gradient(to bottom, var(--warm), transparent);
  }

  .bottom {
    bottom: 0;
    background: linear-gradient(to top, var(--warm), transparent);
  }
</style>
