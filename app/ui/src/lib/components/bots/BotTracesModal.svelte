<!-- Ce que j'ai envoyé à un bot. La liste est tenue par mon appareil, pas par le bot : elle ne dépend pas de sa parole. -->
<script lang="ts">
  import type { BotTrace } from "../../api/types";
  import { core, errorText } from "../../state/core.svelte";
  import { fullDate } from "../../util/format";
  import Button from "../ui/Button.svelte";
  import Modal from "../ui/Modal.svelte";
  let { serverId, botId, onclose }: { serverId: string | null; botId: string; onclose: () => void } = $props();
  const KIND = { command: "Commande", component: "Bouton ou menu", form: "Formulaire", message: "Message qui le concerne" };
  const where = (id: string) => (core.channel(id) ? "#" + core.channel(id)!.name : core.dm(id) ? "en privé" : "dans un fil");
  const list: Promise<BotTrace[]> = core.backend.getBotTraces({ botId }).then((l) => l.reverse());
</script>

<Modal title="Ce que {core.displayName(botId, serverId)} a reçu de toi" subtitle="Noté sur cet appareil seulement, pendant 30 jours au plus. Les salons qu'il lit en entier n'y figurent pas." size="cc" {onclose}>
  {#await list then l}
    {#if l.length}
      <ul>
        {#each l as t, i (i)}
          <li>
            <p class="h">{KIND[t.kind] ?? "Demande"} · {where(t.channelId)} · <time>{fullDate(t.at)}</time></p>
            {#if t.text}<p class="t">{t.text}</p>{/if}
          </li>
        {/each}
      </ul>
    {:else}
      <p class="none">Rien, depuis cet appareil.</p>
    {/if}
  {:catch e}
    <p class="none">{errorText(e)}</p>
  {/await}
  {#snippet footer()}<Button variant="secondary" onclick={onclose}>Fermer</Button>{/snippet}
</Modal>

<style>
  li {
    padding: 12px 0;
    border-bottom: 1px solid var(--line);
  }
  .h,
  .none {
    font-size: var(--fs-12);
    color: var(--text-muted);
  }
  .t {
    margin-top: 4px;
    font-size: var(--fs-14);
    overflow-wrap: anywhere;
  }
</style>
