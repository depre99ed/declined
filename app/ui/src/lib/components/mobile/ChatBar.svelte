<!-- Haut d'une conversation sur téléphone : retour, nom (ouvre les détails), appel ou recherche. -->
<script lang="ts">
  import type { Channel, DmChannel, Server, Thread } from "../../api/types";
  import { core } from "../../state/core.svelte";
  import { nav } from "../../state/nav.svelte";
  import { ui } from "../../state/ui.svelte";
  import { goBack } from "../../state/viewport.svelte";
  import { call } from "../../call/call.svelte";
  import { avatarOf } from "../../util/avatar";
  import { ephemeralShort } from "../../util/ephemeral";
  import { statusLabel } from "../../util/status";
  import { ArrowLeft, ChevronRight, Hash, IdCard, Lock, MessagesSquare, Phone, Search, Timer, Video, Volume2 } from "../../icons";
  import StyledName from "../../decor/StyledName.svelte";
  import Avatar from "../ui/Avatar.svelte";
  import GroupIcon from "../ui/GroupIcon.svelte";
  import HomonymMark from "../user/HomonymMark.svelte";
  import SecurityBadges from "../user/SecurityBadges.svelte";
  import ChannelDetails from "./ChannelDetails.svelte";
  import SearchPage from "./SearchPage.svelte";

  let { server, dm, channel, thread }: { server?: Server; dm?: DmChannel; channel?: Channel; thread?: Thread } = $props();
  const id = $derived(thread?.id ?? dm?.id ?? channel!.id);
  const other = $derived(dm ? core.dmOther(dm) : undefined);
  const name = $derived(thread?.name ?? (dm ? core.dmTitle(dm) : (channel?.name ?? "")));
  const online = $derived(server ? server.members.filter((m) => (!thread || thread.memberIds.includes(m.userId)) && core.status(m.userId) !== "offline").length : 0);
  const mentions = $derived(core.dms.reduce((n, d) => n + (d.isRequest || d.id === id ? 0 : d.mentionCount), 0) + core.servers.reduce((n, s) => n + s.mentionCount, 0) - (channel?.mentionCount ?? 0));
  const ephemeral = $derived(dm ? dm.ephemeralSeconds : (channel?.ephemeralSeconds ?? null));
  const off = $derived(!!dm?.isRequest || !!other?.keyChanged || other?.relationship === "blocked");
  const details = () => ui.openModal(ChannelDetails, { channelId: id });
</script>

<header>
  <button type="button" class="ic" aria-label="Retour{mentions > 0 ? `, ${mentions} mentions ailleurs` : ''}" onclick={() => goBack()}>
    <ArrowLeft size={26} />
    {#if mentions > 0}<span class="n tabular">{Math.min(99, mentions)}</span>{/if}
  </button>
  <button type="button" class="who" aria-label="Détails de {name}" onclick={details}>
    {#if dm && dm.kind === "dm"}<Avatar src={avatarOf(other)} decor={other?.style} size={32} status={other?.status ?? "offline"} alt="" />{:else if dm}<GroupIcon {dm} size={32} />{/if}
    <span class="txt">
      <span class="l1">
        {#if channel && !dm}<span class="kind">{#if thread || channel.forum}<MessagesSquare size={16} />{:else if channel.kind === "voice"}<Volume2 size={16} />{:else if channel.private}<Lock size={16} />{:else}<Hash size={16} />{/if}</span>{/if}
        <span class="name ellipsis">{#if other}<StyledName {name} decor={other.style} />{:else}{name}{/if}</span>
        {#if other}<SecurityBadges user={other} size={14} /><HomonymMark user={other} size={14} />{/if}
        <span class="chev"><ChevronRight size={16} /></span>
      </span>
      <span class="l2">
        {#if dm?.asIdentity}<IdCard size={12} /><span class="ellipsis">En tant que {dm.asIdentity}</span>
        {:else if other}<span class="ellipsis">{statusLabel(other.status)}</span>
        {:else if dm}<span>{dm.memberIds.length} membres</span>
        {:else if thread}<span class="ellipsis">Fil de #{channel?.name}</span>
        {:else}<i></i><span>{online} en ligne</span>{/if}
        {#if ephemeral}<span class="eph"><Timer size={12} />{ephemeralShort(ephemeral)}</span>{/if}
      </span>
    </span>
  </button>
  {#if dm}
    <button type="button" class="ic" aria-label="Démarrer un appel vocal" disabled={off} onclick={() => call.startDm(dm.id, false)}><Phone size={20} /></button>
    <button type="button" class="ic" aria-label="Démarrer un appel vidéo" disabled={off} onclick={() => call.startDm(dm.id, true)}><Video size={20} /></button>
  {:else}
    <button type="button" class="ic last" aria-label="Rechercher" onclick={() => ui.openModal(SearchPage, { serverId: server?.id })}><Search size={20} /></button>
  {/if}
</header>

<style>
  header {
    flex: none;
    display: flex;
    align-items: center;
    height: 56px;
    padding-right: 8px;
    border-bottom: 1px solid var(--line);
  }
  .ic {
    position: relative;
    flex: none;
    display: flex;
    align-items: center;
    justify-content: center;
    width: 48px;
    height: 48px;
    color: var(--interactive-normal);
  }
  .ic:first-child {
    width: 56px;
  }
  .ic:disabled {
    opacity: 0.4;
  }
  .n {
    position: absolute;
    left: 27px;
    top: 28px;
    min-width: 16px;
    height: 16px;
    padding: 0 5px;
    border-radius: 8px;
    background: var(--danger-strong);
    color: var(--white);
    font-size: calc(12px * var(--font-scale));
    font-weight: 600;
    line-height: 16px;
    text-align: center;
  }
  .who {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 10px;
    height: 100%;
    text-align: left;
  }
  .txt {
    min-width: 0;
    display: flex;
    flex-direction: column;
  }
  .l1 {
    display: flex;
    align-items: center;
    gap: 4px;
    min-width: 0;
  }
  .kind,
  .chev {
    flex: none;
    display: flex;
    color: var(--interactive-normal);
  }
  .kind {
    color: var(--text-normal);
  }
  .name {
    font-size: calc(18px * var(--font-scale));
    font-weight: 500;
    line-height: calc(22px * var(--font-scale));
    color: var(--text-normal);
  }
  .l2 {
    display: flex;
    align-items: center;
    gap: 4px;
    min-width: 0;
    font-size: var(--fs-12);
    line-height: calc(14px * var(--font-scale));
    color: var(--interactive-normal);
    white-space: nowrap;
  }
  .l2 i {
    flex: none;
    width: 8px;
    height: 8px;
    margin: 0 4px;
    border-radius: 50%;
    background: var(--status-online);
  }
  .eph {
    display: flex;
    align-items: center;
    gap: 3px;
    margin-left: 6px;
  }
</style>
