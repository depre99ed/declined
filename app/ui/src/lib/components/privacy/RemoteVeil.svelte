<!-- Voile opaque posé sur les messages tant qu'un logiciel de contrôle à distance est actif. -->
<script lang="ts">
  import { veil } from "../../privacy/veil.svelte";
  import { Monitor } from "../../icons";
  import Button from "../ui/Button.svelte";
</script>

<div class="veil" role="alert">
  <span class="ic"><Monitor size={32} /></span>
  <h3>Messages masqués</h3>
  <p><strong>{veil.names}</strong> {veil.software.length > 1 ? "sont actifs" : "est actif"} sur ce PC : quelqu'un voit peut-être ton écran à distance.</p>
  <Button variant="secondary" onclick={() => veil.lift()}>Afficher quand même</Button>
</div>

<style>
  .veil {
    position: absolute;
    inset: 0;
    z-index: 6;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 8px;
    padding: 16px;
    background: var(--wash, none) var(--bg-chat);
    text-align: center;
    animation: in var(--t-fast) var(--ease);
  }
  .ic {
    color: var(--interactive-normal);
  }
  h3 {
    font-size: var(--fs-20);
    font-weight: 600;
    line-height: calc(24px * var(--font-scale));
    color: var(--text-strong);
  }
  p {
    max-width: 400px;
    margin-bottom: 8px;
    font-size: var(--fs-14);
    line-height: calc(20px * var(--font-scale));
    color: var(--text-muted);
  }
  strong {
    font-weight: 500;
    color: var(--text-normal);
  }
  @keyframes in {
    from {
      opacity: 0;
    }
  }
</style>
