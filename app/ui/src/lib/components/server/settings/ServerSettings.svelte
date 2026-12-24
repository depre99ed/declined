<!-- Paramètres du serveur, plein écran (captures 24 à 30). Chaque page n'apparaît que si le rôle la permet. -->
<script module lang="ts">
  export type ServerPageId = "profile" | "emojis" | "stickers" | "sounds" | "members" | "roles" | "invites" | "security" | "audit" | "bans";
</script>

<script lang="ts">
  import type { Permission } from "../../../api/types";
  import { core } from "../../../state/core.svelte";
  import { ui } from "../../../state/ui.svelte";
  import { House, Smile, Drum, Users, Tag, Ticket, ShieldIcon, FileText, Ban, Trash2, Sticker } from "../../../icons";
  import FullSettings from "../../ui/FullSettings.svelte";
  import ServerProfilePage from "./ServerProfilePage.svelte";
  import EmojiPage from "./EmojiPage.svelte";
  import StickersPage from "./StickersPage.svelte";
  import SoundsPage from "./SoundsPage.svelte";
  import MembersPage from "./MembersPage.svelte";
  import RolesPage from "./RolesPage.svelte";
  import InvitesPage from "./InvitesPage.svelte";
  import ServerSecurityPage from "./ServerSecurityPage.svelte";
  import AuditPage from "./AuditPage.svelte";
  import BansPage from "./BansPage.svelte";
  import DeleteServerModal from "../DeleteServerModal.svelte";

  let { serverId, page: initial, onclose }: { serverId: string; page?: ServerPageId; onclose: () => void } = $props();
  const server = $derived(core.server(serverId));
  const can = (p: Permission) => core.can(serverId, p);
  let roleId = $state<string | null>(null);

  const groups = $derived.by(() => {
    if (!server) return [];
    const manage = can("MANAGE_SERVER");
    return [
      { title: server.name, items: manage ? [{ id: "profile" as const, label: "Profil du serveur", icon: House }] : [] },
      { title: "Expression", items: can("MANAGE_EXPRESSIONS") ? [{ id: "emojis" as const, label: "Émojis", icon: Smile }, { id: "stickers" as const, label: "Autocollants", icon: Sticker }, { id: "sounds" as const, label: "Table de sons", icon: Drum }] : [] },
      {
        title: "Personnes",
        items: [
          { id: "members" as const, label: "Membres", icon: Users },
          ...(can("MANAGE_ROLES") ? [{ id: "roles" as const, label: "Rôles", icon: Tag }] : []),
          ...(manage ? [{ id: "invites" as const, label: "Invitations", icon: Ticket }] : []),
        ],
      },
      { title: "Modération", items: [...(manage ? [{ id: "security" as const, label: "Sécurité", icon: ShieldIcon }] : []), ...(can("VIEW_AUDIT_LOG") ? [{ id: "audit" as const, label: "Journal des actions", icon: FileText }] : []), ...(can("BAN_MEMBERS") ? [{ id: "bans" as const, label: "Bannissements", icon: Ban }] : [])] },
      { items: core.isMe(server.ownerId) ? [{ label: "Supprimer le serveur", icon: Trash2, danger: true, action: () => void ui.openModal(DeleteServerModal, { serverId }) }] : [] },
    ].filter((g) => g.items.length);
  });
  // svelte-ignore state_referenced_locally
  let page = $state<ServerPageId>(initial ?? (can("MANAGE_SERVER") ? "profile" : "members"));

  // Serveur supprimé ou quitté pendant que la page est ouverte.
  $effect(() => {
    if (!server) onclose();
  });
  $effect(() => {
    if (page !== "roles") roleId = null;
  });
</script>

{#if server}
  <FullSettings label="Paramètres du serveur" {groups} bind:page wide={page === "profile" || page === "members"} bare={page === "roles" && !!roleId} {onclose}>
    {#if page === "profile"}
      <ServerProfilePage {server} />
    {:else if page === "emojis"}
      <EmojiPage {server} />
    {:else if page === "stickers"}
      <StickersPage {server} />
    {:else if page === "sounds"}
      <SoundsPage {server} />
    {:else if page === "members"}
      <MembersPage {server} />
    {:else if page === "roles"}
      <RolesPage {server} bind:roleId />
    {:else if page === "invites"}
      <InvitesPage {server} />
    {:else if page === "security"}
      <ServerSecurityPage {server} />
    {:else if page === "audit"}
      <AuditPage {server} />
    {:else if page === "bans"}
      <BansPage {server} />
    {/if}
  </FullSettings>
{/if}
