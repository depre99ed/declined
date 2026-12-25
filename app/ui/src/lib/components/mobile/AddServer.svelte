<!-- « Serveurs » (le + de la colonne) : créer le sien à partir d'un modèle, ou entrer avec un code. -->
<script lang="ts">
  import { ui } from "../../state/ui.svelte";
  import AddServerModal, { MODELS } from "../server/AddServerModal.svelte";
  import { Hash } from "../../icons";
  const cards = [{ id: "own" as const, label: "Le mien", icon: Hash, text: "Une page blanche : un salon écrit, un salon vocal, le reste est à toi." }, ...MODELS];
</script>

<h1>Serveurs</h1>
<div class="body scroll">
  <h2>Crée un endroit pour toi et tes amis</h2>
  <p>Un serveur regroupe des salons pour un même groupe de personnes. Il vit sur les appareils de ses membres.</p>
  <div class="cards" role="list" data-no-swipe>
    {#each cards as c (c.id)}
      <div role="listitem">
        <button type="button" class="card" onclick={() => ui.openModal(AddServerModal, { step: "custom", template: c.id })}>
          <span class="art"><c.icon size={40} /></span>
          <strong>{c.label}</strong>
          <span>{c.text}</span>
        </button>
      </div>
    {/each}
  </div>
  <button type="button" class="big main" onclick={() => ui.openModal(AddServerModal, { step: "custom" })}>Créer un serveur</button>
  <button type="button" class="big" onclick={() => ui.openModal(AddServerModal, { step: "join" })}>J'ai un code d'invitation</button>
</div>

<style>
  h1 {
    flex: none;
    margin: 16px 16px 8px;
    font-size: var(--fs-20);
    font-weight: 500;
    line-height: calc(24px * var(--font-scale));
    color: var(--text-normal);
  }
  .body {
    flex: 1;
    min-height: 0;
    padding: 8px 16px calc(80px + var(--safe-b));
  }
  h2 {
    font-size: var(--fs-16);
    font-weight: 500;
    line-height: calc(20px * var(--font-scale));
    color: var(--text-normal);
  }
  p {
    margin: 4px 0 12px;
    font-size: var(--fs-14);
    line-height: calc(18px * var(--font-scale));
    color: var(--interactive-normal);
  }
  .cards {
    display: flex;
    gap: 9px;
    margin: 0 -16px;
    padding: 0 16px;
    overflow-x: auto;
    scrollbar-width: none;
    overscroll-behavior-x: contain;
  }
  .card {
    display: flex;
    flex-direction: column;
    gap: 6px;
    width: 203px;
    height: 100%;
    min-height: 212px;
    padding: 16px;
    border: 1px solid #1e1e20;
    border-radius: 16px;
    background: var(--m-page-card);
    font-size: var(--fs-14);
    line-height: calc(18px * var(--font-scale));
    color: var(--interactive-normal);
    text-align: left;
  }
  .card:active {
    background: var(--bg-selected);
  }
  .art {
    display: flex;
    align-items: center;
    justify-content: center;
    height: 76px;
    margin-bottom: 4px;
    color: var(--text-normal);
  }
  strong {
    font-size: var(--fs-16);
    font-weight: 500;
    line-height: calc(20px * var(--font-scale));
    color: var(--text-normal);
  }
  .cards > div {
    display: flex;
  }
  .big {
    width: 100%;
    height: 40px;
    margin-top: 9px;
    border: 1px solid #27272a;
    border-radius: var(--r-8);
    background: var(--bg-selected);
    font-size: var(--fs-14);
    font-weight: 500;
    text-align: center;
    color: var(--text-normal);
  }
  .main {
    margin-top: 13px;
    border-color: var(--accent);
    background: var(--accent);
    color: var(--white);
  }
  .main:active {
    background: var(--accent-active);
  }
</style>
