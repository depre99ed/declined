<!-- Remplace la zone de saisie quand le salon ne me laisse pas écrire. -->
<script lang="ts">
  import { Lock } from "../../icons";
</script>

<div class="n" role="note">
  <Lock size={20} />
  <span>Tu n'as pas la permission d'écrire dans ce salon.</span>
</div>

<style>
  .n {
    flex: none;
    display: flex;
    align-items: center;
    gap: 16px;
    min-height: 56px;
    margin: 0 8px 8px;
    padding: 10px 16px;
    border: 1px solid var(--line-input);
    border-radius: var(--r-8);
    background: var(--bg-input);
    font-size: var(--fs-16);
    line-height: calc(20px * var(--font-scale));
    color: var(--interactive-normal);
  }
  .n :global(svg) {
    flex: none;
  }
</style>
