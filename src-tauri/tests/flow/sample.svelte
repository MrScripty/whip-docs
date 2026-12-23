<script lang="ts">
  import Child from './Child.svelte';
  let { value, onsave } = $props();
  let n = $state(1);
  function go(x: number) { n = make(x); onsave(n); }
</script>
<Child v={n} onclick={() => go(value)} />
{#each items as item (item.id)}<p>{fmt(item)}</p>{/each}
<Child {value} title="a {n} b" /><button onclick={() => go(1)}>{n}</button>
