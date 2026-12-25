<script lang="ts">
  import { untrack } from "svelte";
  import { themeVars } from "./lib/util/appTheme";
  import { core } from "./lib/state/core.svelte";
  import { nav } from "./lib/state/nav.svelte";
  import { vp } from "./lib/state/viewport.svelte";
  import UserSheet from "./lib/components/mobile/UserSheet.svelte";
  import CallPage from "./lib/components/mobile/CallPage.svelte";
  import Friends from "./lib/components/mobile/Friends.svelte";
  import Requests from "./lib/components/mobile/Requests.svelte";
  import Shell from "./lib/components/mobile/Shell.svelte";
  import { ui } from "./lib/state/ui.svelte";
  import { onboarding } from "./lib/state/onboarding.svelte";
  import { startAutoLock } from "./lib/state/autolock";
  import { startRest } from "./lib/state/rest";
  import { motion } from "./lib/decor/motion.svelte";
  import { update } from "./lib/state/update.svelte";
  import { guardClipboard } from "./lib/util/clipboard";
  import TorLine from "./lib/components/layout/TorLine.svelte";
  import PrivacySetup from "./lib/components/privacy/PrivacySetup.svelte";
  import { openUserSettings } from "./lib/open";
  import UpdateModal from "./lib/components/layout/UpdateModal.svelte";
  import Onboarding from "./lib/components/auth/Onboarding.svelte";
  import LockScreen from "./lib/components/auth/LockScreen.svelte";
  import TitleBar from "./lib/components/layout/TitleBar.svelte";
  import ServerRail from "./lib/components/layout/ServerRail.svelte";
  import ConnectionBanner from "./lib/components/layout/ConnectionBanner.svelte";
  import UserPanel from "./lib/components/layout/UserPanel.svelte";
  import HomeSidebar from "./lib/components/home/HomeSidebar.svelte";
  import FriendsPage from "./lib/components/home/FriendsPage.svelte";
  import RequestsPage from "./lib/components/home/RequestsPage.svelte";
  import ServerSidebar from "./lib/components/server/ServerSidebar.svelte";
  import ChatView from "./lib/components/chat/ChatView.svelte";
  import VoiceView from "./lib/components/call/VoiceView.svelte";
  import FloatingStream from "./lib/components/call/FloatingStream.svelte";
  import CallHost from "./lib/components/call/CallHost.svelte";
  import { call } from "./lib/call/call.svelte";
  import { startOverlay } from "./lib/call/overlay.svelte";
  import QuickSwitcher from "./lib/components/home/QuickSwitcher.svelte";
  import ContextMenuHost from "./lib/components/ui/ContextMenuHost.svelte";
  import Toasts from "./lib/components/ui/Toasts.svelte";
  import ProfilePopout from "./lib/components/profile/ProfilePopout.svelte";
  import ExternalLinkModal from "./lib/components/chat/ExternalLinkModal.svelte";
  import Spinner from "./lib/components/ui/Spinner.svelte";
  import EmptyState from "./lib/components/ui/EmptyState.svelte";
  import { CircleAlert, Hash } from "./lib/icons";

  core.init();
  $effect(() => startAutoLock());
  $effect(() => startRest());
  $effect(() => startOverlay());
  $effect(() => guardClipboard());

  // Au lancement (avant le mot de passe), à l'ouverture du coffre (Tor est alors prêt), puis régulièrement.
  $effect(() => {
    if (core.appState?.phase !== "locked" && !core.ready) return;
    untrack(() => void update.auto());
    const t = setInterval(() => void update.auto(), 5 * 60_000);
    // Un téléphone arrête les minuteries d'une page cachée : on regarde aussi en revenant dessus.
    const back = () => !document.hidden && void update.auto();
    document.addEventListener("visibilitychange", back);
    return () => {
      clearInterval(t);
      document.removeEventListener("visibilitychange", back);
    };
  });

  // Mes couleurs, posées sur le noir : rien d'elles ne sort de ce PC.
  const colours = $derived(themeVars(core.settings?.colorTheme));
  let painted: string[] = [];
  $effect(() => {
    const root = document.documentElement.style;
    for (const k of painted) root.removeProperty(k);
    painted = Object.keys(colours ?? {});
    for (const k of painted) root.setProperty(k, colours![k]);
  });
  const theme = $derived(colours ? "black" : (core.settings?.theme ?? "black"));
  $effect(() => {
    document.documentElement.dataset.theme = theme;
    document.documentElement.style.setProperty("--font-scale", String(core.settings?.fontScale ?? 1));
    document.documentElement.dataset.compact = String(core.settings?.compactMode ?? false);
    document.documentElement.toggleAttribute("data-still", core.settings?.animations === false);
    motion.off = core.settings?.animations === false;
  });

  const route = $derived(nav.route);
  const server = $derived(route.view === "server" ? core.server(route.serverId) : undefined);
  const channel = $derived(route.view === "server" ? core.channel(route.channelId) : undefined);
  const thread = $derived(route.view === "server" && route.channelId ? core.threads[route.channelId] : undefined);
  const dm = $derived(route.view === "dm" ? core.dm(route.dmId) : undefined);

  // Si le serveur ou le MP affiché disparaît (quitté, fermé), retour à l'accueil.
  $effect(() => {
    if (!core.ready) return;
    if ((route.view === "server" && !server) || (route.view === "dm" && !dm)) nav.go({ view: "friends" }, false, false);
  });

  // Salon supprimé, ou retiré, pendant que je le regarde. (Un fil pas encore chargé n'est pas un salon disparu :
  // il faut l'avoir vu ici.)
  let shown: string | null = null;
  $effect(() => {
    if (!core.ready) return void (shown = null);
    if (route.view !== "server" || !server || !route.channelId) return;
    if (channel || thread) shown = route.channelId;
    else if (shown === route.channelId || !route.channelId.startsWith("t")) {
      const id = route.channelId;
      untrack(() => nav.leaveChannel(server.id, id));
    }
  });

  let resizing = $state(false);
  function startResize(e: PointerEvent) {
    resizing = true;
    const startX = e.clientX;
    const startW = nav.prefs.sidebarWidth;
    const move = (ev: PointerEvent) => {
      nav.prefs.sidebarWidth = Math.min(420, Math.max(240, startW + ev.clientX - startX));
    };
    const up = () => {
      resizing = false;
      nav.savePrefs();
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
    };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
  }

  function globalKeys(e: KeyboardEvent) {
    // Recharger la page n'a pas de sens ici, et couperait un appel.
    if (!import.meta.env.DEV && (e.key === "F5" || (e.ctrlKey && e.key.toLowerCase() === "r"))) return e.preventDefault();
    // Alt+← / Alt+→ : historique, comme Discord.
    if (e.altKey && e.key === "ArrowLeft") nav.goBack();
    if (e.altKey && e.key === "ArrowRight") nav.goForward();
    if (!core.ready || onboarding.active || onboarding.review) return;
    const key = e.key.toLowerCase();
    if (e.ctrlKey && e.shiftKey && !e.altKey && !e.repeat && (key === "m" || key === "d")) {
      e.preventDefault();
      if (key === "m") call.toggleMute();
      else call.toggleDeafen();
      return;
    }
    // Une fenêtre ou un menu ouvert garde le clavier.
    if (e.defaultPrevented || ui.modals.length || ui.contextMenu || ui.popout || ui.profile) return;
    if ((e.ctrlKey || e.metaKey) && !e.altKey && !e.shiftKey && key === "k") {
      e.preventDefault();
      ui.openModal(QuickSwitcher, {});
    } else if (e.altKey && !e.ctrlKey && (e.key === "ArrowUp" || e.key === "ArrowDown")) {
      e.preventDefault();
      nav.step(e.key === "ArrowUp" ? -1 : 1, e.shiftKey);
    } else if (e.key === "Escape" && nav.channelId) core.markRead(nav.channelId);
  }
</script>

<svelte:window onkeydown={globalKeys} />
<CallHost />

{#snippet place()}
  {#if route.view === "friends"}
    {#if vp.mobile}<Friends />{:else}<FriendsPage />{/if}
  {:else if route.view === "requests"}
    {#if vp.mobile}<Requests />{:else}<RequestsPage />{/if}
  {:else if route.view === "shop"}
    <!-- Chargée à la demande : la Boutique ne pèse rien au démarrage. -->
    {#await import("./lib/components/shop/ShopPage.svelte") then { default: ShopPage }}<ShopPage />{/await}
  {:else if route.view === "dm" && dm}
    {#key dm.id}<ChatView channelId={dm.id} {dm} />{/key}
  {:else if route.view === "server" && server && thread}
    {#key thread.id}<ChatView channelId={thread.id} {server} />{/key}
  {:else if route.view === "server" && server && channel}
    {#if channel.kind === "voice"}
      {#key channel.id}<VoiceView {server} {channel} />{/key}
    {:else}
      {#key channel.id}<ChatView channelId={channel.id} {server} {channel} />{/key}
    {/if}
  {:else if route.view === "server" && server}
    <EmptyState icon={Hash} title="Aucun salon textuel" text="Ce serveur n'a pas encore de salon que tu peux voir." />
  {/if}
{/snippet}

{#snippet over()}
  {#if onboarding.review}
    <div class="cover">
      <PrivacySetup
        ondone={() => {
          onboarding.review = false;
          openUserSettings("privacy");
        }}
      />
    </div>
  {/if}
  {#if !vp.mobile}<FloatingStream />{:else if core.call && nav.callOpen}<CallPage />{/if}
  {#if ui.profile}
    {#if vp.mobile}
      {#key ui.profile.userId}<UserSheet userId={ui.profile.userId} serverId={ui.profile.serverId} onclose={() => (ui.profile = null)} />{/key}
    {:else}
      <ProfilePopout info={ui.profile} />
    {/if}
  {/if}
{/snippet}

{#if core.loadError}
  <div class="boot">
    <EmptyState icon={CircleAlert} tone="error" title="Impossible de démarrer" text={core.loadError} />
  </div>
{:else if core.appState?.phase === "no_vault" || onboarding.active}
  <Onboarding />
{:else if core.appState?.phase === "locked"}
  <LockScreen />
{:else if !core.ready || !core.me}
  <div class="boot"><Spinner size={32} label="Démarrage" /></div>
{:else if vp.mobile}
  <Shell inert={onboarding.review}>{@render place()}</Shell>
  {@render over()}
{:else}
  <div class="app" class:resizing inert={onboarding.review} style="--sidebar-w:{nav.prefs.sidebarWidth}px">
    <TitleBar />
    <ConnectionBanner />
    <TorLine />
    <div class="body">
      <ServerRail />
      <div class="base">
        <aside class="sidebar" aria-label={route.view === "server" ? "Salons" : "Messages privés"}>
          {#if route.view === "server" && server}
            <ServerSidebar {server} />
          {:else}
            <HomeSidebar />
          {/if}
          <!-- svelte-ignore a11y_no_static_element_interactions -->
          <div class="resizer" onpointerdown={startResize} title="Redimensionner"></div>
        </aside>
        <main class="main">
          {@render place()}
        </main>
      </div>
      <UserPanel />
    </div>
  </div>
  {@render over()}
{/if}

{#if core.appState?.phase === "unlocked" && core.ready}
  <!-- Aussi pendant le questionnaire du premier lancement. -->
  <ContextMenuHost />
  {#each ui.modals as m (m.id)}
    <m.component {...m.props} onclose={() => ui.closeModal(m.id)} />
  {/each}
  {#if ui.pendingLink}<ExternalLinkModal href={ui.pendingLink} onclose={() => (ui.pendingLink = null)} />{/if}
  <Toasts />
{/if}

<!-- En dernier : elle s'ouvre aussi depuis les paramètres, et doit passer devant. -->
{#if update.open && update.available}<UpdateModal />{/if}

<style>
  .boot {
    height: 100%;
    display: flex;
    align-items: center;
    justify-content: center;
    background: var(--wash, none) var(--bg-app);
  }
  .app {
    height: 100%;
    display: flex;
    flex-direction: column;
    background: var(--wash, none) var(--bg-app);
    min-width: 940px;
  }
  .app.resizing {
    cursor: ew-resize;
  }
  .cover {
    position: fixed;
    inset: 0;
    z-index: 180;
  }
  .body {
    position: relative;
    flex: 1;
    min-height: 0;
    display: flex;
  }
  .base {
    flex: 1;
    min-width: 0;
    display: flex;
    border-top: 1px solid var(--line);
    border-left: 1px solid var(--line);
    border-top-left-radius: var(--r-8);
    background: var(--wash, none) var(--bg-chat);
    overflow: hidden;
  }
  .sidebar {
    position: relative;
    flex: none;
    width: var(--sidebar-w);
    display: flex;
    flex-direction: column;
    background: var(--wash, none) var(--bg-sidebar);
    border-right: 1px solid var(--line);
    min-height: 0;
  }
  .resizer {
    position: absolute;
    top: 0;
    right: -3px;
    width: 6px;
    height: 100%;
    cursor: ew-resize;
    z-index: 5;
  }
  .main {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    background: var(--wash, none) var(--bg-chat);
  }
  @media (max-width: 1100px) {
    .sidebar {
      width: min(var(--sidebar-w), 240px);
    }
  }
</style>
