<!-- Ponts Tor : ce qu'il faut pour cacher l'usage de Tor (programme de l'équipe Tor et adresses de ponts). -->
<script lang="ts">
  import { tick, untrack } from "svelte";
  import type { TorBridges } from "../../api/types";
  import { core, errorText } from "../../state/core.svelte";
  import { ui } from "../../state/ui.svelte";
  import Modal from "../ui/Modal.svelte";
  import Button from "../ui/Button.svelte";
  import Notice from "../ui/Notice.svelte";
  import Spinner from "../ui/Spinner.svelte";
  import EmptyState from "../ui/EmptyState.svelte";
  import TextArea from "../ui/TextArea.svelte";

  let { onclose }: { onclose: () => void } = $props();
  let info = $state<TorBridges | null>(null);
  let text = $state("");
  let loadError = $state<string | null>(null);
  let error = $state<string | null>(null);
  let busy = $state(false);

  async function load() {
    loadError = null;
    try {
      info = await core.backend.torBridges();
      text = info.bridges.join("\n");
    } catch (e) {
      loadError = errorText(e);
    }
  }
  $effect(() => untrack(() => void load()));

  async function save(e: SubmitEvent) {
    e.preventDefault();
    busy = true;
    error = null;
    try {
      await core.backend.torSetBridges({ text });
      const now = await core.backend.torBridges();
      // Tout est là et Tor tourne : on va au bout de ce que la personne est venue faire.
      const go = now.program;
      if (go && core.settings?.torEnabled && !core.settings.hideTor) await core.setSettings({ hideTor: true });
      // Sans le programme, l'option ne peut pas marcher : elle ne doit pas rester allumée.
      if (!go && core.settings?.hideTor) await core.setSettings({ hideTor: false });
      ui.toast("success", !now.bridges.length ? "Declined utilise les ponts de l'équipe Tor." : core.settings?.hideTor ? "L'usage de Tor est maintenant caché." : "Ponts enregistrés.");
      core.torHint = false;
      onclose();
    } catch (err) {
      error = errorText(err);
      void tick().then(() => document.querySelector("#bridges .err")?.scrollIntoView({ block: "nearest" }));
    } finally {
      busy = false;
    }
  }
</script>

<Modal title="Cacher que tu utilises Tor" subtitle="Un pont est une entrée discrète vers Tor : ton fournisseur d'accès ne la reconnaît pas." size="md" {onclose}>
  {#if loadError}
    <EmptyState tone="error" text={loadError}><Button size="sm" variant="secondary" onclick={load}>Réessayer</Button></EmptyState>
  {:else if !info}
    <div class="center"><Spinner /></div>
  {:else}
    <form id="bridges" onsubmit={save}>
      {#if !info.program}
        <Notice tone="warning">Programme absent : cette copie de Declined est livrée sans « lyrebird », le programme de l'équipe Tor qui déguise la connexion. L'option restera coupée sans lui.</Notice>
      {/if}
      <p>
        Laisse vide pour utiliser les ponts livrés avec Declined : ils suffisent face à un fournisseur d'accès. Leurs adresses sont publiques, donc un État peut les reconnaître. Pour plus de discrétion, l'équipe Tor en donne d'autres gratuitement sur
        <button type="button" class="a" onclick={() => ui.openLink("https://bridges.torproject.org/options")}>bridges.torproject.org</button> : colle ici les lignes reçues (« webtunnel » ou « obfs4 »).
      </p>
      {#if error}<p class="err" role="alert">{error}</p>{/if}
      <TextArea label="Ponts, un par ligne" bind:value={text} rows={5} placeholder="obfs4 …" disabled={busy} />
    </form>
  {/if}
  {#snippet footer()}
    <Button variant="secondary" size="lg" onclick={onclose}>Annuler</Button>
    <Button type="submit" form="bridges" size="lg" loading={busy} disabled={!info || text.trim() === info.bridges.join("\n")}>Enregistrer</Button>
  {/snippet}
</Modal>

<style>
  form {
    display: flex;
    flex-direction: column;
    gap: 16px;
  }
  p {
    font-size: var(--fs-14);
    line-height: calc(20px * var(--font-scale));
    color: var(--text-muted);
  }
  .a {
    color: var(--link);
    border-radius: var(--r-4);
  }
  .a:hover {
    text-decoration: underline;
  }
  .err {
    color: var(--danger-text);
  }
  .center {
    display: flex;
    justify-content: center;
    padding: 48px 0;
  }
</style>
