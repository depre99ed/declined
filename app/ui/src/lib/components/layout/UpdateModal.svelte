<!-- « Mise à jour disponible » : au lancement, ou d'un clic sur la flèche verte. Rien ne s'installe sans clic. -->
<script lang="ts">
  import { core } from "../../state/core.svelte";
  import { update } from "../../state/update.svelte";
  import { fileSize } from "../../util/format";
  import Modal from "../ui/Modal.svelte";
  import Button from "../ui/Button.svelte";
  import Notice from "../ui/Notice.svelte";

  const lines = $derived((update.info?.notes ?? "").split("\n").map((l) => l.replace(/^- /, "").trim()).filter(Boolean).slice(0, 8));
  const busy = $derived(update.progress !== null);
  const pct = $derived(Math.round((update.progress ?? 0) * 100));
  const close = () => {
    if (!busy) update.open = false;
  };
</script>

<Modal title="Mise à jour disponible" subtitle="Version {update.info?.version} · tu as la {update.info?.current} · {fileSize(update.info?.size ?? 0)}" dismissable={!busy} onclose={close}>
  <div class="stack">
    {#if lines.length}
      <ul>
        {#each lines as l, i (i)}<li>{l}</li>{/each}
      </ul>
    {/if}
    {#if busy}
      <div class="prog">
        <div class="bar" role="progressbar" aria-label="Téléchargement de la mise à jour" aria-valuemin="0" aria-valuemax="100" aria-valuenow={pct}><span style="transform:scaleX({update.progress})"></span></div>
        <p>{pct < 100 ? `Téléchargement : ${pct} %` : "Vérification de la signature, puis redémarrage."}</p>
      </div>
    {:else if update.error}
      <Notice tone="danger">{update.error}</Notice>
    {:else if core.call}
      <Notice tone="warning">L'appli va redémarrer : ton appel sera coupé.</Notice>
    {/if}
  </div>
  {#snippet footer()}
    <Button variant="secondary" disabled={busy} onclick={close}>Plus tard</Button>
    <Button variant="primary" loading={busy} onclick={() => update.install()} data-autofocus>Mettre à jour</Button>
  {/snippet}
</Modal>

<style>
  .stack {
    display: grid;
    gap: 16px;
  }
  ul {
    list-style: disc;
    padding-left: 20px;
    display: grid;
    gap: 8px;
    font-size: var(--fs-16);
    line-height: calc(20px * var(--font-scale));
    color: var(--text-normal);
  }
  .prog p {
    margin-top: 8px;
    font-size: var(--fs-14);
    color: var(--text-muted);
    font-variant-numeric: tabular-nums;
  }
  .bar {
    height: 8px;
    border-radius: var(--r-4);
    background: var(--bg-icon);
    overflow: hidden;
  }
  .bar span {
    display: block;
    height: 100%;
    background: var(--accent);
    transform-origin: left;
    transition: transform var(--t-mid) linear;
  }
</style>
