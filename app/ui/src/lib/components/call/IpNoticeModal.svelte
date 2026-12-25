<!-- Affiché une seule fois, avant le premier appel : la liaison directe révèle l'adresse IP. -->
<script lang="ts">
  import { vp } from "../../state/viewport.svelte";
  import Modal from "../ui/Modal.svelte";
  import { core } from "../../state/core.svelte";
  import Button from "../ui/Button.svelte";
  let { onaccept, onclose }: { onaccept: () => void; onclose: () => void } = $props();
  function go() {
    onclose();
    onaccept();
  }
</script>

<Modal title="Avant ton premier appel" {onclose}>
  <p>Un appel relie directement {vp.mobile ? "ton téléphone à l'appareil" : "ton ordinateur à celui"} des autres participants. Personne au milieu ne peut l'écouter.</p>
  <p>En contrepartie, <strong>chaque participant peut voir ton adresse IP</strong>. Elle indique ton fournisseur d'accès et ta région approximative, pas ton adresse postale.</p>
  {#if core.settings?.torEnabled}<p>Tor sert à trouver l'autre personne et cache ton adresse à ton relais, mais il est trop lent pour la voix.</p>{/if}
  <p>Si ça te gêne, active « Cacher ton adresse IP aux autres » dans Paramètres, Données et confidentialité.</p>
  {#snippet footer()}
    <Button variant="secondary" onclick={onclose}>Annuler</Button>
    <Button data-autofocus onclick={go}>J'ai compris, continuer</Button>
  {/snippet}
</Modal>

<style>
  p {
    font-size: var(--fs-16);
    line-height: 22px;
    color: var(--text-normal);
  }
  p + p {
    margin-top: 12px;
  }
  strong {
    font-weight: 600;
    color: var(--text-strong);
  }
</style>
