<script lang="ts">
  import type { Node } from '../project/Project.ts';
  import { plain } from '../project/words.ts';
  import type { Run } from '../wire/Run.ts';
  import type { Session } from './session.svelte.ts';

  let { session }: { session: Session } = $props();

  const DOING = { reading: 'reading', changing: 'changing', running: 'using a tool' };

  function where(run: Run): Node | undefined {
    return run.doing?.key ? session.project?.nearest(run.doing.key) : undefined;
  }

  function changed(run: Run): string {
    const outcome = session.words.quotes.find(({ id }) => id === run.quote)?.outcomes.at(-1);
    const count = (outcome?.changed.length ?? 0) + (outcome?.removed.length ?? 0);
    if (count === 0) return 'Nothing changed.';
    return count === 1 ? '1 part changed.' : `${count} parts changed.`;
  }

  const ended = (run: Run) => (run.status === 'done' ? 'has finished' : run.status === 'stopped' ? 'was stopped' : 'did not finish');

  /** Only a start and an end are worth interrupting for. */
  const news = $derived(session.runs.map((run) => (run.status === null ? `${run.agent} is working.` : `${run.agent} ${ended(run)}.`)).join(' '));
  $effect(() => session.tell(news));
</script>

<p class="unseen" role="status">{news}</p>
{#each session.runs as run (run.id)}
  <section aria-label={run.agent}>
    <p>
      {#if run.status === null}
        {run.agent} is
        {run.doing ? DOING[run.doing.kind] : 'starting'}
        {#if run.doing?.kind !== 'running' && where(run)}<button type="button" onclick={() => session.select(where(run)?.id ?? null)}>{where(run)?.name}</button>{/if}
      {:else}
        {run.agent}
        {ended(run)}.
        {#if run.quote}<button type="button" onclick={() => session.read(run.quote)}>{changed(run)}</button>{/if}
      {/if}
    </p>
    {#if run.trouble}<p class="trouble">{run.trouble}</p>{/if}
    {#if run.said}<p class="said">{plain(run.said)}</p>{/if}
    <p class="actions">
      {#if run.status === null}
        <label><input type="checkbox" bind:checked={session.following} />Follow it</label>
        {#if run.quote}<button type="button" onclick={() => session.stop()}>Stop it</button>{/if}
      {:else}
        <button type="button" onclick={() => session.dismiss(run.id)}>Close</button>
      {/if}
    </p>
  </section>
{/each}

<style>
  section {
    width: min(350px, 60vw);
    margin-bottom: 10px;
    padding: 10px 14px 11px;
    background: var(--sheet);
    border: 1px solid var(--line);
    pointer-events: auto;
  }

  button {
    text-decoration: underline;
    text-underline-offset: 3px;
    text-decoration-color: var(--pencil);
  }

  .trouble {
    margin-top: 4px;
    overflow-wrap: anywhere;
  }

  .said {
    margin-top: 2px;
    max-height: 9em;
    overflow: auto;
    color: var(--pencil);
    white-space: pre-line;
    overflow-wrap: anywhere;
  }

  .actions {
    display: flex;
    gap: 18px;
    margin-top: 4px;
    color: var(--pencil);
  }

  label {
    display: flex;
    gap: 7px;
    align-items: center;
  }

  input {
    margin: 0;
    accent-color: var(--ink);
  }
</style>
