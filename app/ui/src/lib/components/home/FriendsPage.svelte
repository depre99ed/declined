<!-- Page Amis : onglets En ligne / Tous / En attente / Bloqués / Ajouter + colonne « En ligne ». -->
<script lang="ts">
  import { core } from "../../state/core.svelte";
  import { nav, type FriendsTab } from "../../state/nav.svelte";
  import { ui } from "../../state/ui.svelte";
  import { tooltip } from "../../actions/tooltip";
  import { Users, MessageSquarePlus, Search, X, UserX, UserPlus, Clock } from "../../icons";
  import Tabs from "../ui/Tabs.svelte";
  import Popout from "../ui/Popout.svelte";
  import EmptyState from "../ui/EmptyState.svelte";
  import FriendRow from "./FriendRow.svelte";
  import AddFriend from "./AddFriend.svelte";
  import CreateGroupPopout from "./CreateGroupPopout.svelte";

  let query = $state("");
  let groupBtn = $state<HTMLButtonElement>();
  const all = $derived(Object.values(core.users).sort((a, b) => a.displayName.localeCompare(b.displayName, "fr")));
  const incoming = $derived(all.filter((u) => u.relationship === "pending_in"));
  const match = (u: { displayName: string; username: string }) => !query || (u.displayName + " " + u.username).toLowerCase().includes(query.toLowerCase());

  const sections = $derived.by(() => {
    const tab = nav.friendsTab;
    if (tab === "online") return [{ title: "En ligne", users: all.filter((u) => u.relationship === "friend" && u.status !== "offline" && match(u)) }];
    if (tab === "all") return [{ title: "Tous les amis", users: all.filter((u) => u.relationship === "friend" && match(u)) }];
    if (tab === "pending")
      return [
        { title: "Reçue(s)", users: incoming.filter(match) },
        { title: "Envoyée(s)", users: all.filter((u) => u.relationship === "pending_out" && match(u)) },
      ].filter((s) => s.users.length);
    if (tab === "blocked") return [{ title: "Bloqué(s)", users: all.filter((u) => u.relationship === "blocked" && match(u)) }];
    return [];
  });
  const total = $derived(sections.reduce((n, s) => n + s.users.length, 0));

  const empty: Record<Exclude<FriendsTab, "add">, { icon: typeof Users; text: string }> = {
    online: { icon: Users, text: "Aucun ami en ligne pour le moment. Ils apparaîtront ici dès qu'ils se connecteront." },
    all: { icon: UserPlus, text: "Tu n'as pas encore d'amis. Ajoute quelqu'un avec un code d'invitation." },
    pending: { icon: Clock, text: "Il n'y a aucune demande d'ami en attente." },
    blocked: { icon: UserX, text: "Tu n'as bloqué personne." },
  };

  $effect(() => {
    nav.friendsTab;
    query = "";
  });
</script>

<header class="hdr">
  <div class="title"><Users size={20} /><h1>Amis</h1></div>
  <span class="dot" aria-hidden="true"></span>
  <Tabs
    label="Amis"
    bind:value={nav.friendsTab}
    tabs={[
      { value: "online", label: "En ligne" },
      { value: "all", label: "Tous" },
      { value: "pending", label: "En attente", badge: incoming.length || undefined },
      { value: "blocked", label: "Bloqués" },
      { value: "add", label: "Ajouter", primary: true },
    ]}
  />
  <span class="grow"></span>
  <button class="tool" type="button" bind:this={groupBtn} aria-label="Nouveau groupe privé" use:tooltip={{ text: "Nouveau groupe privé", side: "bottom" }} onclick={() => ui.togglePopout("newgroup")}>
    <MessageSquarePlus size={20} />
  </button>
</header>

<div class="content">
  <section class="people" aria-label="Liste d'amis">
    {#if nav.friendsTab === "add"}
      <AddFriend />
    {:else}
      <div class="search">
        <Search size={18} />
        <input bind:value={query} placeholder="Rechercher" aria-label="Rechercher" />
        {#if query}<button type="button" aria-label="Effacer la recherche" onclick={() => (query = "")}><X size={16} /></button>{/if}
      </div>
      <div class="list scroll">
        {#each sections as s (s.title)}
          <h2 class="sec">{s.title} — {s.users.length}</h2>
          <ul>
            {#each s.users as u (u.userId)}
              <FriendRow user={u} />
            {/each}
          </ul>
        {/each}
        {#if total === 0}
          {@const e = empty[nav.friendsTab as Exclude<FriendsTab, "add">]}
          <EmptyState icon={e.icon} text={query ? "Aucun résultat pour cette recherche." : e.text} />
        {/if}
      </div>
    {/if}
  </section>
</div>

{#if ui.popout === "newgroup"}
  <Popout anchor={groupBtn} side="bottom" align="end" label="Sélectionner des amis" onclose={() => (ui.popout = null)}>
    <CreateGroupPopout onclose={() => (ui.popout = null)} />
  </Popout>
{/if}

<style>
  .hdr {
    flex: none;
    height: calc(var(--header-h) + 1px);
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 0 16px 0 24px;
    border-bottom: 1px solid var(--line);
  }
  @media (max-width: 1050px) {
    .hdr {
      gap: 4px;
      padding: 0 12px 0 16px;
    }
    .hdr :global([role="tab"]) {
      padding-inline: 8px;
    }
  }
  .title {
    display: flex;
    align-items: center;
    gap: 8px;
    color: var(--interactive-normal);
  }
  h1 {
    font-size: var(--fs-16);
    font-weight: 600;
    color: var(--text-strong);
  }
  .dot {
    width: 4px;
    height: 4px;
    border-radius: 50%;
    background: var(--interactive-muted);
    margin: 0 8px 0 4px;
  }
  .grow {
    flex: 1;
  }
  .tool {
    display: flex;
    color: var(--interactive-normal);
    border-radius: var(--r-4);
  }
  .tool:hover {
    color: var(--interactive-hover);
  }
  .content {
    flex: 1;
    min-height: 0;
    display: flex;
  }
  .people {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
  }
  .search {
    flex: none;
    display: flex;
    align-items: center;
    gap: 10px;
    height: 40px;
    margin: 16px 16px 8px 24px;
    padding: 0 12px;
    border-radius: var(--r-8);
    border: 1px solid var(--line-field);
    background: var(--bg-input-alt);
    color: var(--interactive-normal);
  }
  .search:focus-within {
    border-color: var(--accent);
  }
  .search input {
    flex: 1;
    min-width: 0;
    background: none;
    border: 0;
    outline: none;
    font-size: var(--fs-16);
  }
  .search input::placeholder {
    color: var(--text-placeholder);
  }
  .search button {
    display: flex;
    color: var(--interactive-normal);
  }
  .list {
    flex: 1;
    padding: 0 16px 16px 24px;
  }
  .sec {
    margin: 16px 0 8px;
    font-size: var(--fs-14);
    font-weight: 500;
    color: var(--text-normal);
  }
</style>
