<!-- Conversation privée dans la liste du téléphone : nom, dernier message, ancienneté. Appui long : le menu. -->
<script lang="ts">
  import type { DmChannel } from "../../api/types";
  import { core } from "../../state/core.svelte";
  import { nav } from "../../state/nav.svelte";
  import { avatarOf } from "../../util/avatar";
  import { shortAgo } from "../../util/format";
  import { statusLabel } from "../../util/status";
  import { dmMenu } from "../home/dmMenu";
  import { veil } from "../../privacy/veil.svelte";
  import { lastLine } from "./preview";
  import Nameplate from "../../decor/Nameplate.svelte";
  import StyledName from "../../decor/StyledName.svelte";
  import Avatar from "../ui/Avatar.svelte";
  import GroupIcon from "../ui/GroupIcon.svelte";
  import NumberBadge from "../ui/NumberBadge.svelte";
  import SecurityBadges from "../user/SecurityBadges.svelte";
  import { EyeOff, Timer } from "../../icons";

  let { dm, selected }: { dm: DmChannel; selected: boolean } = $props();
  const other = $derived(core.dmOther(dm));
  const title = $derived(core.dmTitle(dm));
  const typing = $derived(core.typingUsers(dm.id).length > 0);
  const unread = $derived(dm.unread || dm.mentionCount > 0);
  const last = $derived(core.channels[dm.id]?.messages.at(-1));
  const line = $derived(
    typing ? "Écrit…" : veil.on ? "Message masqué" : last ? lastLine(last) : dm.kind === "group_dm" ? `${dm.memberIds.length} membres` : (other?.customStatus?.text ?? statusLabel(other?.status ?? "offline")),
  );
  const at = $derived(last?.createdAt ?? dm.lastMessageAt);

  // Le dernier message n'est lu dans le coffre que pour les lignes qu'on voit.
  function visible(node: HTMLElement) {
    const io = new IntersectionObserver((l) => {
      if (!l.some((e) => e.isIntersecting)) return;
      io.disconnect();
      if (!core.channels[dm.id]?.loaded) void core.loadMessages(dm.id);
    });
    io.observe(node);
    return { destroy: () => io.disconnect() };
  }
</script>

<li>
  <button type="button" class={["row", { selected, unread }]} aria-current={selected ? "page" : undefined} use:visible onclick={() => nav.openDm(dm.id)} oncontextmenu={(e) => dmMenu(e, dm)}>
    {#if other}<Nameplate decor={other.style} height={48} />{/if}
    {#if dm.kind === "dm"}
      <Avatar src={avatarOf(other)} decor={other?.style} size={32} status={other?.status ?? "offline"} {typing} alt="" />
    {:else}
      <GroupIcon {dm} size={32} />
    {/if}
    <span class="txt">
      <span class="l1">
        <span class="name ellipsis"><StyledName name={title} decor={other?.style} /></span>
        {#if other}<SecurityBadges user={other} size={14} />{/if}
        <span class="grow"></span>
        {#if dm.ephemeralSeconds}<span class="mark"><Timer size={14} /></span>{/if}
        {#if dm.hidden}<span class="mark" role="img" aria-label="Conversation cachée"><EyeOff size={14} /></span>{/if}
        {#if at}<span class="at tabular">{shortAgo(at, core.now)}</span>{/if}
      </span>
      <span class="l2">
        <span class="line ellipsis">{line}</span>
        {#if dm.mentionCount > 0}<NumberBadge count={dm.mentionCount} />{/if}
      </span>
    </span>
  </button>
</li>

<style>
  /* Longue liste : ce qui est hors de l'écran n'est ni mis en page ni dessiné. */
  li {
    content-visibility: auto;
    contain-intrinsic-height: auto 53px;
  }
  .row {
    position: relative;
    isolation: isolate;
    display: flex;
    align-items: center;
    gap: 12px;
    width: 100%;
    min-height: 48px;
    margin-bottom: 5px;
    padding: 0 12px 0 8px;
    border: 1px solid transparent;
    border-radius: var(--m-r);
    color: var(--interactive-normal);
    text-align: left;
  }
  .row.selected {
    background: var(--m-page-card);
    border-color: #222224;
  }
  .row:active {
    background: var(--bg-selected);
  }
  /* Le nom, le message et l'heure passent avant la plaque. */
  .row > :global(.plate) {
    opacity: 0.5;
  }
  .txt {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
  }
  .l1,
  .l2 {
    display: flex;
    align-items: center;
    gap: 4px;
    min-width: 0;
  }
  .name {
    font-size: var(--fs-16);
    font-weight: 500;
    line-height: calc(20px * var(--font-scale));
  }
  .grow {
    flex: 1;
  }
  .at {
    flex: none;
    font-size: var(--fs-12);
    line-height: calc(20px * var(--font-scale));
  }
  .mark {
    flex: none;
    display: flex;
    color: var(--text-faint);
  }
  .line {
    flex: 1;
    font-size: var(--fs-14);
    line-height: calc(18px * var(--font-scale));
    color: var(--text-muted);
  }
  .unread .name,
  .unread .line,
  .selected .name {
    color: var(--text-normal);
  }
  .unread .name {
    font-weight: 600;
    color: var(--text-strong);
  }
</style>
