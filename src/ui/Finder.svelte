<script lang="ts">
  import { find } from '../project/find.ts';
  import { roleOf, whereabouts } from '../project/words.ts';
  import type { Session } from './session.svelte.ts';

  let { session }: { session: Session } = $props();

  let input: HTMLInputElement;
  let typed = $state('');
  let at = $state(0);
  let open = $state(false);
  const found = $derived.by(() => {
    void session.revision;
    return session.project && open ? find(session.project.nodes.values(), typed) : [];
  });

  export function focus(): void {
    input.focus();
    input.select();
  }

  function choose(index: number): void {
    const node = found[index];
    if (!node) return;
    session.select(node.id);
    typed = '';
    open = false;
    input.blur();
  }

  function key(event: KeyboardEvent): void {
    if (event.key === 'ArrowDown') at = Math.min(at + 1, found.length - 1);
    else if (event.key === 'ArrowUp') at = Math.max(at - 1, 0);
    else if (event.key === 'Enter') choose(at);
    else if (event.key === 'Escape') {
      typed = '';
      open = false;
      input.blur();
      event.stopPropagation();
    } else return;
    event.preventDefault();
  }
</script>

<div class="finder">
  <input
    bind:this={input}
    bind:value={typed}
    type="text"
    role="combobox"
    placeholder="Find a file, type or function"
    aria-label="Find a file, type or function"
    aria-expanded={found.length > 0}
    aria-controls="found"
    aria-activedescendant={found.length > 0 ? `found-${at}` : undefined}
    aria-keyshortcuts="/ Control+K"
    autocomplete="off"
    spellcheck="false"
    onfocus={() => (open = true)}
    onblur={() => (open = false)}
    oninput={() => (at = 0)}
    onkeydown={key}
  />
  {#if open && typed.trim()}
    <ul id="found" role="listbox" aria-label="Found">
      {#each found as node, index (node.id)}
        <!-- The input keeps the focus and handles the keys. -->
        <!-- svelte-ignore a11y_click_events_have_key_events -->
        <li
          id="found-{index}"
          role="option"
          aria-selected={index === at}
          onpointerdown={(event) => event.preventDefault()}
          onpointermove={() => (at = index)}
          onclick={() => choose(index)}
        >
          <span class="name">{node.name}</span>
          <span class="role">{roleOf(node)}</span>
          <span class="where">{whereabouts(node)}</span>
        </li>
      {:else}
        <li class="none">Nothing here has that name.</li>
      {/each}
    </ul>
  {/if}
</div>

<style>
  .finder {
    position: relative;
    width: 270px;
  }

  input {
    width: 100%;
    padding: 6px 10px;
    border: 1px solid transparent;
    border-bottom-color: var(--pencil);
    background: transparent;
  }

  input::placeholder {
    color: var(--pencil);
    opacity: 1;
  }

  input:focus {
    outline: 0;
    background: var(--sheet);
    border-color: var(--ink);
  }

  ul {
    position: absolute;
    z-index: 3;
    top: calc(100% + 4px);
    right: 0;
    width: 440px;
    max-width: 80vw;
    background: var(--sheet);
    border: 1px solid var(--line);
    box-shadow: 0 18px 40px -22px rgb(10 25 35 / 0.6);
    padding: 4px 0;
  }

  li {
    display: grid;
    grid-template-columns: 1fr auto;
    gap: 0 12px;
    padding: 6px 12px;
    cursor: pointer;
  }

  li[aria-selected='true'] {
    background: var(--sheet-low);
    box-shadow: inset 3px 0 var(--ink);
  }

  .name {
    font-weight: 560;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .role,
  .where,
  .none {
    color: var(--pencil);
    font-size: 13px;
  }

  .where {
    grid-column: 1 / -1;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>
