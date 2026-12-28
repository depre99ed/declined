<!-- Accueil : « Messages », la recherche, les demandes, l'ajout d'amis, les amis en vocal, puis les conversations. -->
<script lang="ts">
  import { core } from "../../state/core.svelte";
  import { nav } from "../../state/nav.svelte";
  import { ui } from "../../state/ui.svelte";
  import { isPhone } from "../../util/platform";
  import { update } from "../../state/update.svelte";
  import { closeHidden } from "../../privacy/actions";
  import { BellOff, Download, EyeOff, Mail, Plus, Search, UserPlus } from "../../icons";
  import QuickSwitcher from "../home/QuickSwitcher.svelte";
  import EmptyState from "../ui/EmptyState.svelte";
  import NumberBadge from "../ui/NumberBadge.svelte";
  import DmRow from "./DmRow.svelte";
  import NewMessage from "./NewMessage.svelte";
  import VoiceNow from "./VoiceNow.svelte";
  import Elsewhere from "../call/Elsewhere.svelte";

  const route = $derived(nav.route);
  // Notifications refusées : des messages et des appels se perdraient en silence.
  let deaf = $state(false);
  $effect(() => {
    if (!isPhone) return;
    const read = () => !document.hidden && void core.backend.phoneState().then((s) => (deaf = s?.notifications === false)).catch(() => {});
    read();
    document.addEventListener("visibilitychange", read);
    return () => document.removeEventListener("visibilitychange", read);
  });
  const dms = $derived(core.dms.filter((d) => !d.isRequest).sort((a, b) => (b.lastMessageAt ?? 0) - (a.lastMessageAt ?? 0)));
  const requests = $derived(core.dms.filter((d) => d.isRequest).length);
  const pendingIn = $derived(Object.values(core.users).filter((u) => u.relationship === "pending_in").length);
</script>

<h1>Messages</h1>
<div class="tools">
  <button type="button" class="t sq" aria-label="Rechercher" onclick={() => ui.openModal(QuickSwitcher, {})}><Search size={20} /></button>
  <button type="button" class="t sq" aria-label="Demandes de message{requests ? `, ${requests}` : ''}" onclick={() => nav.go({ view: "requests" })}>
    <Mail size={20} />{#if requests}<span class="b"><NumberBadge count={requests} ring /></span>{/if}
  </button>
  <button
    type="button"
    class="t wide"
    onclick={() => {
      nav.friendsTab = pendingIn ? "pending" : "add";
      nav.go({ view: "friends" });
    }}
  >
    <UserPlus size={20} /><span class="ellipsis">{pendingIn ? "Demandes" : "Ajouter des amis"}</span>{#if pendingIn}<NumberBadge count={pendingIn} />{/if}
  </button>
  <button type="button" class="t sq plus" aria-label="Nouveau message" onclick={() => ui.openModal(NewMessage, {})}><Plus size={20} /></button>
</div>
<div class="list scroll">
  <Elsewhere />
  <VoiceNow />
  {#if deaf && core.settings?.closeToTray}
    <div class="hid"><BellOff size={16} /><span class="ellipsis">Notifications coupées</span><button type="button" onclick={() => void core.backend.phoneAsk({ what: "notifications" }).then((ok) => (deaf = !ok))}>Autoriser</button></div>
  {/if}
  {#if update.available}
    <div class="hid"><Download size={16} /><span class="ellipsis">Version {update.available} disponible</span><button type="button" onclick={() => (update.open = true)}>Mettre à jour</button></div>
  {/if}
  {#if core.protection?.hiddenOpen}
    <div class="hid"><EyeOff size={16} /><span class="ellipsis">Conversations cachées</span><button type="button" onclick={closeHidden}>Refermer</button></div>
  {/if}
  <ul>
    {#each dms as d (d.id)}
      <DmRow dm={d} selected={route.view === "dm" && route.dmId === d.id} />
    {:else}
      <li><EmptyState icon={UserPlus} title="Aucune conversation" text="Ajoute quelqu'un avec un code d'invitation : tes conversations privées apparaîtront ici." /></li>
    {/each}
  </ul>
</div>

<style>
  h1 {
    flex: none;
    margin: 16px 16px 8px;
    font-size: var(--fs-20);
    font-weight: 500;
    line-height: calc(24px * var(--font-scale));
    color: var(--text-normal);
  }
  .tools {
    flex: none;
    display: flex;
    gap: 12px;
    padding: 0 16px;
  }
  .t {
    position: relative;
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
    height: 32px;
    border-radius: var(--r-8);
    border: 1px solid #27272a;
    background: var(--bg-selected);
    font-size: var(--fs-14);
    font-weight: 500;
    color: var(--text-normal);
  }
  /* Dessin de 32 px, zone touchée de 44 px. */
  .t::after {
    content: "";
    position: absolute;
    inset: -7px -6px;
  }
  .t:active {
    background: var(--bg-tab-selected);
  }
  .sq {
    flex: none;
    width: 32px;
  }
  .wide {
    flex: 1;
    min-width: 0;
    padding: 0 8px;
  }
  .plus {
    border-color: var(--accent);
    background: var(--accent);
    color: var(--white);
  }
  .plus:active {
    background: var(--accent-active);
  }
  .b {
    position: absolute;
    top: -6px;
    right: -6px;
  }
  .list {
    flex: 1;
    min-height: 0;
    padding: 10px 8px calc(80px + var(--safe-b));
  }
  .hid {
    display: flex;
    align-items: center;
    gap: 8px;
    min-height: 44px;
    padding: 0 8px;
    font-size: var(--fs-14);
    color: var(--text-muted);
  }
  .hid button {
    flex: none;
    margin-left: auto;
    min-height: 44px;
    font-weight: 500;
    color: var(--link);
  }
  /* Écran étroit : le libellé entier plutôt que son icône. */
  @media (max-width: 379px) {
    .tools {
      gap: 8px;
    }
    .wide {
      padding: 0 4px;
    }
    .wide :global(svg) {
      display: none;
    }
  }
</style>
