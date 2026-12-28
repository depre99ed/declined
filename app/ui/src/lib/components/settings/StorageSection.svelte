<!-- Place prise par les fichiers, conversation par conversation. On ne libère que ce qui peut se redemander. -->
<script lang="ts">
  import { onMount } from "svelte";
  import type { StorageUse } from "../../api/types";
  import { core, errorText } from "../../state/core.svelte";
  import { ui } from "../../state/ui.svelte";
  import { fileSize } from "../../util/format";
  import { words } from "../../util/words";
  import Button from "../ui/Button.svelte";
  import ConfirmModal from "../ui/ConfirmModal.svelte";
  import Spinner from "../ui/Spinner.svelte";

  const FIRST = 6;
  let list = $state.raw<StorageUse[] | null>(null);
  let error = $state("");
  let all = $state(false);
  const load = () => core.backend.getStorage().then((l) => (list = l), (e) => (error = errorText(e)));
  onMount(() => void load());

  const total = $derived(list?.reduce((n, u) => n + u.bytes, 0) ?? 0);
  const top = $derived(Math.max(1, ...(list ?? []).map((u) => u.bytes)));
  const shown = $derived(all ? (list ?? []) : (list ?? []).slice(0, FIRST));
  function label(u: StorageUse) {
    const dm = core.dm(u.channelId);
    if (dm) return core.dmTitle(dm);
    const server = core.servers.find((s) => s.channels.some((c) => c.id === u.channelId));
    if (server) return `${core.channel(u.channelId)?.name} / ${server.name}`;
    return u.channelId ? "Fil de discussion" : "Autres conversations";
  }
  const files = (n: number) => `${n} fichier${n > 1 ? "s" : ""}`;

  const free = (u: StorageUse) =>
    ui.openModal(ConfirmModal, {
      title: `Libérer ${fileSize(u.freeBytes)}`,
      text: `${files(u.freeFiles)} reçu${u.freeFiles > 1 ? "s" : ""} dans « ${label(u)} » ${u.freeFiles > 1 ? "seront effacés" : "sera effacé"} de ${words.here}. Les messages restent. Pour revoir un fichier, il faudra le redemander, et que quelqu'un de la conversation l'ait encore. Enregistre d'abord ceux auxquels tu tiens.`,
      confirm: "Libérer",
      danger: true,
      onconfirm: async () => {
        const n = await core.backend.freeStorage({ channelId: u.channelId });
        await load();
        ui.toast("success", `${fileSize(n)} libérés.`);
      },
    });
</script>

{#if error}
  <p class="none" role="alert">{error}</p>
{:else if !list}
  <div class="wait"><Spinner /></div>
{:else if !list.length}
  <p class="none">Aucun fichier gardé sur {words.here}.</p>
{:else}
  <p class="total"><strong class="tabular">{fileSize(total)}</strong> de fichiers sur {words.here}</p>
  <ul>
    {#each shown as u (u.channelId)}
      <li>
        <div class="who">
          <span class="ellipsis">{label(u)}</span>
          <span class="n tabular">{fileSize(u.bytes)} · {files(u.files)}</span>
          <span class="bar" aria-hidden="true"><span style:width="{(u.bytes / top) * 100}%"></span></span>
        </div>
        {#if u.freeBytes}<Button size="sm" variant="secondary" onclick={() => free(u)}>Libérer {fileSize(u.freeBytes)}</Button>{/if}
      </li>
    {/each}
  </ul>
  {#if list.length > FIRST}<Button size="sm" variant="secondary" onclick={() => (all = !all)}>{all ? "Voir moins" : `Voir les ${list.length - FIRST} autres`}</Button>{/if}
{/if}

<style>
  .total {
    font-size: var(--fs-14);
    color: var(--text-muted);
  }
  .total strong {
    font-weight: 600;
    color: var(--text-strong);
  }
  ul {
    display: flex;
    flex-direction: column;
    gap: 16px;
    margin: 16px 0;
  }
  li {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
  }
  .who {
    flex: 1;
    min-width: 0;
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    gap: 4px 12px;
    font-size: var(--fs-14);
    color: var(--text-normal);
  }
  .n {
    color: var(--text-muted);
  }
  .bar {
    grid-column: 1 / -1;
    height: 4px;
    border-radius: 2px;
    background: var(--line-soft);
  }
  .bar span {
    display: block;
    height: 100%;
    border-radius: 2px;
    background: var(--interactive-normal);
  }
  .wait {
    display: flex;
    justify-content: center;
    padding: 24px;
  }
  .none {
    font-size: var(--fs-14);
    color: var(--text-muted);
  }
</style>
