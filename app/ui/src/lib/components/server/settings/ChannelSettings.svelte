<!-- Modifier un salon : vue d'ensemble, permissions, suppression. -->
<script lang="ts">
  import { core } from "../../../state/core.svelte";
  import { ui } from "../../../state/ui.svelte";
  import { Info, ShieldIcon, Trash2 } from "../../../icons";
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
      title: `${channel?.kind === "voice" ? "" : "# "}${channel?.name ?? ""}`,
      items: [
        { id: "overview" as const, label: "Vue d'ensemble", icon: Info },
        ...(server && core.can(server.id, "MANAGE_ROLES") ? [{ id: "permissions" as const, label: "Permissions", icon: ShieldIcon }] : []),
      ],
    },
    { items: [{ label: "Supprimer le salon", icon: Trash2, danger: true, action: remove }] },
  ]);
</script>

{#if channel && server}
  <FullSettings label="Paramètres du salon {channel.name}" {groups} bind:page {onclose}>
    {#if page === "overview"}
      <ChannelOverview {channel} />
    {:else}
      <ChannelPermissions {server} {channel} />
    {/if}
  </FullSettings>
{/if}
