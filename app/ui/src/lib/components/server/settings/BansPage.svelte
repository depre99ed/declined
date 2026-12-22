<script lang="ts">
  import type { Ban, Server } from "../../../api/types";
  import { core, errorText } from "../../../state/core.svelte";
  import { ui } from "../../../state/ui.svelte";
  import { shortDate } from "../../../util/format";
  import { Search } from "../../../icons";
  import Avatar from "../../ui/Avatar.svelte";
  import Button from "../../ui/Button.svelte";
  import Spinner from "../../ui/Spinner.svelte";
  import TextInput from "../../ui/TextInput.svelte";
  import ConfirmModal from "../../ui/ConfirmModal.svelte";
  import UserTag from "../../user/UserTag.svelte";
  import PageHead from "./PageHead.svelte";
  let { server }: { server: Server } = $props();
  let list = $state<Ban[]>([]);
  let loading = $state(true);
  let error = $state<string | null>(null);
  let query = $state("");
  async function load() {
    error = null;
    try {
      list = await core.backend.listBans({ serverId: server.id });
    } catch (e) {
      error = errorText(e);
    } finally {
      loading = false;
    }
  }
  $effect(() => {
    void load();
  });
  const shown = $derived(list.filter((b) => `${core.displayName(b.userId)} ${core.user(b.userId)?.username}#${core.user(b.userId)?.tag}`.toLowerCase().includes(query.trim().toLowerCase())));
  const unban = (b: Ban) =>
    ui.openModal(ConfirmModal, {
      title: `Révoquer le bannissement de ${core.displayName(b.userId)}`,
      text: "Cette personne pourra revenir avec une nouvelle invitation.",
      confirm: "Révoquer",
      onconfirm: async () => {
        await core.backend.unbanMember({ serverId: server.id, userId: b.userId });
        await load();
      },
    });
</script>

<PageHead title="Bannissements" text="Un bannissement vise l'identité de la personne. Elle peut revenir en créant une nouvelle identité si quelqu'un lui donne une invitation." />
{#if loading}
  <div class="load"><Spinner /></div>
{:else if error}
  <p class="err" role="alert">{error} <Button variant="link" onclick={load}>Réessayer</Button></p>
{:else if !list.length}
  <p class="none">Personne n'est banni de ce serveur.</p>
{:else}
  <TextInput icon={Search} bind:value={query} placeholder="Rechercher un nom ou un code" aria-label="Rechercher un bannissement" />
  <ul>
    {#each shown as b (b.userId)}
      <li>
        <Avatar src={core.avatarUrl(b.userId)} size={32} alt="" />
        <div class="t">
          <div class="n ellipsis">{core.displayName(b.userId)} {#if core.user(b.userId)}<small><UserTag username={core.user(b.userId)?.username} tag={core.user(b.userId)?.tag} /></small>{/if}</div>
          <div class="r">{b.reason || "Aucune raison indiquée"}</div>
          <div class="m">Par {core.displayName(b.bannedBy, server.id)} le {shortDate(b.bannedAt)}</div>
        </div>
        <Button size="sm" variant="secondary" onclick={() => unban(b)}>Révoquer</Button>
      </li>
    {:else}
      <li class="none">Aucun résultat pour « {query} ».</li>
    {/each}
  </ul>
{/if}

<style>
  .load {
    display: flex;
    justify-content: center;
    padding: 48px;
  }
  ul {
    margin-top: 16px;
  }
  li {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 12px 0;
    border-bottom: 1px solid var(--line);
  }
  .t {
    flex: 1;
    min-width: 0;
  }
  .n {
    font-size: var(--fs-16);
    font-weight: 500;
    line-height: calc(20px * var(--font-scale));
  }
  small {
    font-size: var(--fs-14);
    font-weight: 400;
    color: var(--interactive-normal);
  }
  .r,
  .m {
    font-size: var(--fs-14);
    line-height: calc(18px * var(--font-scale));
    overflow-wrap: anywhere;
  }
  .m {
    color: var(--interactive-normal);
  }
  .none {
    font-size: var(--fs-16);
    color: var(--text-muted);
  }
  .err {
    font-size: var(--fs-14);
    color: var(--danger-text);
  }
</style>
