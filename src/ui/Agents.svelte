<script lang="ts">
  import type { Session } from './session.svelte.ts';

  let { session }: { session: Session } = $props();

  const list = new Intl.ListFormat('en', { type: 'conjunction' });
  const names = $derived(list.format(session.agents.agents.map(({ name }) => name)));
</script>

<section>
  <h3>Agents</h3>
  {#if names}<p>{names} can change this project when you ask.</p>{/if}
  {#each session.agents.notes as note (note)}<p class="note">{note}</p>{/each}
  <label>
    <input type="checkbox" checked={session.agents.terminal} onchange={(event) => session.hearTerminal(event.currentTarget.checked)} />
    <span>
      Show Claude Code at work in a terminal
      <span class="note">
        While this project is open here, what you ask for in a terminal is kept with what it changed. This adds hooks to
        .claude/settings.local.json, and turning it off removes them.
      </span>
    </span>
  </label>
</section>

<style>
  section {
    margin-top: 24px;
  }

  h3 {
    font-size: 14px;
    font-weight: 620;
    margin-bottom: 6px;
  }

  .note {
    display: block;
    margin-top: 3px;
    color: var(--pencil);
    font-size: 13px;
  }

  label {
    display: flex;
    gap: 9px;
    margin-top: 12px;
    align-items: baseline;
  }

  input {
    flex: none;
    margin: 0;
    accent-color: var(--ink);
  }
</style>
