<!--
  Liste des messages : chargement, défilement infini dans les deux sens, regroupement (même auteur < 7 min),
  séparateurs de date, séparateur « Nouveaux messages », retour au présent, indicateur de frappe.
-->
<script lang="ts">
  import PrivateReplies from "../bots/PrivateReplies.svelte";
  import { tick, untrack } from "svelte";
  import type { Message as Msg } from "../../api/types";
  import { core, errorText } from "../../state/core.svelte";
  import { nav } from "../../state/nav.svelte";
  import { ui } from "../../state/ui.svelte";
  import { vp } from "../../state/viewport.svelte";
  import { swipeReply } from "../mobile/swipeReply";
  import { dayLabel, sameDay, timeOnly } from "../../util/format";
  import { CircleAlert } from "../../icons";
  import Message from "./Message.svelte";
  import ChannelIntro from "./ChannelIntro.svelte";
  import Spinner from "../ui/Spinner.svelte";
  import EmptyState from "../ui/EmptyState.svelte";
  import Button from "../ui/Button.svelte";
  import Popout from "../ui/Popout.svelte";
  import EmojiPicker from "./EmojiPicker.svelte";
  import { getChat } from "./chatContext.svelte";

  const ctx = getChat();
  const GROUP_MS = 7 * 60_000;
  let scroller = $state<HTMLDivElement>();
  let inner = $state<HTMLDivElement>();
  let farFromBottom = $state(false);
  /** On suit le bas de la liste, jusqu'à ce que l'utilisateur remonte. */
  let follow = true;
  let lastTop = 0;
  let smoothUntil = 0;

  const chan = $derived(core.channels[ctx.channelId]);
  const messages = $derived(chan?.messages ?? []);
  const lastMineId = $derived([...messages].reverse().find((m) => core.isMe(m.authorId) && m.kind === "default")?.id);

  type Row = { kind: "date"; key: string; label: string } | { kind: "unread"; key: string } | { kind: "msg"; key: string; m: Msg; grouped: boolean };

  const rows = $derived.by((): Row[] => {
    const out: Row[] = [];
    let prev: Msg | undefined;
    for (const m of messages) {
      const newDay = !prev || !sameDay(prev.createdAt, m.createdAt);
      if (newDay) out.push({ kind: "date", key: "d" + m.id, label: dayLabel(m.createdAt) });
      const unread = chan?.unreadFromId === m.id;
      if (unread) out.push({ kind: "unread", key: "u" + m.id });
      const grouped =
        !core.settings?.compactMode &&
        !!prev &&
        !newDay &&
        !unread &&
        prev.kind === "default" &&
        m.kind === "default" &&
        prev.authorId === m.authorId &&
        prev.webhook?.id === m.webhook?.id &&
        prev.webhook?.name === m.webhook?.name &&
        !m.replyTo &&
        !m.rich?.reply &&
        m.createdAt - prev.createdAt < GROUP_MS;
      out.push({ kind: "msg", key: m.id, m, grouped });
      prev = m;
    }
    return out;
  });

  const unreadInfo = $derived.by(() => {
    if (!chan?.unreadFromId) return null;
    const idx = messages.findIndex((m) => m.id === chan.unreadFromId);
    if (idx < 0) return null;
    // Les messages de service ne comptent pas comme non lus.
    const count = messages.slice(idx).filter((m) => m.kind === "default" || m.kind === "call").length;
    return { count, since: messages[idx].createdAt };
  });

  const here = () => (nav.highlight?.channelId === ctx.channelId ? nav.highlight : null);
  const find = (id: string) => scroller?.querySelector<HTMLElement>(`[data-message-id="${CSS.escape(id)}"]`);
  const markRead = () => document.hasFocus() && core.markRead(ctx.channelId);

  // Chargement initial puis position en bas (sauf si on arrive sur un message précis : voir `jump`).
  $effect(() => {
    untrack(() => {
      if (here()) return;
      core.loadMessages(ctx.channelId).then(async () => {
        await tick();
        if (here()) return;
        scrollToBottom();
        core.markRead(ctx.channelId);
        onScroll();
      });
    });
  });

  // Nouveau message : on descend si on était en bas, ou si c'est le mien.
  let arrivals = untrack(() => core.channels[ctx.channelId]?.arrivals ?? 0);
  $effect(() => {
    const n = chan?.arrivals ?? 0;
    if (n === arrivals) return;
    arrivals = n;
    untrack(() => {
      const last = messages[messages.length - 1];
      if (!last || !(follow || (last.kind === "default" && core.isMe(last.authorId)))) return;
      follow = true;
      tick().then(() => {
        scrollToBottom(true);
        markRead();
      });
    });
  });

  // Saut vers un message (réponse, épinglés, recherche) même s'il n'est pas encore chargé.
  let jumped: object | null = null;
  $effect(() => {
    const h = here();
    if (!h || h === jumped) return;
    const fresh = !jumped && !lastTop;
    jumped = h;
    untrack(() => void jump(h.messageId, fresh));
  });
  async function jump(id: string, fresh: boolean) {
    follow = false;
    const known = chan?.loaded && messages.some((m) => m.id === id);
    if (!known) {
      try {
        if (!(await core.loadAround(ctx.channelId, id))) {
          ui.toast("info", "Ce message n'existe plus.");
          return void toBottom();
        }
      } catch (e) {
        ui.toast("error", errorText(e));
        return void core.loadMessages(ctx.channelId);
      }
    }
    await tick();
    // Déjà à l'écran : Message.svelte y glisse en douceur. Sinon, tout de suite au bon endroit.
    if (!known || fresh) find(id)?.scrollIntoView({ block: "center" });
    onScroll();
  }

  // La zone change de hauteur (appel au-dessus, saisie sur plusieurs lignes), ou son contenu grandit
  // (réaction, modification, image) : on reste en bas si on y était.
  $effect(() => {
    if (!scroller) return;
    const ro = new ResizeObserver(() => follow && !chan?.hasMoreAfter && scrollToBottom(performance.now() < smoothUntil));
    ro.observe(scroller);
    if (inner) ro.observe(inner);
    return () => ro.disconnect();
  });

  function scrollToBottom(smooth = false) {
    if (!scroller) return;
    if (document.hidden || matchMedia("(prefers-reduced-motion: reduce)").matches) smooth = false;
    if (smooth) smoothUntil = performance.now() + 400;
    scroller.scrollTo({ top: scroller.scrollHeight, behavior: smooth ? "smooth" : "auto" });
  }

  /** « Revenir au présent ». */
  async function toBottom() {
    const jumpBack = chan?.hasMoreAfter;
    if (jumpBack) {
      await core.toPresent(ctx.channelId);
      await tick();
    }
    follow = true;
    scrollToBottom(!jumpBack);
    markRead();
  }

  function onScroll() {
    if (!scroller || !chan?.loaded) return;
    const { scrollTop, scrollHeight, clientHeight } = scroller;
    const dist = scrollHeight - scrollTop - clientHeight;
    if (dist < 40) {
      if (!follow && !chan.hasMoreAfter) markRead();
      follow = true;
    } else if (scrollTop < lastTop - 1) follow = false;
    lastTop = scrollTop;
    farFromBottom = dist > clientHeight * 1.5;
    if (scrollTop < 300) void older();
    if (dist < 600) void newer();
  }

  async function older() {
    if (!chan?.hasMoreBefore || chan.loadingOlder) return;
    const first = messages[0]?.id;
    // Mesuré juste avant que la page s'ajoute : on a pu continuer à défiler pendant l'attente.
    const top = () => (first && find(first)?.offsetTop) || 0;
    const before = top();
    if (!(await core.loadOlder(ctx.channelId))) return;
    await tick();
    if (!scroller) return;
    scroller.scrollTop += top() - before;
    // L'ajout a coupé le glissement vers le message demandé.
    const h = here();
    if (h) find(h.messageId)?.scrollIntoView({ block: "center" });
    onScroll();
  }

  async function newer() {
    if (!chan?.hasMoreAfter || chan.loadingNewer) return;
    if (!(await core.loadNewer(ctx.channelId))) return;
    await tick();
    onScroll();
  }

  // ---------- Clavier ----------
  /** Le message que Tab atteint : le dernier visité, sinon le plus récent. */
  const tabStop = $derived(messages.some((m) => m.id === ctx.focused) ? ctx.focused : messages[messages.length - 1]?.id);

  function onKey(e: KeyboardEvent) {
    const from = e.target as HTMLElement;
    const el = from.closest<HTMLElement>("[data-message-id]");
    if (!el || !scroller || e.defaultPrevented || e.altKey || e.ctrlKey || from.closest("input, textarea, video, [role=slider]")) return;
    const all = [...scroller.querySelectorAll<HTMLElement>("[data-message-id]")];
    const i = all.indexOf(el);
    const to = e.key === "ArrowUp" ? all[i - 1] : e.key === "ArrowDown" ? all[i + 1] : e.key === "End" ? all[all.length - 1] : e.key === "Home" ? all[0] : undefined;
    if (["ArrowUp", "ArrowDown", "Home", "End"].includes(e.key)) {
      e.preventDefault();
      to?.focus({ preventScroll: true });
      to?.scrollIntoView({ block: "nearest" });
      if (!to && e.key === "ArrowDown") ctx.composer?.focus();
    } else if (e.key === "Enter" && from === el) {
      e.preventDefault();
      const r = el.getBoundingClientRect();
      el.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: r.left + 72, clientY: Math.max(r.top, 60) + 24 }));
    } else if (e.key === "Escape") {
      e.preventDefault();
      ctx.composer?.focus();
    }
  }

  // Le message qui avait le focus vient d'être supprimé : le clavier passe à son voisin.
  let at = 0;
  $effect(() => {
    const i = messages.findIndex((m) => m.id === ctx.focused);
    if (i >= 0) at = i;
    else if (untrack(() => ctx.focused)) {
      const next = messages[Math.min(at, messages.length - 1)]?.id;
      tick().then(() => {
        const lost = document.activeElement === document.body && !ctx.editing;
        ctx.focused = lost && next ? next : null;
        if (lost && next) find(next)?.focus({ preventScroll: true });
      });
    }
  });

  function markAllRead() {
    const ch = core.channels[ctx.channelId];
    if (ch) ch.unreadFromId = null;
    core.markRead(ctx.channelId);
  }

  function jumpToUnread() {
    scroller?.querySelector(".unread-divider")?.scrollIntoView({ block: "center", behavior: "smooth" });
  }
  import RemoteVeil from "../privacy/RemoteVeil.svelte";
  import { veil } from "../../privacy/veil.svelte";
</script>

<div class="wrap">
  {#if veil.on}<RemoteVeil />{/if}
  {#if unreadInfo}
    <div class="newbar" role="status">
      <button class="nb-main" type="button" onclick={jumpToUnread}>
        {unreadInfo.count}{chan?.hasMoreAfter ? "+" : ""} nouveau{unreadInfo.count > 1 ? "x" : ""} message{unreadInfo.count > 1 ? "s" : ""} depuis {timeOnly(unreadInfo.since)}
      </button>
      <button class="nb-read" type="button" onclick={markAllRead}>Marquer comme lu</button>
    </div>
  {/if}

  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
  <div class="scroller scroll" inert={veil.on} use:swipeReply={(id) => { const m = messages.find((x) => x.id === id); if (!m || m.kind !== "default" || m.once || ctx.starter || !ctx.can("SEND_MESSAGES")) return; ctx.replyTo = m; ctx.composer?.focus(); }} bind:this={scroller} onscroll={onScroll} onkeydown={onKey} role="log" aria-live="polite" aria-label="Messages">
    {#if !chan?.loaded && !chan?.error}
      <div class="skeleton" aria-busy="true" aria-label="Chargement des messages">
        {#each Array(6) as _, i (i)}
          <div class="sk">
            <span class="sk-av"></span>
            <span class="sk-lines"><span style:width="{120 + ((i * 37) % 80)}px"></span><span style:width="{240 + ((i * 91) % 260)}px"></span></span>
          </div>
        {/each}
      </div>
    {:else if chan.error}
      <EmptyState icon={CircleAlert} tone="error" title="Impossible de charger les messages" text={chan.error}>
        <Button variant="secondary" onclick={() => core.reloadMessages(ctx.channelId)}>Réessayer</Button>
      </EmptyState>
    {:else}
      <div class="inner" bind:this={inner}>
        {#if chan.hasMoreBefore}
          <div class="older">{#if chan.loadingOlder}<Spinner size={20} label="Chargement des anciens messages" />{/if}</div>
        {:else}
          <ChannelIntro />
        {/if}
        {#each rows as r (r.key)}
          {#if r.kind === "date"}
            <div class="divider" role="separator"><span>{r.label}</span></div>
          {:else if r.kind === "unread"}
            <div class="unread-divider" role="separator" aria-label="Nouveaux messages"><span class="pill">Nouveau</span></div>
          {:else}
            <Message message={r.m} grouped={r.grouped} isLastMine={r.m.id === lastMineId && !chan.hasMoreAfter} tabStop={r.m.id === tabStop} />
          {/if}
        {/each}
        {#if !chan.hasMoreAfter}<PrivateReplies channelId={ctx.channelId} serverId={ctx.serverId} />{/if}
        {#if chan.hasMoreAfter}<div class="older">{#if chan.loadingNewer}<Spinner size={20} label="Chargement de la suite" />{/if}</div>{/if}
        <div class="spacer"></div>
      </div>
    {/if}
  </div>

  {#if farFromBottom || chan?.hasMoreAfter}
    <div class="present">
      <span>Tu consultes d'anciens messages</span>
      <button type="button" onclick={toBottom}>Revenir au présent</button>
    </div>
  {/if}
</div>

{#if ctx.reactPicker}
  {@const target = messages.find((m) => m.id === ctx.reactPicker?.messageId)}
  <Popout anchor={ctx.reactPicker?.anchor} side="left" align="start" label={ctx.reactPicker?.burst ? "Super réaction" : "Ajouter une réaction"} onclose={() => ((ctx.reactPicker = null), (ctx.pinnedHover = null))}>
    <EmojiPicker
      serverId={ctx.serverId}
      onpick={(e, keep) => {
        if (target) core.toggleReaction(target, e, ctx.reactPicker?.burst);
        if (!keep) {
          ctx.reactPicker = null;
          ctx.pinnedHover = null;
        }
      }}
    />
  </Popout>
{/if}

<style>
  .wrap {
    position: relative;
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }
  .scroller {
    flex: 1;
    min-height: 0;
    overflow-anchor: none;
  }
  .inner {
    display: flex;
    flex-direction: column;
    justify-content: flex-end;
    min-height: 100%;
  }
  :global([data-mobile]) .spacer {
    height: 32px;
  }
  :global([data-mobile]) .divider,
  :global([data-mobile]) .unread-divider {
    margin-inline: 12px;
  }
  :global([data-mobile]) .newbar {
    left: 0;
    right: 0;
    height: 36px;
    border-radius: 0;
  }
  :global([data-mobile]) .nb-main,
  :global([data-mobile]) .nb-read {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  :global([data-mobile]) .nb-read {
    flex: none;
  }
  :global([data-mobile]) .present {
    left: 16px;
    right: 16px;
    bottom: 8px;
    height: 44px;
    border-radius: var(--m-r);
  }
  :global([data-mobile]) .present button {
    height: 100%;
  }
  .older {
    height: 48px;
    display: flex;
    align-items: center;
    justify-content: center;
  }
  .spacer {
    height: 26px;
    flex: none;
  }
  .divider {
    position: relative;
    display: flex;
    align-items: center;
    justify-content: center;
    height: 0;
    margin: 24px 16px 8px;
    border-top: 1px solid var(--line);
  }
  .divider span {
    padding: 2px 4px;
    background: var(--wash, none) var(--bg-chat);
    font-size: var(--fs-12);
    font-weight: 600;
    line-height: calc(13px * var(--font-scale));
    color: var(--text-muted);
  }
  .unread-divider {
    position: relative;
    height: 0;
    margin: 16px 16px 0 16px;
    border-top: 1px solid var(--danger);
    z-index: 1;
  }
  .unread-divider + :global(.msg) {
    margin-top: 8px;
  }
  .pill {
    position: absolute;
    right: -4px;
    top: -9px;
    height: 16px;
    padding: 0 6px 0 8px;
    border-radius: 0 4px 4px 0;
    background: var(--danger);
    color: var(--white);
    font-size: calc(11px * var(--font-scale));
    font-weight: 700;
    line-height: calc(16px * var(--font-scale));
    text-transform: uppercase;
    clip-path: polygon(6px 0, 100% 0, 100% 100%, 6px 100%, 0 50%);
  }
  .newbar {
    position: absolute;
    top: 0;
    left: 16px;
    right: 16px;
    z-index: 3;
    display: flex;
    height: 28px;
    border-radius: 0 0 var(--r-8) var(--r-8);
    background: var(--accent);
    color: var(--white);
    font-size: var(--fs-14);
    font-weight: 500;
    overflow: hidden;
  }
  .nb-main {
    flex: 1;
    padding: 0 12px;
    text-align: left;
  }
  .nb-read {
    padding: 0 12px;
    font-weight: 600;
  }
  .nb-main:hover,
  .nb-read:hover {
    background: var(--accent-hover);
  }
  .present {
    position: absolute;
    left: 16px;
    right: 16px;
    bottom: 0;
    z-index: 3;
    display: flex;
    align-items: center;
    justify-content: space-between;
    height: 32px;
    padding: 0 12px;
    border-radius: var(--r-8) var(--r-8) 0 0;
    background: var(--accent);
    color: var(--white);
    font-size: var(--fs-14);
    font-weight: 500;
  }
  .present button {
    font-weight: 600;
  }
  .present button:hover {
    text-decoration: underline;
  }
  .skeleton {
    display: flex;
    flex-direction: column;
    justify-content: flex-end;
    min-height: 100%;
    padding-bottom: 24px;
  }
  .sk {
    display: flex;
    gap: 16px;
    padding: 12px 16px;
  }
  .sk-av {
    width: 40px;
    height: 40px;
    border-radius: 50%;
    background: var(--bg-hover);
    flex: none;
  }
  .sk-lines {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding-top: 4px;
  }
  .sk-lines span {
    height: 14px;
    border-radius: 7px;
    background: var(--bg-hover);
    animation: pulse 1.4s ease-in-out infinite;
  }
  @keyframes pulse {
    50% {
      opacity: 0.5;
    }
  }
</style>
