<!-- Table de sons : recherche, sons du serveur puis sons livrés, écoute pour soi avant l'envoi, volume. -->
<script lang="ts">
  import { core } from "../../state/core.svelte";
  import { call } from "../../call/call.svelte";
  import { board, BUILTIN, mineSounds, soundsOf, type BoardSound } from "../../call/soundboard.svelte";
  import { addMySound } from "../sounds/pick";
  import { tooltip } from "../../actions/tooltip";
  import { Pause, Plus, Search, Volume2, VolumeX } from "../../icons";
  import { vp } from "../../state/viewport.svelte";
  import Slider from "../ui/Slider.svelte";
  import { openServerSettings } from "../../open";

  let q = $state("");
  // svelte-ignore state_referenced_locally
  let volume = $state(core.settings?.soundboardVolume ?? 0.7);
  const server = $derived(call.server);
  const manage = $derived(!!server && core.can(server.id, "MANAGE_EXPRESSIONS"));
  /** Sous une identité séparée, mes sons me trahiraient : le cœur ne les a d'ailleurs pas. */
  const persona = $derived(!!server?.separateIdentity);
  const mine = $derived(persona ? [] : mineSounds().filter((s) => s.name.toLowerCase().includes(q.trim().toLowerCase())));
  const groups = $derived(
    [
      { title: server?.name ?? "", sounds: soundsOf(server) },
      { title: "Declined", sounds: BUILTIN },
    ]
      .map((g) => ({ ...g, sounds: g.sounds.filter((s) => s.name.toLowerCase().includes(q.trim().toLowerCase())) }))
      .filter((g) => g.sounds.length),
  );
  const hint = $derived(volume === 0 ? "Volume à 0 : tu n'entendras aucun son de la table." : null);
  const off = (s: BoardSound) => !!board.blocked || s.missing;
</script>

{#snippet cell(s: BoardSound)}
  <div class="cell" class:off={off(s)}>
    <button type="button" class="go" disabled={off(s)} aria-label="Jouer {s.name}" use:tooltip={s.missing ? "Ce son n'est pas encore arrivé" : null} onclick={() => board.play(s.id)}>
      <span class="emoji" aria-hidden="true">{s.emoji}</span><span class="ellipsis">{s.name}</span>
    </button>
    <button type="button" class="pre" class:on={board.preview === s.id} disabled={s.missing} aria-label={board.preview === s.id ? "Arrêter l'écoute" : `Écouter ${s.name} sans l'envoyer`} use:tooltip={"Écouter pour toi seulement"} onclick={() => board.listen(s)}>
      {#if board.preview === s.id}<Pause size={16} />{:else}<Volume2 size={16} />{/if}
    </button>
  </div>
{/snippet}

<div class="sb">
  <div class="head">
    <div class="search">
      <!-- svelte-ignore a11y_autofocus -->
      <input bind:value={q} placeholder="Rechercher un son" aria-label="Rechercher un son" autofocus={!vp.mobile} />
      <Search size={18} />
    </div>
    <div class="vol">
      {#if volume === 0}<VolumeX size={18} />{:else}<Volume2 size={18} />{/if}
      <Slider label="Volume de la table de sons" bind:value={volume} format={(v) => `${Math.round(v * 100)} %`} onchange={(v) => core.setSettings({ soundboardVolume: v })} />
    </div>
  </div>
  {#if board.blocked || hint}<p class="why" role="status">{board.blocked ?? hint}</p>{/if}
  <div class="list scroll">
    {#if persona}
      <p class="none-mine">Tes sons personnels ne sont pas proposés sous une identité séparée.</p>
    {:else if !q.trim() || mine.length}
      <div class="mine-head">
        <h3>Mes sons</h3>
        <button type="button" class="add-mine" onclick={addMySound}><Plus size={16} />Ajouter</button>
      </div>
      {#if mine.length}
        <div class="grid">{#each mine as s (s.id)}{@render cell(s)}{/each}</div>
      {:else}
        <p class="none-mine">Aucun pour l'instant. Ajoute un MP3, un WAV ou un OGG.</p>
      {/if}
    {/if}
    {#each groups as g (g.title)}
      <h3 class="ellipsis">{g.title}</h3>
      <div class="grid">
        {#each g.sounds as s (s.id)}{@render cell(s)}{/each}
      </div>
    {:else}
      {#if !mine.length}<p class="none">Aucun son ne porte ce nom.</p>{/if}
    {/each}
    {#if manage && !q && server && !server.sounds.length}
      <button type="button" class="add" onclick={() => openServerSettings(server.id, "sounds")}>Ajouter des sons à {server.name}</button>
    {/if}
  </div>
</div>

<style>
  /* Téléphone : trois cartes par rangée, l'émoji au-dessus du nom. */
  :global([data-mobile]) .sb {
    flex: 1;
    width: 100%;
    max-height: none;
    min-height: 0;
    border: 0;
    border-radius: 0;
    box-shadow: none;
    background: none;
  }
  :global([data-mobile]) .head {
    flex-direction: column;
    align-items: stretch;
    gap: 12px;
    padding: 0 12px 12px;
    border: 0;
  }
  :global([data-mobile]) .search {
    flex: none;
    flex-direction: row-reverse;
    gap: 8px;
    height: 40px;
  }
  :global([data-mobile]) .search input {
    height: 100%;
    font-size: var(--fs-16);
  }
  :global([data-mobile]) .vol {
    width: 100%;
  }
  :global([data-mobile]) .list {
    padding: 0 12px calc(16px + var(--safe-b));
  }
  :global([data-mobile]) h3 {
    font-size: var(--fs-14);
    color: var(--text-normal);
  }
  :global([data-mobile]) .add-mine {
    min-height: 44px;
  }
  :global([data-mobile]) .cell {
    height: 88px;
    border: 1px solid #202023;
    border-radius: 16px;
    background: none;
  }
  :global([data-mobile]) .go {
    flex-direction: column;
    justify-content: center;
    gap: 6px;
    padding: 0 8px;
    font-weight: 600;
  }
  :global([data-mobile]) .go .ellipsis {
    max-width: 100%;
  }
  :global([data-mobile]) .go:active {
    background: var(--m-card);
  }
  :global([data-mobile]) .go .emoji {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 40px;
    height: 40px;
    border-radius: 50%;
    background: var(--m-card);
    font-size: 20px;
  }
  :global([data-mobile]) .pre {
    bottom: auto;
    width: 40px;
    height: 40px;
    opacity: 0.7;
  }
  .sb {
    width: 440px;
    max-height: min(460px, 70vh);
    display: flex;
    flex-direction: column;
    border-radius: var(--r-8);
    background: var(--bg-elevated);
    border: 1px solid var(--line-menu);
    box-shadow: var(--shadow-high);
    overflow: hidden;
  }
  .head {
    display: flex;
    align-items: center;
    gap: 16px;
    padding: 12px 16px;
    border-bottom: 1px solid var(--line);
  }
  .search {
    flex: 1;
    display: flex;
    align-items: center;
    height: 36px;
    padding: 0 10px;
    border-radius: var(--r-8);
    border: 1px solid var(--line-field);
    background: var(--bg-input-alt);
    color: var(--interactive-normal);
  }
  .search:focus-within {
    border-color: var(--accent);
  }
  input {
    flex: 1;
    min-width: 0;
    border: 0;
    outline: none;
    background: none;
    font-size: var(--fs-14);
    color: var(--text-normal);
  }
  .vol {
    width: 160px;
    display: flex;
    align-items: center;
    gap: 8px;
    color: var(--interactive-normal);
  }
  .vol :global(.slider) {
    flex: 1;
    min-width: 0;
  }
  .vol :global(svg) {
    flex: none;
  }
  .why {
    padding: 8px 16px;
    font-size: var(--fs-14);
    color: var(--warning);
  }
  .list {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 0 16px 16px;
  }
  h3 {
    margin: 12px 0 8px;
    font-size: var(--fs-12);
    font-weight: 600;
    color: var(--text-muted);
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 8px;
  }
  .cell {
    position: relative;
    display: flex;
    height: 44px;
    border-radius: var(--r-8);
    background: var(--bg-button-secondary);
    transition: background-color var(--t-fast) var(--ease), opacity var(--t-fast) var(--ease);
  }
  .cell:hover:not(.off),
  .cell:focus-within:not(.off) {
    background: var(--bg-button-secondary-hover);
  }
  .off .go {
    opacity: 0.4;
  }
  .go {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 0 10px;
    border-radius: inherit;
    font-size: var(--fs-14);
    font-weight: 500;
    color: var(--text-normal);
    text-align: left;
    transition: opacity var(--t-fast) var(--ease);
  }
  .cell:hover .go,
  .cell:has(.pre:focus-visible, .pre.on) .go {
    padding-right: 32px;
  }
  .emoji {
    flex: none;
    font-size: 18px;
    line-height: 1;
  }
  .pre {
    position: absolute;
    right: 0;
    top: 0;
    bottom: 0;
    width: 32px;
    display: flex;
    align-items: center;
    justify-content: center;
    border-radius: inherit;
    color: var(--interactive-normal);
    opacity: 0;
    transition: opacity var(--t-fast) var(--ease);
  }
  .cell:hover .pre:not(:disabled),
  .pre:focus-visible,
  .pre.on {
    opacity: 1;
  }
  .pre:hover {
    color: var(--interactive-hover);
  }
  .pre.on {
    color: var(--accent-text);
  }
  .none {
    padding: 32px 0;
    text-align: center;
    font-size: var(--fs-14);
    color: var(--text-muted);
  }
  .mine-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }
  .add-mine {
    display: flex;
    align-items: center;
    gap: 4px;
    margin-top: 4px;
    font-size: var(--fs-14);
    font-weight: 500;
    color: var(--link);
  }
  .add-mine:hover {
    text-decoration: underline;
  }
  .none-mine {
    margin-top: 4px;
    font-size: var(--fs-14);
    color: var(--text-muted);
  }
  .add {
    margin-top: 16px;
    font-size: var(--fs-14);
    font-weight: 500;
    color: var(--link);
  }
  .add:hover {
    text-decoration: underline;
  }
</style>
