<!--
  Ce qui doit rester sous les yeux pendant tout l'appel, où qu'on soit dans l'appli (plein écran compris) :
  à qui je chuchote, et où passe ma voix (ou celle des autres).
-->
<script lang="ts">
  import { core } from "../../state/core.svelte";
  import { call } from "../../call/call.svelte";
  import { Ear, Cable } from "../../icons";

  const mic = $derived(core.call?.mic);
  const who = (id: string) => core.displayName(id, call.server?.id);

  const names = (ids: string[]) => {
    const n = ids.map((id) => core.displayName(id, call.server?.id));
    return n.length < 2 ? n.join("") : `${n.slice(0, -1).join(", ")} et ${n[n.length - 1]}`;
  };
</script>

<div class="banners">
  {#each mic?.asks ?? [] as id (id)}
    <div class="banner warn" role="alertdialog" aria-label="Demande de {who(id)}">
      <Cable size={16} />
      <span>{who(id)} veut faire entendre ta voix dans un autre appel</span>
      <button type="button" onclick={() => call.answerVoice(id, true)}>Accepter</button>
      <button type="button" onclick={() => call.answerVoice(id, false)}>Refuser</button>
    </div>
  {/each}
  {#each mic?.lent ?? [] as id (id)}
    {@const on = mic?.used.includes(id)}
    <div class="banner" class:live={on} role="status">
      <Cable size={16} />
      <span>{on ? `Ta voix passe dans l'autre appel de ${who(id)}` : `${who(id)} peut faire entendre ta voix ailleurs`}</span>
      <button type="button" onclick={() => call.answerVoice(id, false)}>Retirer mon accord</button>
    </div>
  {/each}
  {#each mic?.passing ?? [] as id (id)}
    <div class="banner warn" role="status">
      <Cable size={16} />
      <span>La voix de {who(id)} passe dans ton autre appel</span>
      <button type="button" onclick={() => call.passVoice(id, false)}>Arrêter</button>
    </div>
  {/each}
  {#if call.whisper.length}
    <div class="banner warn" role="status">
      <Ear size={16} />
      <span>Tu chuchotes à {names(call.whisper)}</span>
      <button type="button" onclick={() => call.whisperTo([])}>Arrêter</button>
    </div>
  {/if}
</div>

<style>
  .banners {
    position: fixed;
    top: 8px;
    left: 50%;
    transform: translateX(-50%);
    z-index: 60;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
    pointer-events: none;
    /* L'appli cache tout sauf la scène en plein écran : ceci reste. */
    visibility: visible;
  }
  .banner {
    display: flex;
    align-items: center;
    gap: 12px;
    max-width: min(560px, calc(100vw - 32px));
    padding: 6px 6px 6px 12px;
    border-radius: var(--r-8);
    border: 1px solid var(--line-menu);
    background: var(--bg-elevated);
    box-shadow: var(--shadow-pop);
    font-size: var(--fs-14);
    line-height: 18px;
    color: var(--text-normal);
    pointer-events: auto;
    animation: fade var(--t-mid) var(--ease);
  }
  .banner > :global(svg) {
    flex: none;
  }
  .warn > :global(svg) {
    color: var(--warning);
  }
  .live {
    border-color: var(--danger);
  }
  .live > :global(svg) {
    color: var(--danger);
  }
  button {
    flex: none;
    height: 28px;
    padding: 0 12px;
    border-radius: var(--r-8);
    background: var(--bg-tab-selected);
    font-weight: 500;
    color: var(--text-strong);
  }
  button:hover {
    background: var(--bg-selected);
  }
  @keyframes fade {
    from {
      opacity: 0;
    }
  }
</style>
