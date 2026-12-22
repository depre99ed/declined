<script lang="ts">
  import type { Server } from "../../../api/types";
  import { core, errorText } from "../../../state/core.svelte";
  import { ui } from "../../../state/ui.svelte";
  import Toggle from "../../ui/Toggle.svelte";
  import Notice from "../../ui/Notice.svelte";
  import Row from "../../settings/Row.svelte";
  import PageHead from "./PageHead.svelte";
  let { server }: { server: Server } = $props();
  const unofficial = $derived(server.members.filter((m) => core.user(m.userId)?.official === false));
  async function set(v: boolean) {
    try {
      await core.backend.updateServer({ serverId: server.id, allowUnofficialClients: v });
    } catch (e) {
      ui.toast("error", errorText(e));
    }
  }
</script>

<PageHead title="Sécurité" text="Règles appliquées à tous les membres de ce serveur." />
<Row label="Accepter les versions non officielles de l'appli" text="Une version modifiée peut ignorer les ordres d'effacement, les messages éphémères et la protection contre les captures. Refusées, ces personnes ne reçoivent plus les messages du serveur.">
  {#snippet control()}<Toggle label="Accepter les versions non officielles" checked={server.allowUnofficialClients} onchange={set} />{/snippet}
</Row>
{#if unofficial.length}
  <div class="n">
    <Notice tone="warning">{unofficial.length === 1 ? "Un membre utilise" : `${unofficial.length} membres utilisent`} une version non officielle : {unofficial.map((m) => core.displayName(m.userId, server.id)).join(", ")}.</Notice>
  </div>
{/if}

<style>
  .n {
    margin-top: 24px;
  }
</style>
