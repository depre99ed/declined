<!-- Étiquette d'un compte qui n'est pas une personne. Dessinée par l'appli qui lit, jamais par celui qui envoie. -->
<script lang="ts">
  import { tooltip } from "../../actions/tooltip";
  let { label, tip }: { label: string; tip: string } = $props();
</script>

<span class="tag" use:tooltip={tip}>{label}</span>

<style>
  .tag {
    flex: none;
    display: inline-block;
    padding: 0 5px;
    border-radius: var(--r-4);
    background: var(--bg-icon);
    font-size: var(--fs-12);
    font-weight: 500;
    line-height: calc(16px * var(--font-scale));
    color: var(--text-muted);
    vertical-align: middle;
  }
</style>
