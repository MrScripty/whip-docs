<script lang="ts">
  import { stops, written } from '../project/words.ts';
  import type { Step } from '../wire/Step.ts';
  import type { Followed, Session } from './session.svelte.ts';

  let { session, followed }: { session: Session; followed: Followed } = $props();

  const name = $derived(followed.step.kind === 'return' ? 'what it returns' : followed.step.name);
  /** Told place by place, in the order the value travels. */
  const way = $derived(stops(followed.trace, followed.way));

  let opened = $state<string[]>([]);
  function open(within: string): void {
    opened = opened.includes(within) ? opened.filter((other) => other !== within) : [...opened, within];
  }

  const nowhere = $derived(followed.way === 'origin' ? 'Nothing in this project passes a value here.' : 'It goes no further in this project.');
  $effect(() => session.tell(`Following ${name}. ${followed.trace.steps.length <= 1 ? nowhere : `${followed.trace.steps.length} steps.`}`));

  const WORD: Record<Step['kind'], string> = {
    parameter: 'taken in as',
    local: 'kept as',
    call: 'made by',
    return: 'handed back',
    memory: 'stored in',
    value: 'written as',
  };

  const places = new Intl.ListFormat('en', { type: 'conjunction' });

  function nameOf(key: string): string {
    return session.project?.find(key)?.name ?? key;
  }

  function visit(key: string): void {
    const node = session.project?.find(key);
    if (node) session.select(node.id);
  }
</script>

<section aria-live="polite">
  <div class="head">
    <h3>Following {name}</h3>
    <button type="button" class="stop" onclick={() => session.letGo()}>Stop following</button>
  </div>
  <div class="ways" role="group" aria-label="Direction">
    <button type="button" aria-pressed={followed.way === 'origin'} onclick={() => session.follow(followed.step, 'origin')}>Where it comes from</button>
    <button type="button" aria-pressed={followed.way === 'use'} onclick={() => session.follow(followed.step, 'use')}>Where it goes</button>
  </div>
  {#if followed.trace.steps.length <= 1}
    <p class="quiet">{nowhere}</p>
  {:else}
    <ol>
      {#each way as stop, at (at)}
        <li class={{ joined: stop.joined }}>
          <button type="button" class="within" onclick={() => visit(stop.within)}>{nameOf(stop.within)}</button>
          <ul>
            {#each opened.includes(stop.within) ? stop.steps : stop.main as step (step)}
              <li class={step.hops === 0 ? 'start' : undefined}>
                <span class="quiet">{WORD[step.kind]}</span>
                <code>{written(step)}</code>
                {#if !step.exact}<span class="quiet">(probably)</span>{/if}
              </li>
            {/each}
          </ul>
          {#if stop.steps.length > stop.main.length}
            <button type="button" class="more" aria-expanded={opened.includes(stop.within)} onclick={() => open(stop.within)}>
              {opened.includes(stop.within) ? 'Show fewer steps' : `Show ${stop.steps.length - stop.main.length} steps in between`}
            </button>
          {/if}
          {#if stop.others.length > 0}<p class="leads">{stop.joined ? 'also goes to' : 'goes to'} {places.format(stop.others.map(nameOf))}</p>{/if}
        </li>
      {/each}
    </ol>
    {#if followed.trace.truncated}<p class="quiet">It goes on further than is shown here.</p>{/if}
  {/if}
</section>

<style>
  section {
    margin-top: 22px;
  }

  .head {
    display: flex;
    justify-content: space-between;
    align-items: baseline;
    gap: 12px;
  }

  h3 {
    font-size: 14px;
    font-weight: 620;
    color: var(--relies);
    overflow-wrap: anywhere;
  }

  .stop {
    flex: none;
    color: var(--pencil);
    text-decoration: underline;
    text-underline-offset: 3px;
  }

  .ways {
    display: flex;
    gap: 18px;
    margin: 6px 0 12px;
  }

  .ways button {
    padding: 3px 0;
    color: var(--pencil);
    border-bottom: 2px solid transparent;
  }

  .ways button[aria-pressed='true'] {
    color: var(--ink);
    border-color: var(--relies);
  }

  .quiet {
    color: var(--pencil);
  }

  ol > li {
    position: relative;
    padding: 0 0 12px 18px;
  }

  /* The string that joins the stops, as in the model. It breaks where a branch ends. */
  ol > li.joined::before {
    content: '';
    position: absolute;
    left: 3px;
    top: 14px;
    bottom: -7px;
    width: 2px;
    background: var(--relies);
  }

  ol > li::after {
    content: '';
    position: absolute;
    left: 0;
    top: 6px;
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--relies);
  }

  .more {
    color: var(--pencil);
    text-decoration: underline;
    text-underline-offset: 3px;
  }

  .leads {
    margin: 0;
    color: var(--relies);
  }

  .within {
    font-weight: 560;
  }

  .within:hover {
    text-decoration: underline;
    text-underline-offset: 3px;
  }

  code {
    font: 12.5px/1.5 var(--code);
    overflow-wrap: anywhere;
  }

  .start code {
    font-weight: 700;
  }
</style>
