<script lang="ts">
  import type { Node } from '../project/Project.ts';
  import type { Source } from '../wire/Source.ts';
  import type { Session } from './session.svelte.ts';

  let { session, node }: { session: Session; node: Node } = $props();

  let open = $state(false);
  let source = $state.raw<Source | null>(null);

  $effect(() => {
    void session.revision;
    if (!open) return;
    let current = true;
    void session.source(node.key).then((read) => {
      if (current) source = read;
    });
    return () => (current = false);
  });
</script>

<details bind:open>
  <summary>Code</summary>
  {#if source}
    <p class="path">{source.path}, line {source.line}</p>
    <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
    <pre tabindex="0" aria-label="Code of {node.name}" style:--first={source.line - 1}>{#each source.text.split('\n') as line, at (at)}<span>{line}
</span>{/each}</pre>
    {#if source.truncated}<p class="path">The rest is left out because it is very long.</p>{/if}
  {/if}
</details>

<style>
  details {
    margin-top: 22px;
  }

  summary {
    font-weight: 620;
    cursor: pointer;
  }

  .path {
    color: var(--pencil);
    font-size: 13px;
    margin: 4px 0;
    overflow-wrap: anywhere;
  }

  pre {
    margin: 0 -20px;
    padding: 8px 0;
    background: var(--sheet-low);
    font: 12px/1.55 var(--code);
    overflow: auto;
    max-height: 60vh;
    tab-size: 2;
    counter-reset: line var(--first);
  }

  span {
    display: block;
    width: max-content;
    min-width: 100%;
    padding-right: 20px;
  }

  span::before {
    counter-increment: line;
    content: counter(line);
    display: inline-block;
    width: 48px;
    padding-right: 14px;
    text-align: right;
    color: var(--pencil);
    user-select: none;
  }
</style>
