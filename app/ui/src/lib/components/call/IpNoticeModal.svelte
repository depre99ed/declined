<!-- Affiché une seule fois, avant le premier appel : la liaison directe révèle l'adresse IP. -->
<script lang="ts">
  import Modal from "../ui/Modal.svelte";
  import Button from "../ui/Button.svelte";
  let { onaccept, onclose }: { onaccept: () => void; onclose: () => void } = $props();
  function go() {
    onclose();
    onaccept();
  }
</script>

<Modal title="Avant ton premier appel" {onclose}>
  <p>Un appel relie directement ton ordinateur à celui des autres participants. Personne au milieu ne peut l'écouter.</p>
  <p>En contrepartie, <strong>chaque participant peut voir ton adresse IP</strong>. Elle indique ton fournisseur d'accès et ta région approximative, pas ton adresse postale.</p>
  <p>Si ça te gêne, choisis « Appeler par ton relais » dans Paramètres, Voix et vidéo.</p>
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
