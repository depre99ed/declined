<!-- « Relais de la communauté » : l'activer, le couper, voir où en est la demande. Absent si cette version n'en connaît pas. -->
<script lang="ts">
  import { untrack } from "svelte";
  import type { CommunityRelay } from "../../api/types";
  import { core, errorText } from "../../state/core.svelte";
  import { ui } from "../../state/ui.svelte";
  import { words } from "../../util/words";
  import { acceptCommunity } from "../../privacy/community";
  import Button from "../ui/Button.svelte";
  import Toggle from "../ui/Toggle.svelte";
  import Row from "./Row.svelte";

  const s = $derived(core.settings!);
  let c = $state<CommunityRelay | null>(null);
  let busy = $state(false);

  async function read(retry = false) {
    try {
      const before = c?.state;
      c = await core.backend.getCommunityRelay({ retry });
      // Boîte obtenue ou rendue : la liste des relais au-dessus change.
      if (before && before !== c.state) core.settings = await core.backend.getSettings();
    } catch (e) {
      ui.toast("error", errorText(e));
    }
  }
  $effect(() => {
    // Sans « untrack », ce que lit `read` avant d'attendre relancerait l'effet sans fin.
    untrack(() => void read());
    const t = setInterval(() => void read(), 3000);
    return () => clearInterval(t);
  });

  async function set(on: boolean) {
    busy = true;
    if (on) await acceptCommunity();
    else await core.setSettings({ communityRelay: false });
    await read();
    busy = false;
  }

  const line = $derived.by(() => {
    switch (c?.state) {
      case "tor":
        return "En attente : il ne se joint que par Tor, qui est coupé.";
      case "asking":
        return core.tor.status === "ready" ? `Demande en cours. ${words.mine} fait un petit calcul, une seule fois.` : "En attente de Tor… La première fois, compte une à deux minutes.";
      case "ready":
        return "Ta boîte est prête.";
      case "replaced":
        return "En réserve : tu as déjà une boîte sur un autre relais, c'est elle qui sert.";
      case "error":
        return `${c.error ?? "Pas de réponse."} Declined réessaie tout seul, et tout le reste continue de marcher.`;
      default:
        return null;
    }
  });
</script>

{#if c?.available}
  <Row
    label="Relais de la communauté"
    text="Une petite boîte aux lettres (40 Mo, messages gardés 7 jours) pour commencer sans ton propre relais. La personne qui l'héberge voit des heures et des volumes, jamais tes messages ni ton adresse IP. Il passe par Tor, donc plus lentement."
  >
    {#if line}<p class="line" class:bad={c.state === "error"} role="status">{line}</p>{/if}
    {#if c.state === "error"}<div class="again"><Button variant="secondary" size="sm" onclick={() => read(true)}>Réessayer</Button></div>{/if}
    {#if c.state === "tor"}<div class="again"><Button variant="secondary" size="sm" loading={busy} onclick={() => set(true)}>Activer Tor</Button></div>{/if}
    {#snippet control()}<Toggle label="Relais de la communauté" checked={s.communityRelay} disabled={busy} onchange={set} />{/snippet}
  </Row>
{/if}

<style>
  .line {
    margin-top: 8px;
    font-size: var(--fs-14);
    line-height: calc(18px * var(--font-scale));
    color: var(--text-normal);
  }
  .bad {
    color: var(--danger-text);
  }
  .again {
    margin-top: 8px;
  }
</style>
