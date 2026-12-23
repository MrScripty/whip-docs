<script lang="ts">
  import type { Session } from './session.svelte.ts';

  let { session, whole }: { session: Session; whole: () => void } = $props();
</script>

<nav aria-label="Where you are">
  <ol>
    {#each session.path as node, at (node.id)}
      <li>
        <button
          type="button"
          aria-current={at === session.path.length - 1 ? 'location' : undefined}
          onclick={() => {
            session.select(node.id);
            if (node.parent === null) whole();
          }}>{node.name}</button
        >
      </li>
    {/each}
  </ol>
</nav>

<style>
  ol {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
  }

  li {
    display: flex;
    align-items: baseline;
    max-width: 22em;
  }

  li + li::before {
    content: '/';
    color: var(--pencil);
    padding: 0 0.45em;
  }

  button {
    color: var(--pencil);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    padding: 6px 0;
  }

  li:first-child button {
    color: var(--ink);
    font-weight: 640;
    font-stretch: 112%;
  }

  button:hover,
  button[aria-current] {
    color: var(--ink);
  }
</style>
