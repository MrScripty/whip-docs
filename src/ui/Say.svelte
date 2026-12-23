<script lang="ts">
  import type { Session } from './session.svelte.ts';

  let { session }: { session: Session } = $props();

  let text = $state('');
  let saving = $state(false);
  const about = $derived(session.chosen);

  async function keep(): Promise<void> {
    if (!text.trim() || saving) return;
    saving = true;
    if (await session.say(text)) text = '';
    saving = false;
  }

  function key(event: KeyboardEvent): void {
    if (event.key === 'Enter' && (event.ctrlKey || event.metaKey)) {
      event.preventDefault();
      void keep();
    } else if (event.key === 'Escape') {
      event.stopPropagation();
      (event.currentTarget as HTMLElement).blur();
    }
  }
</script>

<form
  onsubmit={(event) => {
    event.preventDefault();
    void keep();
  }}
>
  <label for="say">What should change here, and why?</label>
  {#if about.length > 1}
    <p>About {about.map(({ name }) => name).join(', ')}</p>
  {/if}
  <textarea id="say" bind:value={text} rows="2" onkeydown={key} aria-keyshortcuts="Control+Enter"></textarea>
  {#if text.trim()}
    <div class="actions">
      <button type="submit" disabled={saving}>Keep this</button>
      <p>Your exact words are saved in the project and are shared when it is.</p>
    </div>
  {/if}
</form>

<style>
  form {
    margin-top: 18px;
    padding: 10px 12px;
    background: var(--paper);
    color: var(--paper-ink);
  }

  label {
    display: block;
    font-weight: 560;
  }

  p {
    font-size: 13px;
  }

  textarea {
    display: block;
    width: 100%;
    margin-top: 4px;
    padding: 0;
    border: 0;
    border-bottom: 1px solid color-mix(in srgb, var(--paper-ink) 45%, transparent);
    background: transparent;
    font: 460 16px/1.42 var(--words);
    resize: none;
    field-sizing: content;
    min-height: 2.9em;
    max-height: 40vh;
  }

  textarea:focus {
    outline: 0;
    border-bottom: 2px solid var(--paper-ink);
  }

  .actions {
    display: flex;
    gap: 14px;
    align-items: center;
    margin-top: 9px;
  }

  button {
    flex: none;
    padding: 5px 12px;
    background: var(--paper-ink);
    color: var(--paper);
    font-weight: 560;
  }
</style>
