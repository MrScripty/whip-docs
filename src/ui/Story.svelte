<script lang="ts">
  import type { Quote } from '../wire/Quote.ts';
  import type { Moment } from '../wire/Moment.ts';
  import type { Change } from '../wire/Change.ts';
  import { when } from './dates.ts';
  import type { Session } from './session.svelte.ts';

  let { session }: { session: Session } = $props();

  const FEW = 5;
  let all = $state(false);

  type Entry = { at: number; quote: Quote; about: string } | { at: number; moment: Moment; change: Change };

  /** What was said and what was changed, together and in order, latest first. */
  const entries = $derived.by((): Entry[] => {
    const { project, selection, past, timeline, notes } = session;
    if (!project || !selection) return [];
    const moments = new Map(timeline.moments.map((moment) => [moment.commit, moment]));
    const said = notes.flatMap(({ quote, on }): Entry[] => {
      const inside = on.filter((id) => project.contains(selection.id, id));
      if (inside.length === 0) return [];
      const others = inside.filter((id) => id !== selection.id).map((id) => project.nodes.get(id)?.name ?? '');
      return [{ at: quote.at, quote, about: others.join(', ') }];
    });
    const changed = (past?.changes ?? []).flatMap(({ commit, change }): Entry[] => {
      const moment = moments.get(commit);
      return moment ? [{ at: moment.at, moment, change }] : [];
    });
    return [...said, ...changed].sort((a, b) => b.at - a.at);
  });
  /** Words are never folded away. */
  const shown = $derived.by(() => {
    let plain = 0;
    return entries.filter((entry) => all || 'quote' in entry || (plain += 1) <= FEW);
  });

  function count(keys: string[]): string {
    if (keys.length === 0) return 'Nothing';
    return keys.length === 1 ? '1 part' : `${keys.length} parts`;
  }

  $effect(() => {
    void session.selected;
    all = false;
  });
</script>

{#if entries.length > 0}
  <section>
    <h3>What you said and what changed</h3>
    <ol>
      {#each shown as entry ('quote' in entry ? entry.quote.id : entry.moment.commit)}
        {#if 'quote' in entry}
          <li class={{ said: true, open: session.quote === entry.quote.id }}>
            <button type="button" aria-pressed={session.quote === entry.quote.id} onclick={() => session.read(session.quote === entry.quote.id ? null : entry.quote.id)}>
              <span class="date">{when(entry.at)}{entry.about ? `, about ${entry.about}` : ''}</span>
              <q>{entry.quote.text}</q>
            </button>
            {#each entry.quote.outcomes as outcome (outcome.at)}
              <p class="date">
                {count([...outcome.changed, ...outcome.removed])} changed while {outcome.agent} worked{outcome.status === 'done'
                  ? ''
                  : outcome.status === 'stopped'
                    ? ', until it was stopped'
                    : ', but it did not finish'}
              </p>
            {/each}
          </li>
        {:else}
          <li class="changed">
            <button type="button" aria-current={session.moment === entry.moment.commit ? 'true' : undefined} onclick={() => session.travel(entry.moment.commit)}>
              <span class="date">{when(entry.at)}{entry.change === 'added' ? ', added' : ''}</span>
              <span class="subject">{entry.moment.subject}</span>
            </button>
          </li>
        {/if}
      {/each}
    </ol>
    {#if shown.length < entries.length}
      <button type="button" class="more" onclick={() => (all = true)}>Show all {entries.length}</button>
    {/if}
  </section>
{/if}

<style>
  section {
    margin-top: 22px;
  }

  h3 {
    font-size: 14px;
    font-weight: 620;
    margin-bottom: 6px;
  }

  button {
    display: block;
    width: 100%;
  }

  .date {
    display: block;
    color: var(--pencil);
    font-size: 13px;
  }

  .said {
    background: var(--paper);
    color: var(--paper-ink);
    padding: 9px 12px 10px;
    margin: 6px 0 8px;
  }

  .said .date {
    color: color-mix(in srgb, var(--paper-ink) 78%, transparent);
  }

  .open {
    box-shadow: inset 3px 0 var(--ink);
  }

  q {
    display: block;
    font: 460 16px/1.42 var(--words);
    quotes: none;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }

  .changed button {
    margin: 0 -8px;
    width: calc(100% + 16px);
    padding: 4px 8px;
  }

  .changed button:hover,
  .changed button[aria-current] {
    background: var(--sheet-low);
  }

  .subject {
    display: block;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .more {
    color: var(--pencil);
    text-decoration: underline;
    text-underline-offset: 3px;
    padding: 4px 0;
  }
</style>
