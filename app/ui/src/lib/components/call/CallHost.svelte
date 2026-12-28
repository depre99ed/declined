<!--
  Toujours présent (même coffre verrouillé) : fait vivre l'appel. Démarre et arrête le moteur média selon
  le cœur, suit les réglages et les appareils, « appuyer pour parler », appel entrant et sonneries.
-->
<script lang="ts">
  import { isTauri } from "../../api";
  import { untrack } from "svelte";
  import { core } from "../../state/core.svelte";
  import { ui } from "../../state/ui.svelte";
  import { call } from "../../call/call.svelte";
  import { devices } from "../../call/devices.svelte";
  import { cinema } from "../../call/cinema.svelte";
  import { sounds } from "../../call/sounds";
  import { nav } from "../../state/nav.svelte";
  import { isPhone } from "../../util/platform";
  import { board } from "../../call/soundboard.svelte";
  import { keyCombo } from "../../util/keys";
  import IncomingCall from "./IncomingCall.svelte";
  import CallBanners from "./CallBanners.svelte";
  import IpNoticeModal from "./IpNoticeModal.svelte";

  call.askNotice = (then) => ui.openModal(IpNoticeModal, { onaccept: then });

  // Le cœur fait foi : plus d'appel (raccroché, exclu, coffre verrouillé) = micro et caméra fermés.
  $effect(() => {
    const id = core.call?.channelId ?? null;
    untrack(() => call.attach(id));
  });
  const callId = $derived(core.call?.channelId);
  $effect(() => {
    void callId;
    return () => untrack(() => board.silence());
  });
  $effect(() => {
    void $state.snapshot(call.participants);
    untrack(() => call.syncPeers());
  });
  $effect(() => {
    const s = core.settings && $state.snapshot(core.settings);
    void call.ready;
    if (s) untrack(() => call.applySettings(s));
  });

  // Micro partagé : le mélange suit ce que le cœur autorise (accord retiré = coupé aussitôt).
  $effect(() => {
    void $state.snapshot(core.call?.mic.passing);
    void call.whisper.length;
    untrack(() => call.syncShare());
  });

  // Cinéma : le téléchargement et l'avancement suivent le film, qu'on le regarde ou non.
  $effect(() => {
    const film = core.call?.film ?? null;
    const id = core.call?.channelId ?? null;
    void core.call; // chaque nouvel état recale la position
    untrack(() => cinema.sync(film && $state.snapshot(film), id));
  });

  // ---------- Appels entrants ----------
  $effect(() => {
    if (!core.ready) return;
    return core.backend.subscribe((e) => {
      cinema.onEvent(e);
      // Sans nom : répondu ou refusé sur un autre appareil, ou l'autre a raccroché.
      if (e.type === "call.incoming" && !e.fromUserId) call.incoming?.dmId === e.dmId && call.clearIncoming();
      else if (e.type === "call.incoming") call.ringIncoming(e.dmId, e.fromUserId);
      else if (e.type === "voice.whisperStopped") call.whisperLost(e.userId);
      else if (e.type === "voice.moved") {
        // Mon micro et mon casque restent comme ils étaient ; le partage s'arrête, il ne suit pas dans un autre salon.
        if (core.call?.channelId === e.channelId) {
          ui.toast("info", `${core.displayName(e.byUserId, core.serverOfChannel(e.toChannelId)?.id)} t'a déplacé vers « ${core.channel(e.toChannelId)?.name ?? "un autre salon"} ».`);
          call.joinChannel(e.toChannelId);
        }
      } else if (e.type === "voice.sound") board.onSound(e.channelId, e.userId, e.soundId, e.sound);
      // L'appelant a raccroché : la sonnerie s'arrête.
      else if (e.type === "voice.updated" && e.channelId === call.incoming?.dmId && !e.states.some((s) => !core.isMe(s.userId))) call.clearIncoming();
      else if (e.type === "app.phase" && e.phase !== "unlocked") call.clearIncoming();
    });
  });

  // Téléphone : une notification touchée ouvre sa conversation, ou décroche. Lue à l'ouverture, puis à chaque demande.
  $effect(() => {
    if (!isPhone || !core.ready) return;
    const read = async () => {
      const s = await core.backend.phoneState().catch(() => null);
      if (s?.answer && core.dm(s.answer)) {
        call.incoming = { dmId: s.answer, fromUserId: core.dm(s.answer)?.memberIds[0] ?? "" };
        call.accept(false);
      } else if (s?.open && core.dm(s.open)) nav.openDm(s.open);
      else if (s?.open) {
        const server = core.serverOfChannel(s.open);
        if (server) nav.openChannel(server.id, s.open);
      }
    };
    void untrack(read);
    return core.backend.onPhoneRequest(({ stale }) => void (stale ? core.resync().then(read) : read()));
  });

  // Tonalité d'attente : seulement en MP, tant que ça sonne chez l'autre (30 s au plus). Un refus ou un départ l'arrête.
  const waiting = $derived(call.ready && call.alone === "ringing");
  $effect(() => {
    if (!waiting) return;
    sounds.ring("outgoing");
    const t = setTimeout(() => sounds.stopRing(), 30_000);
    return () => {
      clearTimeout(t);
      sounds.stopRing();
    };
  });

  $effect(() => devices.watch(() => call.devicesChanged()));

  // La colonne et le rail laissent la place au panneau « Voix connectée ».
  $effect(() => {
    const root = document.documentElement.style;
    if (core.call) root.setProperty("--userpanel-h", "159px");
    else if (call.elsewhere) root.setProperty("--userpanel-h", "109px");
    else root.removeProperty("--userpanel-h");
  });

  // ---------- Appuyer pour parler ----------
  // Dans l'appli Windows, la coque surveille la touche même quand un jeu est au premier plan
  // (sans la lui prendre). Dans un navigateur : seulement quand la page a le focus.
  $effect(() => {
    if (!isTauri) return;
    const un = import("@tauri-apps/api/event").then((m) => m.listen<boolean>("ptt", (e) => call.engine?.audio.setTalkKey(e.payload)));
    return () => void un.then((f) => f());
  });
  let held: string | null = null;
  function down(e: KeyboardEvent) {
    const s = core.settings;
    if (isTauri || !core.call || !s?.pushToTalk || !s.pushToTalkKey || e.repeat || keyCombo(e)?.text !== s.pushToTalkKey) return;
    held = e.code;
    call.engine?.audio.setTalkKey(true);
  }
  function release() {
    if (!held) return;
    held = null;
    call.engine?.audio.setTalkKey(false);
  }
</script>

<svelte:window onkeydowncapture={down} onkeyupcapture={(e) => e.code === held && release()} onblur={release} />

{#if core.call && core.ready}<CallBanners />{/if}
{#if call.incoming && core.ready}<IncomingCall {...call.incoming} />{/if}
