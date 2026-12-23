<!-- « Sélectionner des amis » : créer un MP ou un MP de groupe (ou ajouter à un groupe existant). -->
<script lang="ts">
  import { avatarOf } from "../../util/avatar";
  import { core, errorText } from "../../state/core.svelte";
  import { nav } from "../../state/nav.svelte";
  import { ui } from "../../state/ui.svelte";
  import { X, Users } from "../../icons";
  import Avatar from "../ui/Avatar.svelte";
  import Checkbox from "../ui/Checkbox.svelte";
  import Button from "../ui/Button.svelte";
  import EmptyState from "../ui/EmptyState.svelte";

  const MAX = 19;
  let { onclose, addTo, withIds = [] }: { onclose: () => void; addTo?: string; /** Déjà dans la conversation d'où l'on part : elles seront du groupe. */ withIds?: string[] } = $props();
  const existing = $derived(addTo ? (core.dm(addTo)?.memberIds ?? []) : withIds);
  let query = $state("");
  let picked = $state<string[]>([]);
  let busy = $state(false);
  const friends = $derived(core.friends().filter((u) => !existing.includes(u.userId)));
  const shown = $derived(friends.filter((u) => !query || (u.displayName + " " + u.username).toLowerCase().includes(query.toLowerCase())));
  const left = $derived(MAX - existing.length - picked.length);

  function toggle(id: string) {
    if (picked.includes(id)) picked = picked.filter((x) => x !== id);
    else if (left > 0) picked = [...picked, id];
  }

  async function create() {
    if (!picked.length) return;
    busy = true;
    try {
      if (addTo) {
        await core.backend.addToGroupDm({ dmId: addTo, userIds: picked });
      } else {
        const dm = await core.backend.createGroupDm({ userIds: [...withIds, ...picked] });
        if (!core.dm(dm.id)) core.dms.unshift(dm);
        nav.openDm(dm.id);
      }
      onclose();
    } catch (e) {
      ui.toast("error", errorText(e));
    } finally {
      busy = false;
    }
  }
</script>

<div class="pop">
  <header>
    <h2>Sélectionner des amis</h2>
    <p>{left > 0 ? `Tu peux ajouter ${left} ami${left > 1 ? "s" : ""} de plus.` : "Ce groupe est complet."}</p>
    <div class="search">
      {#each picked as id (id)}
        <button class="chip" type="button" onclick={() => toggle(id)} aria-label="Retirer {core.displayName(id)}">{core.displayName(id)} <X size={12} /></button>
      {/each}
      <!-- svelte-ignore a11y_autofocus -->
      <input bind:value={query} placeholder={picked.length ? "" : "Saisis le nom d'utilisateur d'un(e) ami(e)"} aria-label="Rechercher un ami" autofocus
        onkeydown={(e) => {
          if (e.key === "Backspace" && !query && picked.length) picked = picked.slice(0, -1);
          if (e.key === "Enter" && shown[0]) toggle(shown[0].userId);
        }} />
    </div>
  </header>
  <ul class="list scroll">
    {#each shown as u (u.userId)}
      <li>
        <button class="row" type="button" onclick={() => toggle(u.userId)}>
          <Avatar src={avatarOf(u)} decor={u.style} size={32} status={u.status} />
          <span class="n">{u.displayName}</span>
          <span class="u">{u.username}</span>
          <span class="cb"><Checkbox checked={picked.includes(u.userId)} /></span>
        </button>
      </li>
    {:else}
      <li><EmptyState icon={Users} text={friends.length ? "Aucun ami ne correspond." : "Tu n'as pas encore d'amis à ajouter."} /></li>
    {/each}
  </ul>
  <footer>
    <Button full disabled={!picked.length} loading={busy} onclick={create}>{addTo ? "Ajouter au groupe" : "Créer un MP"}</Button>
  </footer>
</div>

<style>
  .pop {
    width: 440px;
    background: var(--bg-elevated);
    border: 1px solid var(--line-menu);
    border-radius: var(--r-8);
    box-shadow: var(--shadow-high);
    display: flex;
    flex-direction: column;
  }
  header {
    padding: 16px 16px 8px;
  }
  h2 {
    font-size: var(--fs-20);
    font-weight: 600;
    color: var(--text-strong);
  }
  p {
    font-size: var(--fs-12);
    color: var(--text-muted);
    margin: 4px 0 16px;
  }
  .search {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
    align-items: center;
    min-height: 40px;
    padding: 4px 8px;
    border-radius: var(--r-8);
    border: 1px solid var(--line-field);
    background: var(--bg-input-alt);
  }
  .search:focus-within {
    border-color: var(--accent);
  }
  .chip {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    height: 24px;
    padding: 0 8px;
    border-radius: var(--r-4);
    background: var(--bg-tab-selected);
    font-size: var(--fs-14);
  }
  input {
    flex: 1;
    min-width: 120px;
    background: none;
    border: 0;
    outline: none;
    font-size: var(--fs-14);
    height: 30px;
  }
  input::placeholder {
    color: var(--text-placeholder);
  }
  .list {
    max-height: 280px;
    padding: 0 8px;
  }
  .row {
    display: flex;
    align-items: center;
    gap: 12px;
    width: 100%;
    height: 44px;
    padding: 0 8px;
    border-radius: var(--r-8);
    text-align: left;
  }
  .row:hover {
    background: var(--bg-menu-hover);
  }
  .n {
    font-size: var(--fs-16);
    font-weight: 500;
    color: var(--text-normal);
  }
  .u {
    flex: 1;
    font-size: var(--fs-14);
    color: var(--text-muted);
  }
  .cb {
    pointer-events: none;
  }
  footer {
    padding: 16px;
    border-top: 1px solid var(--line-menu);
  }
</style>
