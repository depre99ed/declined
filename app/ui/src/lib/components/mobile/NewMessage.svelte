<!-- « Nouveau message » : une conversation, un groupe, ou des amis à ajouter à un groupe. -->
<script lang="ts">
  import { core, errorText } from "../../state/core.svelte";
  import { nav } from "../../state/nav.svelte";
  import { ui } from "../../state/ui.svelte";
  import { avatarOf } from "../../util/avatar";
  import { ChevronRight, UserPlus, UsersRound, X } from "../../icons";
  import StyledName from "../../decor/StyledName.svelte";
  import Avatar from "../ui/Avatar.svelte";
  import EmptyState from "../ui/EmptyState.svelte";
  import Page from "./Page.svelte";
  import SearchField from "./SearchField.svelte";

  const MAX = 19;
  let { addTo, withIds = [], onclose }: { addTo?: string; /** Déjà dans la conversation d'où l'on part : elles seront du groupe. */ withIds?: string[]; onclose: () => void } = $props();
  // svelte-ignore state_referenced_locally
  let group = $state(!!addTo || withIds.length > 0);
  const fixed = $derived(!!addTo || withIds.length > 0);
  const existing = $derived(addTo ? (core.dm(addTo)?.memberIds ?? []) : withIds);
  let query = $state("");
  let picked = $state<string[]>([]);
  let busy = $state(false);
  const friends = $derived(core.friends().filter((u) => !existing.includes(u.userId)).sort((a, b) => a.displayName.localeCompare(b.displayName, "fr")));
  const shown = $derived(friends.filter((u) => !query || (u.displayName + " " + u.username).toLowerCase().includes(query.trim().toLowerCase())));
  const left = $derived(MAX - existing.length - picked.length);

  function toggle(id: string) {
    if (picked.includes(id)) picked = picked.filter((x) => x !== id);
    else if (left > 0) picked = [...picked, id];
    else ui.toast("info", "Ce groupe est complet.");
  }
  async function open(id: string) {
    if (group) return toggle(id);
    onclose();
    await nav.openDmWith(id);
  }
  async function create() {
    if (!picked.length) return;
    busy = true;
    try {
      if (addTo) await core.backend.addToGroupDm({ dmId: addTo, userIds: picked });
      else {
        const dm = await core.backend.createGroupDm({ userIds: [...withIds, ...picked] });
        if (!core.dm(dm.id)) core.dms.unshift(dm);
        ui.reset();
        nav.openDm(dm.id);
      }
      onclose();
    } catch (e) {
      ui.toast("error", errorText(e));
    } finally {
      busy = false;
    }
  }
  const title = $derived(addTo ? "Ajouter au groupe" : group ? "Nouveau groupe" : "Nouveau message");
</script>

{#snippet action()}
  {#if group}<button type="button" disabled={!picked.length || busy} onclick={create}>{addTo ? "Ajouter" : "Créer"}</button>{/if}
{/snippet}

<Page {title} subtitle={group ? (left > 0 ? `Encore ${left} place${left > 1 ? "s" : ""}` : "Ce groupe est complet") : undefined} panel line={false} icon="close" up {onclose} onback={() => (group && !fixed ? ((group = false), (picked = [])) : onclose())} {action}>
  <div class="top">
    <SearchField bind:value={query} placeholder="Rechercher un ami" />
  </div>
  {#if picked.length}
    <div class="chips">
      {#each picked as id (id)}<button type="button" aria-label="Retirer {core.displayName(id)}" onclick={() => toggle(id)}>{core.displayName(id)}<X size={14} /></button>{/each}
    </div>
  {/if}
  <div class="body scroll">
    {#if !group && !query}
      <div class="m-group">
        <button type="button" class="m-row" onclick={() => (group = true)}><UsersRound size={24} />Nouveau groupe<span class="chev"><ChevronRight size={24} /></span></button>
        <button
          type="button"
          class="m-row"
          onclick={() => {
            onclose();
            nav.friendsTab = "add";
            nav.go({ view: "friends" });
          }}><UserPlus size={24} />Ajouter un ami<span class="chev"><ChevronRight size={24} /></span></button
        >
      </div>
    {/if}
    {#if shown.length}
      <h3 class="m-title">Amis — {shown.length}</h3>
      <div class="m-group">
        {#each shown as u (u.userId)}
          <button type="button" class="m-row p" aria-pressed={group ? picked.includes(u.userId) : undefined} onclick={() => open(u.userId)}>
            <Avatar src={avatarOf(u)} decor={u.style} size={32} status={u.status} alt="" />
            <span class="n"><span class="ellipsis"><StyledName name={u.displayName} decor={u.style} /></span><span class="u ellipsis">{u.username}</span></span>
            {#if group}<span class={["dot", { on: picked.includes(u.userId) }]}></span>{/if}
          </button>
        {/each}
      </div>
    {:else}
      <EmptyState icon={UsersRound} text={friends.length ? "Aucun ami ne correspond." : "Tu n'as pas encore d'amis à qui écrire."} />
    {/if}
  </div>
</Page>

<style>
  .top {
    flex: none;
    display: flex;
    padding: 4px 16px 0;
  }
  .chips {
    flex: none;
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    max-height: 120px;
    overflow-y: auto;
    padding: 12px 16px 0;
  }
  .chips button {
    display: flex;
    align-items: center;
    gap: 6px;
    height: 32px;
    padding: 0 10px 0 12px;
    border-radius: 16px;
    background: var(--m-tile);
    font-size: var(--fs-14);
    font-weight: 500;
  }
  .body {
    flex: 1;
    min-height: 0;
    padding: 16px 16px calc(24px + var(--safe-b));
  }
  .m-title:first-child {
    padding-top: 0;
  }
  .p {
    gap: 12px;
    padding: 8px 12px;
  }
  .n {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
  }
  .u {
    font-size: var(--fs-12);
    font-weight: 400;
    line-height: calc(16px * var(--font-scale));
    color: var(--interactive-normal);
  }
  .dot {
    flex: none;
    width: 24px;
    height: 24px;
    border: 1px solid #65656a;
    border-radius: 50%;
  }
  .dot.on {
    border: 8px solid var(--accent);
    background: var(--white);
  }
</style>
