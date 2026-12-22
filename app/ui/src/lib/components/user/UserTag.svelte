<!-- Nom de compte complet « nom#CODE » : le code vient de la clé. Un clic le copie (sauf dans un bouton). -->
<script lang="ts">
  import { ui } from "../../state/ui.svelte";
  import { copyText } from "../../util/clipboard";
  import { tooltip } from "../../actions/tooltip";
  let { username, tag, copy = false }: { username: string | undefined; tag: string | undefined; copy?: boolean } = $props();
  async function go() {
    await copyText(`${username}#${tag}`);
    ui.toast("success", "Nom de compte copié.");
  }
</script>

{#if copy}
  <button type="button" class="ut" aria-label="Copier {username}#{tag}" use:tooltip={"Copier"} onclick={go}>{username}<span class="tag">#{tag}</span></button>
{:else}
  <span class="ut">{username}<span class="tag">#{tag}</span></span>
{/if}

<style>
  .ut {
    border-radius: var(--r-4);
    overflow-wrap: anywhere;
  }
  button:hover {
    text-decoration: underline;
  }
  .tag {
    font-family: var(--font-code);
    font-size: 0.92em;
    font-variant-numeric: tabular-nums;
    color: var(--text-muted);
  }
</style>
