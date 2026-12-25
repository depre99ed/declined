<!-- Amis sur téléphone : ajouter (code collé, scanné ou donné), et la liste par onglets. -->
<script lang="ts">
  import type { User } from "../../api/types";
  import { core } from "../../state/core.svelte";
  import { nav, type FriendsTab } from "../../state/nav.svelte";
  import { ui } from "../../state/ui.svelte";
  import { goBack } from "../../state/viewport.svelte";
  import { call } from "../../call/call.svelte";
  import { userMenuItems } from "../../menus";
  import { avatarOf } from "../../util/avatar";
  import { statusLabel } from "../../util/status";
  import { AtSign, Camera, Check, ChevronRight, KeyRound, MessageCircle, Phone, UserPlus, UserX, Users, X } from "../../icons";
  import StyledName from "../../decor/StyledName.svelte";
  import Avatar from "../ui/Avatar.svelte";
  import Button from "../ui/Button.svelte";
  import EmptyState from "../ui/EmptyState.svelte";
  import EmojiGlyph from "../chat/EmojiGlyph.svelte";
  import TextInput from "../ui/TextInput.svelte";
  import FriendInviteModal from "../verify/FriendInviteModal.svelte";
  import VerifyModal from "../verify/VerifyModal.svelte";
  import SecurityBadges from "../user/SecurityBadges.svelte";
  import UserTag from "../user/UserTag.svelte";
  import PageBar from "./PageBar.svelte";
  import QrScanner from "./QrScanner.svelte";
  import SearchField from "./SearchField.svelte";
  import TabStrip from "./TabStrip.svelte";

  type Tab = Exclude<FriendsTab, "add">;
  let query = $state("");
  let code = $state("");
  let error = $state<string | null>(null);
  let field = $state<HTMLInputElement>();
  const adding = $derived(nav.friendsTab === "add");
  const all = $derived(Object.values(core.users).sort((a, b) => a.displayName.localeCompare(b.displayName, "fr")));
  const incoming = $derived(all.filter((u) => u.relationship === "pending_in"));
  const match = (u: User) => !query || (u.displayName + " " + u.username).toLowerCase().includes(query.trim().toLowerCase());
  const is = (r: User["relationship"]) => all.filter((u) => u.relationship === r && match(u));
  const sections = $derived.by(() => {
    if (nav.friendsTab === "online") return [{ title: "En ligne", users: is("friend").filter((u) => u.status !== "offline") }];
    if (nav.friendsTab === "all") return [{ title: "Tous les amis", users: is("friend") }];
    if (nav.friendsTab === "pending") return [{ title: "Demandes reçues", users: is("pending_in") }, { title: "Demandes envoyées", users: is("pending_out") }];
    return [{ title: "Bloqués", users: is("blocked") }];
  });
  const shown = $derived(sections.filter((s) => s.users.length));
  const NONE: Record<Tab, string> = { online: "Aucun ami en ligne pour le moment.", all: "Tu n'as pas encore d'amis. Ajoute quelqu'un avec un code d'invitation.", pending: "Il n'y a aucune demande d'ami en attente.", blocked: "Tu n'as bloqué personne." };

  const looksRight = (c: string) => /^dcl1[a-z0-9]{12,}$/i.test(c.replace(/[\s-]/g, ""));
  function send(c = code) {
    if (!looksRight(c)) return void (error = "Ce code ne ressemble pas à un code d'invitation Declined : il commence par dcl1. Vérifie que tu l'as copié en entier.");
    error = null;
    ui.openModal(VerifyModal, { mode: "send", code: c.trim(), ondone: () => (code = "") });
  }
  function scan() {
    const id = ui.openModal(QrScanner, {
      title: "Scanner un code d'ami",
      onread: (text: string) => {
        if (!looksRight(text)) return "Ce n'est pas un code d'invitation Declined.";
        ui.closeModal(id);
        code = text;
        send(text);
      },
    });
  }
  async function ring(u: User) {
    const dm = await core.backend.openDm({ userId: u.userId });
    if (!core.dm(dm.id)) core.dms.unshift(dm);
    call.startDm(dm.id, false);
  }
</script>

{#snippet plus()}<button type="button" aria-label="Ajouter des amis" onclick={() => (nav.friendsTab = "add")}><UserPlus size={22} /></button>{/snippet}

<div class="pg">
  <PageBar title={adding ? "Ajouter des amis" : "Amis"} line={false} onback={() => goBack()} action={adding ? undefined : plus} />
  {#if adding}
    <div class="body scroll">
      <div class="tiles">
        <button type="button" onclick={() => ui.openModal(FriendInviteModal, {})}><span><KeyRound size={24} /></span>Donner mon code</button>
        <button type="button" onclick={scan}><span><Camera size={24} /></span>Scanner un code</button>
        <button type="button" onclick={() => (nav.friendsTab = "all")}><span><Users size={24} /></span>Mes amis</button>
      </div>
      {#if incoming.length}
        <div class="m-group"><button type="button" class="m-row" onclick={() => (nav.friendsTab = "pending")}><UserPlus size={24} />{incoming.length} demande{incoming.length > 1 ? "s" : ""} d'ami reçue{incoming.length > 1 ? "s" : ""}<span class="chev"><ChevronRight size={24} /></span></button></div>
      {/if}
      <form
        onsubmit={(e) => {
          e.preventDefault();
          send();
        }}
      >
        <TextInput label="Ajouter avec un code d'invitation" icon={AtSign} bind:value={code} bind:inputEl={field} placeholder="dcl1…" {error} oninput={() => (error = null)} autocomplete="off" autocapitalize="off" spellcheck="false" />
        <Button type="submit" full size="lg" disabled={!code.trim()}>Envoyer une demande d'ami</Button>
      </form>
      <p>Colle le code que ton ami t'a transmis. Vous comparerez ensuite des mots de vérification, puis il acceptera ta demande. Le code ne dit pas qui il est : seulement par où le joindre.</p>
    </div>
  {:else}
    <div class="find"><SearchField bind:value={query} placeholder="Rechercher" /></div>
    <TabStrip
      label="Amis"
      bind:value={nav.friendsTab}
      tabs={[
        { value: "online", label: "En ligne" },
        { value: "all", label: "Tous" },
        { value: "pending", label: "En attente", badge: incoming.length || undefined },
        { value: "blocked", label: "Bloqués" },
      ]}
    />
    <div class="body scroll">
      {#each shown as s (s.title)}
        <h2 class="m-title">{s.title} — {s.users.length}</h2>
        <div class="m-group">
          {#each s.users as u (u.userId)}
            {@const friend = u.relationship === "friend"}
            <div class="m-row">
              <button type="button" class="who" onclick={(e) => ui.openProfile(u.userId, e.currentTarget)} oncontextmenu={(e) => ui.openContextMenu(e, userMenuItems(u.userId), `Menu de ${u.displayName}`, { title: u.displayName, image: avatarOf(u), round: true })}>
                <Avatar src={avatarOf(u)} decor={u.style} size={32} status={friend ? u.status : null} alt="" />
                <span class="t">
                  <span class="n"><span class="ellipsis"><StyledName name={u.displayName} decor={u.style} /></span><SecurityBadges user={u} size={14} /></span>
                  <span class="u">{#if friend}{#if u.customStatus?.emoji}<EmojiGlyph emoji={u.customStatus.emoji} size={14} />{/if}<span class="ellipsis">{u.customStatus?.text ?? statusLabel(u.status)}</span>{:else}<UserTag username={u.username} tag={u.tag} />{/if}</span>
                </span>
              </button>
              {#if friend}
                <button type="button" class="ic" aria-label="Appeler {u.displayName}" onclick={() => ring(u)}><Phone size={20} /></button>
                <button type="button" class="ic" aria-label="Écrire à {u.displayName}" onclick={() => nav.openDmWith(u.userId)}><MessageCircle size={20} /></button>
              {:else if u.relationship === "pending_in"}
                <button type="button" class="ic ok" aria-label="Accepter {u.displayName}" onclick={() => ui.openModal(VerifyModal, { mode: "accept", userId: u.userId })}><Check size={20} /></button>
                <button type="button" class="ic" aria-label="Refuser {u.displayName}" onclick={() => core.backend.declineFriendRequest({ userId: u.userId })}><X size={20} /></button>
              {:else if u.relationship === "pending_out"}
                <button type="button" class="ic" aria-label="Annuler la demande à {u.displayName}" onclick={() => core.backend.cancelFriendRequest({ userId: u.userId })}><X size={20} /></button>
              {:else}
                <button type="button" class="ic" aria-label="Débloquer {u.displayName}" onclick={() => core.backend.unblockUser({ userId: u.userId })}><UserX size={20} /></button>
              {/if}
            </div>
          {/each}
        </div>
      {:else}
        <EmptyState icon={Users} text={query ? "Aucun résultat pour cette recherche." : NONE[nav.friendsTab as Tab]} />
      {/each}
    </div>
  {/if}
</div>

<style>
  .pg {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }
  .pg :global(.act button) {
    color: var(--interactive-normal);
  }
  .find {
    flex: none;
    display: flex;
    padding: 0 16px;
  }
  .body {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    padding: 0 16px calc(24px + var(--safe-b));
  }
  .body > :global(*) {
    flex-shrink: 0;
  }
  .tiles {
    display: flex;
    justify-content: space-around;
    padding: 18px 0 28px;
  }
  .tiles button {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
    font-size: var(--fs-12);
    line-height: calc(16px * var(--font-scale));
    color: var(--interactive-normal);
  }
  .tiles span {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 48px;
    height: 48px;
    border: 1px solid var(--m-tile-line);
    border-radius: 16px;
    background: var(--m-tile);
    color: var(--text-normal);
  }
  .tiles button:active span {
    background: var(--m-press);
  }
  form {
    display: flex;
    flex-direction: column;
    gap: 12px;
    margin-top: 16px;
  }
  form :global(.btn) {
    height: 48px;
    border-radius: var(--m-r);
  }
  p {
    margin-top: 16px;
    font-size: var(--fs-14);
    line-height: calc(18px * var(--font-scale));
    color: var(--interactive-normal);
  }
  .m-row {
    gap: 0;
    padding: 0 4px 0 0;
  }
  .m-group > button.m-row {
    gap: 16px;
    padding: 8px 16px;
  }
  .who {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 12px;
    min-height: 56px;
    padding-left: 12px;
    text-align: left;
  }
  .t {
    min-width: 0;
    display: flex;
    flex-direction: column;
  }
  .n,
  .u {
    display: flex;
    align-items: center;
    gap: 4px;
    min-width: 0;
  }
  .n {
    font-weight: 500;
  }
  .u {
    font-size: var(--fs-12);
    line-height: calc(16px * var(--font-scale));
    color: var(--interactive-normal);
  }
  .ic {
    flex: none;
    display: flex;
    align-items: center;
    justify-content: center;
    width: 44px;
    height: 48px;
    color: var(--interactive-normal);
  }
  .ok {
    color: var(--status-online);
  }
</style>
