<!-- L'autre personne a activé le mode fantôme : on propose de faire pareil, une seule fois. -->
<script lang="ts">
  import type { User } from "../../api/types";
  import { core } from "../../state/core.svelte";
  import { setGhost } from "../../privacy/actions";
  import { Ghost, X } from "../../icons";
  import Button from "../ui/Button.svelte";
  let { user }: { user: User } = $props();
  // Un seul souvenir pour toutes les conversations : une liste d'amis n'a rien à faire en clair sur le disque.
  const KEY = "declined.ghostHint";
  let closed = $state(!!localStorage.getItem(KEY));
  let busy = $state(false);
  function dismiss() {
    localStorage.setItem(KEY, "1");
    closed = true;
  }
  async function on() {
    busy = true;
    await setGhost(true);
    busy = false;
  }
</script>

{#if !closed && !core.settings?.ghostMode}
  <div class="bar" role="note">
    <span class="ic"><Ghost size={18} /></span>
    <span class="t"><strong>{user.displayName}</strong> utilise le mode fantôme. Votre conversation n'est vraiment discrète que si vous l'avez tous les deux.</span>
    <Button size="sm" variant="secondary" loading={busy} onclick={on}>L'activer aussi</Button>
    <button type="button" class="x" aria-label="Ne plus proposer" onclick={dismiss}><X size={18} /></button>
  </div>
{/if}

<style>
  .bar {
    flex: none;
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 8px 16px;
    border-bottom: 1px solid var(--line);
    font-size: var(--fs-14);
    line-height: calc(18px * var(--font-scale));
    color: var(--text-muted);
  }
  .ic {
    flex: none;
    color: var(--interactive-normal);
  }
  .t {
    flex: 1;
    min-width: 0;
  }
  strong {
    font-weight: 500;
    color: var(--text-normal);
  }
  .x {
    flex: none;
    display: flex;
    color: var(--interactive-normal);
    border-radius: var(--r-4);
  }
  .x:hover {
    color: var(--interactive-hover);
  }
</style>
