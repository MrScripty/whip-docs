<script lang="ts">
  import Glyph from './Glyph.svelte';
  import type { Kind } from '../wire/Kind.ts';

  const shapes: [Kind, string][] = [
    ['directory', 'Folder'],
    ['file', 'File'],
    ['type', 'Type or class'],
    ['contract', 'Interface or trait'],
    ['function', 'Function'],
    ['data', 'Field or value'],
  ];
  const lines: [string, string, string][] = [
    ['calls', '', 'Calls'],
    ['memory', '0.1 5', 'Reads memory'],
    ['memory', '7 5 0.1 5', 'Changes memory'],
    ['value', '0.1 9', 'A value you follow'],
    ['types', '8 4', 'Takes its shape from, or imports'],
    ['extends', 'double', 'Extends'],
  ];
</script>

<div class="key" id="key">
  <ul>
    {#each shapes as [kind, name] (kind)}
      <li><Glyph {kind} />{name}</li>
    {/each}
    <li><svg viewBox="0 0 16 16" width="14" height="14" aria-hidden="true" class="inside"><path d="M8 1l6 12q-6 3-12 0z" /></svg>What a function takes in</li>
    <li><svg viewBox="0 0 16 16" width="14" height="14" aria-hidden="true" class="inside"><path d="M4.5 3h7L15 8l-3.5 5h-7L1 8z" /></svg>What it gives back</li>
  </ul>
  <ul>
    {#each lines as [id, dash, name] (name)}
      <li>
        <svg viewBox="0 0 34 10" width="34" height="10" aria-hidden="true">
          {#if id === 'value'}<path d="M1 5h32" class="followed" /><path d="M5 5h28" stroke-dasharray={dash} class={id} />{:else if dash === 'double'}<path d="M1 3h32M1 7h32" />{:else}<path d="M1 5h32" stroke-dasharray={dash} class={id} />{/if}
        </svg>{name}
      </li>
    {/each}
  </ul>
  <ul class="colours">
    <li><span style:background="var(--relies)"></span>What the selection relies on</li>
    <li><span style:background="var(--used)"></span>What uses the selection</li>
    <li><span class="changed"></span>Changed since the last commit</li>
    <li><span style:background="light-dark(#ffdf5e, #f2cf4a)"></span>What you said about it</li>
    <li>
      <svg viewBox="0 0 12 16" width="12" height="16" aria-hidden="true"><path class="bob" d="M6 0v5M1.5 5h9L6 15z" /></svg>Where an agent is
    </li>
  </ul>
  <p>Larger shapes hold more code. Pale ones have nothing to do with the selection. A line is thicker where it starts.</p>
  <p>Along the bottom each line is a commit, or a few close together. The taller it is, the more files changed. Dark ones changed the selection.</p>
  <p>Point at a part to see what it is connected to, and choose it to look closer.</p>
  <p>Drag to move, scroll to go nearer, hold Shift and drag to turn. Hold Ctrl and choose to pick several parts.</p>
</div>

<style>
  .bob {
    fill: var(--ink);
    stroke: var(--ink);
    stroke-width: 1;
  }

  .key {
    display: flex;
    flex-wrap: wrap;
    gap: 8px 34px;
    width: min(760px, calc(100vw - 40px));
    padding: 16px 18px;
    background: var(--sheet);
    border: 1px solid var(--line);
    color: var(--ink);
  }

  li {
    display: flex;
    align-items: center;
    gap: 9px;
    padding: 2px 0;
  }

  svg {
    flex: none;
    fill: none;
    stroke: var(--ink);
    stroke-width: 1.4;
  }

  .followed,
  .value {
    stroke: var(--relies);
  }

  .memory,
  .value {
    stroke-width: 2.6;
    stroke-linecap: round;
  }

  span {
    width: 16px;
    height: 4px;
  }

  /* As in the model: tinted, with a red line around it. */
  .changed {
    height: 10px;
    background: light-dark(#f1c3b2, #7d4a3c);
    border: 1.5px solid var(--red);
  }

  .inside {
    fill: light-dark(#a9bcc6, #6b8796);
    stroke: var(--pencil);
    stroke-width: 1;
    margin: 0 1px 0 0;
  }

  p {
    flex-basis: 100%;
    color: var(--pencil);
    margin: 0;
  }
</style>
