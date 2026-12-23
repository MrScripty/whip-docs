<script lang="ts">
  import type { Session } from './session.svelte.ts';

  let { session }: { session: Session } = $props();

  let text = $state('');
  let sending = $state(false);
  const about = $derived(session.chosen);
  const agent = $derived(session.agent);
  const busy = $derived(session.runs.some((run) => run.status === null && run.quote !== null));

  async function send(work: (text: string) => Promise<boolean>): Promise<void> {
    if (!text.trim() || sending) return;
    sending = true;
    if (await work(text)) text = '';
    sending = false;
  }

  const save = () => send((said) => session.say(said));
  const ask = () => send((said) => session.ask(said));

  function key(event: KeyboardEvent): void {
    if (event.key === 'Enter' && (event.ctrlKey || event.metaKey)) {
      event.preventDefault();
      void (agent && !busy ? ask() : save());
    } else if (event.key === 'Escape') {
      event.stopPropagation();
      (event.currentTarget as HTMLElement).blur();
    }
  }
</script>

<form
  onsubmit={(event) => {
    event.preventDefault();
    void (agent ? ask() : save());
  }}
>
  <label for="say">What should change here, and why?</label>
  {#if about.length > 1}
    <p>About {about.map(({ name }) => name).join(', ')}</p>
  {/if}
  <textarea id="say" bind:value={text} rows="2" onkeydown={key} aria-keyshortcuts="Control+Enter"></textarea>
  {#if text.trim()}
    <div class="actions">
      {#if agent}<button type="submit" class="first" disabled={sending || busy}>Ask {agent.name}</button>{/if}
      <button type="button" class={{ first: !agent }} disabled={sending} onclick={save}>{agent ? 'Only save it' : 'Save it'}</button>
    </div>
    {#if session.agents.agents.length > 1}
      <p class="which">
        <label for="agent">Agent</label>
        <span class="choice">
          <select id="agent" value={agent?.id} onchange={(event) => session.prefer(event.currentTarget.value)}>
            {#each session.agents.agents as { id, name } (id)}<option value={id}>{name}</option>{/each}
          </select>
          <svg viewBox="0 0 10 6" width="10" height="6" aria-hidden="true"><path d="M1 1l4 4 4-4" /></svg>
        </span>
      </p>
    {/if}
    <p>
      {#if busy}{agent?.name} can be asked again when the work under way has ended.
      {:else if agent}{agent.name} works in this folder and may change its files.{/if}
      Your exact words are saved in the project and are shared when it is.
    </p>
  {/if}
</form>

<style>
  form {
    margin-top: 18px;
    padding: 10px 12px;
    background: var(--paper);
    color: var(--paper-ink);
  }

  form > label {
    display: block;
    font-weight: 560;
  }

  p {
    margin-top: 8px;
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
    gap: 10px;
    margin-top: 10px;
  }

  button {
    padding: 5px 12px;
    font-weight: 560;
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--paper-ink) 45%, transparent);
  }

  .first {
    background: var(--paper-ink);
    color: var(--paper);
  }

  button:disabled {
    opacity: 0.55;
  }

  button.first:disabled {
    color: var(--paper);
  }

  .which {
    display: flex;
    gap: 8px;
    align-items: baseline;
  }

  .choice {
    position: relative;
    flex: 1;
    min-width: 0;
  }

  .choice svg {
    position: absolute;
    right: 8px;
    top: calc(50% - 3px);
    pointer-events: none;
    fill: none;
    stroke: var(--paper-ink);
    stroke-width: 1.4;
  }

  select {
    appearance: none;
    width: 100%;
    padding: 3px 24px 3px 8px;
    border-radius: 0;
    border: 1px solid color-mix(in srgb, var(--paper-ink) 45%, transparent);
    background: transparent;
    font: inherit;
    color: inherit;
  }

  option {
    background: var(--paper);
    color: var(--paper-ink);
  }
</style>
