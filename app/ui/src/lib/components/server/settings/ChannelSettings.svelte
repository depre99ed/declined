<!-- Modifier un salon : vue d'ensemble, permissions, suppression. -->
<script lang="ts">
  import { core } from "../../../state/core.svelte";
  import { ui } from "../../../state/ui.svelte";
  import { Info, Pin, ShieldIcon, Trash2, UserPlus } from "../../../icons";
  import { vp } from "../../../state/viewport.svelte";
  import ChannelDetails from "../../mobile/ChannelDetails.svelte";
  import ServerInviteModal from "../ServerInviteModal.svelte";
  import FullSettings from "../../ui/FullSettings.svelte";
  import ConfirmModal from "../../ui/ConfirmModal.svelte";
  import ChannelOverview from "./ChannelOverview.svelte";
  import ChannelPermissions from "./ChannelPermissions.svelte";
  let { channelId, onclose }: { channelId: string; onclose: () => void } = $props();
  const channel = $derived(core.channel(channelId));
  const server = $derived(core.serverOfChannel(channelId));
  let page = $state<"overview" | "permissions">("overview");
  $effect(() => {
    if (!channel || !server) onclose();
  });
  const remove = () =>
    void ui.openModal(ConfirmModal, {
      title: "Supprimer le salon",
      text: `Supprimer ${channel?.kind === "voice" ? "" : "#"}${channel?.name} et tous ses messages ? Cette action est irréversible.`,
      confirm: "Supprimer le salon",
      danger: true,
      onconfirm: () => core.backend.deleteChannel({ channelId }),
    });
  const groups = $derived([
    {
      title: vp.mobile ? undefined : `${channel?.kind === "voice" ? "" : "# "}${channel?.name ?? ""}`,
      items: [
        { id: "overview" as const, label: "Vue d'ensemble", icon: Info },
        ...(server && core.can(server.id, "MANAGE_ROLES") ? [{ id: "permissions" as const, label: "Permissions", icon: ShieldIcon }] : []),
      ],
    },
    ...(vp.mobile && channel && server
      ? [
          {
            items: [
              ...(channel.kind === "text" && !channel.forum ? [{ label: "Messages épinglés", icon: Pin, action: () => void ui.openModal(ChannelDetails, { channelId, tab: "pins" }) }] : []),
              ...(core.can(server.id, "CREATE_INVITE") ? [{ label: "Inviter dans le salon", icon: UserPlus, action: () => void ui.openModal(ServerInviteModal, { server, channelId }) }] : []),
            ],
          },
        ]
      : []),
    { items: [{ label: "Supprimer le salon", icon: Trash2, danger: true, action: remove }] },
  ]);
</script>

{#if channel && server}
  <FullSettings label={vp.mobile ? "Paramètres du salon" : `Paramètres du salon ${channel.name}`} {groups} bind:page root="overview" {onclose}>
    {#if page === "overview"}
      <ChannelOverview {channel} />
    {:else}
      <ChannelPermissions {server} {channel} />
    {/if}
  </FullSettings>
{/if}
