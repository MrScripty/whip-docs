<script lang="ts">
  import type { Kind } from '../wire/Kind.ts';

  /** The outline a part has in the model, seen from above. */
  let { kind }: { kind: Kind } = $props();
</script>

<svg viewBox="0 0 16 16" width="14" height="14" aria-hidden="true" class={kind}>
  {#if kind === 'directory'}
    <circle cx="8" cy="8" r="7" /><circle cx="8" cy="8" r="4" />
  {:else if kind === 'file'}
    <rect x="1.5" y="1.5" width="13" height="13" rx="3.5" />
  {:else if kind === 'type' || kind === 'module'}
    <path d="M8 1l6.2 3.5v7L8 15l-6.2-3.5v-7z" />
  {:else if kind === 'contract'}
    <path d="M8 1l6.2 3.5v7L8 15l-6.2-3.5v-7z" /><path d="M8 4.6l3 1.7v3.4l-3 1.7-3-1.7V6.300z" />
  {:else if kind === 'data'}
    <circle cx="8" cy="8" r="3.6" />
  {:else}
    <circle cx="8" cy="8" r="6.4" />
  {/if}
</svg>

<style>
  svg {
    flex: none;
    fill: none;
    stroke: var(--pencil);
    stroke-width: 1.2;
  }

  .function,
  .method {
    fill: light-dark(#dcc9a3, #a58d62);
    stroke: light-dark(#a48c5c, #c9b07f);
  }

  .data {
    fill: light-dark(#a9bcc6, #6b8796);
    stroke: light-dark(#7d95a1, #93aebc);
  }
</style>
