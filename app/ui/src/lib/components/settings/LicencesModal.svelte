<!-- Textes des licences des composants livrés. Chargés seulement à l'ouverture. -->
<script lang="ts">
  import Modal from "../ui/Modal.svelte";
  import Button from "../ui/Button.svelte";
  import Spinner from "../ui/Spinner.svelte";
  let { onclose }: { onclose: () => void } = $props();
  const text = import("../../licences.txt?raw").then((m) => m.default);
</script>

<Modal title="Licences des composants" size="lg" {onclose}>
  {#await text}
    <div class="wait"><Spinner /></div>
  {:then t}
    <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
    <pre class="selectable" tabindex="0">{t}</pre>
  {/await}
  {#snippet footer()}<Button variant="secondary" onclick={onclose}>Fermer</Button>{/snippet}
</Modal>

<style>
  .wait {
    display: flex;
    justify-content: center;
    padding: 48px 0;
  }
  pre {
    max-height: 55vh;
    overflow: auto;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    font-family: var(--font-code);
    font-size: var(--fs-12);
    line-height: calc(18px * var(--font-scale));
    color: var(--interactive-normal);
  }
</style>
