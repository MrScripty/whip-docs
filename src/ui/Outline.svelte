<script lang="ts">
  import { tick } from 'svelte';

  import type { Node } from '../project/Project.ts';
  import { roleOf } from '../project/words.ts';
  import Glyph from './Glyph.svelte';
  import type { Session } from './session.svelte.ts';

  let { session }: { session: Session } = $props();

  let host: HTMLUListElement;
  let opened = $state<Record<number, boolean>>({});

  interface Row { node: Node; id: number; level: number; at: number; of: number; open: boolean | null }

  /** Only what is unfolded, as one list, so that keys can walk it in order. */
  const rows = $derived.by(() => {
    void session.revision;
    const project = session.project;
    const rows: Row[] = [];
    if (!project) return rows;
    const add = (id: number, level: number) => {
      const children = project.children(id);
      children.forEach((child, at) => {
        const inner = project.children(child).length > 0;
        const open = inner ? (opened[child] ?? false) : null;
        const node = project.nodes.get(child);
        if (!node) return;
        rows.push({ node, id: child, level, at: at + 1, of: children.length, open });
        if (open) add(child, level + 1);
      });
    };
    add(project.top.id, 1);
    return rows;
  });
  const current = $derived(rows.some((row) => row.id === session.selected) ? session.selected : (rows[0]?.id ?? null));

  // What is chosen in the model is unfolded here.
  $effect(() => {
    const around = session.path.slice(1, -1).map((node) => node.id);
    for (const id of around) opened[id] = true;
    if (session.selected !== null) requestAnimationFrame(() => host?.querySelector('[aria-selected="true"]')?.scrollIntoView({ block: 'nearest' }));
  });

  /** The focus moves before the next key can arrive, or that key would act on the wrong row. */
  async function go(id: number | undefined): Promise<void> {
    if (id === undefined) return;
    session.select(id);
    await tick();
    host.querySelector<HTMLElement>(`[data-id="${id}"]`)?.focus();
  }

  function key(event: KeyboardEvent, row: Row): void {
    const index = rows.indexOf(row);
    if (event.key === 'ArrowDown') void go(rows[index + 1]?.id);
    else if (event.key === 'ArrowUp') void go(rows[index - 1]?.id);
    else if (event.key === 'Home') void go(rows[0]?.id);
    else if (event.key === 'End') void go(rows.at(-1)?.id);
    else if (event.key === 'ArrowRight' && row.open === false) opened[row.id] = true;
    else if (event.key === 'ArrowRight' && row.open) void go(rows[index + 1]?.id);
    else if (event.key === 'ArrowLeft' && row.open) opened[row.id] = false;
    else if (event.key === 'ArrowLeft') void go(rows.find((other) => other.id === row.node.parent)?.id);
    else if ((event.key === 'Enter' || event.key === ' ') && (event.ctrlKey || event.metaKey)) session.toggle(row.id);
    else if (event.key === 'Enter' || event.key === ' ') {
      session.select(row.id);
      if (row.open !== null) opened[row.id] = !row.open;
    } else return;
    event.preventDefault();
    event.stopPropagation();
  }
</script>

<ul role="tree" aria-multiselectable="true" aria-label="Outline of the project" bind:this={host}>
  {#each rows as row (row.id)}
    <li
      role="treeitem"
      data-id={row.id}
      aria-level={row.level}
      aria-posinset={row.at}
      aria-setsize={row.of}
      aria-expanded={row.open ?? undefined}
      aria-selected={row.id === session.selected || session.also.includes(row.id)}
      aria-label="{row.node.name}, {roleOf(row.node)}{row.node.change ? `, ${row.node.change}` : ''}"
      tabindex={row.id === current ? 0 : -1}
      style:--level={row.level - 1}
      onclick={(event) => {
        if (event.ctrlKey || event.metaKey) {
          session.toggle(row.id);
          return;
        }
        session.select(row.id);
        if (row.open !== null) opened[row.id] = !row.open;
      }}
      onkeydown={(event) => key(event, row)}
    >
      <span class={['fold', row.open && 'open', row.open === null && 'leaf']}></span>
      <Glyph kind={row.node.kind} />
      <span class="name">{row.node.name}</span>
      {#if row.node.change}<span class="changed"></span>{/if}
    </li>
  {/each}
</ul>

<style>
  li {
    display: flex;
    align-items: center;
    gap: 7px;
    padding: 3px 12px 3px calc(10px + var(--level) * 14px);
    cursor: pointer;
    content-visibility: auto;
    contain-intrinsic-height: 26px;
  }

  li:hover {
    background: var(--sheet-low);
  }

  li[aria-selected='true'] {
    background: var(--sheet-low);
    box-shadow: inset 3px 0 var(--ink);
  }

  li:focus-visible {
    outline-offset: -2px;
  }

  .fold {
    width: 6px;
    height: 6px;
    border: solid var(--pencil);
    border-width: 0 1.5px 1.5px 0;
    transform: rotate(-45deg);
    flex: none;
  }

  .fold.open {
    transform: rotate(45deg);
  }

  .leaf {
    visibility: hidden;
  }

  .name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .changed {
    flex: none;
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--red);
  }
</style>
