<script lang="ts">
  import { connections, contents, type Connection } from '../project/connections.ts';
  import { how, lines, roleOf, whereabouts } from '../project/words.ts';
  import type { Step } from '../wire/Step.ts';
  import Code from './Code.svelte';
  import Following from './Following.svelte';
  import Agents from './Agents.svelte';
  import Glyph from './Glyph.svelte';
  import Say from './Say.svelte';
  import Story from './Story.svelte';
  import type { Session } from './session.svelte.ts';

  let { session }: { session: Session } = $props();

  const FEW = 6;
  const node = $derived(session.selection);
  const around = $derived.by(() => {
    void session.revision;
    return node && session.project ? connections(session.project, node.id) : null;
  });
  const inner = $derived.by(() => {
    void session.revision;
    return node && session.project && !callable ? contents(session.project, node.id) : '';
  });
  const callable = $derived(node?.kind === 'function' || node?.kind === 'method');
  let all = $state({ used: false, relies: false });
  let values = $state.raw<Step[]>([]);

  $effect(() => {
    void node?.id;
    all = { used: false, relies: false };
  });

  $effect(() => {
    void session.revision;
    const key = node?.key;
    values = [];
    if (!key || !callable) return;
    let current = true;
    void session.inside(key).then((trace) => {
      if (current) values = trace?.steps.filter((step) => step.kind === 'parameter' || step.kind === 'return') ?? [];
    });
    return () => (current = false);
  });
</script>

{#snippet side(key: 'relies' | 'used', title: string, list: Connection[])}
  <section class={key}>
    <h3>{title}</h3>
    {#if list.length === 0}
      <p class="quiet">{key === 'relies' ? 'Nothing else in this project.' : 'Nothing in this project uses it directly.'}</p>
    {:else}
      <ul>
        {#each all[key] ? list : list.slice(0, FEW) as { node: other, kinds, exact } (other.id)}
          <li>
            <button type="button" class="other" onclick={() => session.select(other.id)}>
              <Glyph kind={other.kind} />
              <span class="name">{other.name}</span>
              <span class="how">{how(kinds, key === 'relies')}{exact ? '' : ' (probably)'}</span>
              <span class="where">{whereabouts(other)}</span>
            </button>
          </li>
        {/each}
      </ul>
      {#if list.length > FEW}
        <button type="button" class="more" onclick={() => (all[key] = !all[key])}>
          {all[key] ? 'Show fewer' : `Show all ${list.length}`}
        </button>
      {/if}
    {/if}
  </section>
{/snippet}

{#if node && around}
  <header>
    <h2>{node.name}</h2>
    <p class="quiet about">
      {#if inner}{roleOf(node)} with {inner}{:else}{roleOf(node)}{#if !node.unread}&nbsp;of {lines(node.lines)}{/if}{/if}{#if node.change}<span class="changed">, {node.change === 'added' ? 'new' : 'changed'} {session.moment === null ? 'since the last commit' : 'in this commit'}</span>{/if}
    </p>
    {#if node.partial}<p class="quiet">Part of it could not be read, so something may be missing here.</p>{/if}
    {#if node.unread}<p class="quiet">{node.unread === 'later' ? 'It is being read.' : 'It is very large or not text, so what is in it is not shown.'}</p>{/if}
  </header>

  <Say {session} />

  {#if session.followed}
    <Following {session} followed={session.followed} />
  {:else}
    {#if values.length > 0}
      <section>
        <h3>Follow a value</h3>
        <ul class="values">
          {#each values as step, at (at)}
            <li>
              <button type="button" class="value" onclick={() => session.follow(step, step.kind === 'return' ? 'use' : 'origin')}>
                <span class="name">{step.kind === 'return' ? 'What it returns' : step.name}</span>
              </button>
            </li>
          {/each}
        </ul>
      </section>
    {/if}
    <Story {session} />
    {#if node.parent !== null}
      {@render side('used', 'Used by', around.used)}
      {@render side('relies', 'Relies on', around.relies)}
    {:else}
      <Agents {session} />
    {/if}
  {/if}
  {#if node.kind !== 'directory'}
    <Code {session} {node} />
  {/if}
{/if}

<style>
  header {
    padding-right: 28px;
  }

  h2 {
    font-size: 21px;
    font-weight: 640;
    font-stretch: 108%;
    line-height: 1.2;
    overflow-wrap: anywhere;
  }

  h3 {
    font-size: 14px;
    font-weight: 620;
    margin-bottom: 4px;
  }

  .quiet {
    color: var(--pencil);
  }

  .about::first-letter {
    text-transform: uppercase;
  }

  .changed {
    color: var(--red);
  }

  section {
    margin-top: 22px;
  }

  .used h3 {
    color: var(--used);
  }

  .relies h3 {
    color: var(--relies);
  }

  .other {
    display: grid;
    grid-template-columns: 14px auto 1fr;
    column-gap: 8px;
    align-items: center;
    width: calc(100% + 16px);
    margin: 0 -8px;
    padding: 4px 8px;
  }

  .other:hover,
  .value:hover {
    background: var(--sheet-low);
  }

  .name {
    font-weight: 540;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .how,
  .where {
    color: var(--pencil);
    font-size: 13px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .where {
    grid-column: 2 / -1;
    font-stretch: 88%;
  }

  .more {
    color: var(--pencil);
    padding: 4px 0;
    text-decoration: underline;
    text-underline-offset: 3px;
  }

  .more:hover {
    color: var(--ink);
  }

  .values {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }

  .value {
    border: 1px solid var(--line);
    padding: 3px 9px;
  }
</style>
