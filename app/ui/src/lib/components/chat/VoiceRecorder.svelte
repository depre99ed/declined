<!--
  Enregistrement d'un message vocal, à la place de la ligne de saisie : durée et onde en direct, annuler,
  réécouter, envoyer. Au doigt : maintenir enregistre, relâcher envoie, glisser à gauche annule. Le micro est rendu dès l'arrêt, et si la conversation change ou se verrouille.
  Rien n'est écrit sur le disque : la réécoute passe par la mémoire, jamais par un fichier temporaire.
-->
<script lang="ts">
  import { haptic } from "../../util/haptics";
  import { vp } from "../../state/viewport.svelte";
  import { onMount, untrack } from "svelte";
  import { core, errorText } from "../../state/core.svelte";
  import { ui } from "../../state/ui.svelte";
  import { call } from "../../call/call.svelte";
  import { VoiceRecorder, MAX_MS, type Clip } from "../../audio/recorder";
  import { player } from "../../audio/player.svelte";
  import { clock } from "../../util/format";
  import { tooltip } from "../../actions/tooltip";
  import { ChevronLeft, Pause, Play, Send, Square, Trash2 } from "../../icons";
  import Spinner from "../ui/Spinner.svelte";
  import Waveform from "./Waveform.svelte";
  import { mediaError } from "../../call/errors";
  import { isPhone } from "../../util/platform";
  import type { Held } from "./held";

  let { onsend, onclose, held = null }: { onsend: (clip: Clip) => Promise<void>; onclose: () => void; held?: Held | null } = $props();

  const LIVE = 60;
  let phase = $state<"asking" | "opening" | "recording" | "review" | "sending">("asking");
  /** Le doigt est encore sur le micro. */
  const holding = $derived(!!held && !held.end);
  let ms = $state(0);
  /** Dernières barres : une toutes les 100 ms. */
  let live = $state.raw<number[]>(Array(LIVE).fill(0));
  let clip = $state.raw<Clip | null>(null);
  let root = $state<HTMLDivElement>();
  let rec: VoiceRecorder | null = null;
  const abort = new AbortController();
  let gone = false;

  let top = 0;
  let n = 0;
  function onLevel(level: number, t: number) {
    top = Math.max(top, level);
    if (++n % 5) return;
    live = [...live.slice(1), top * 255];
    top = 0;
    ms = t;
  }

  async function onStop(why: "limit" | "device" | "voice") {
    if (gone) return;
    if (why === "voice") {
      ui.toast("error", "La modification de ta voix s'est arrêtée. L'enregistrement est effacé pour ne pas laisser passer ta vraie voix.", 8000);
      return onclose();
    }
    ui.toast("info", why === "limit" ? "Un message vocal dure dix minutes au plus." : "Ton micro s'est déconnecté. Tu peux envoyer ce qui a été enregistré.");
    await stop();
  }

  // Pas de verrouillage automatique pendant qu'on parle ou qu'on envoie ; un brouillon oublié, lui, ne l'empêche pas.
  const busy = $derived(phase !== "review");
  $effect(() => {
    if (!busy) return;
    core.sending++;
    return () => void core.sending--;
  });

  onMount(() => {
    player.stop();
    void start();
    root?.focus();
    return () => {
      gone = true;
      abort.abort();
      rec?.cancel();
      silence();
    };
  });

  async function start() {
    // Pendant sa question, Android met la page de côté : l'enregistrement ne commence qu'à son retour.
    if (isPhone) {
      const yes = await core.backend.phoneAsk({ what: "microphone" }).catch(() => true);
      if (yes) for (let i = 0; i < 20 && document.hidden && !gone; i++) await new Promise((r) => setTimeout(r, 100));
      if (gone) return;
      if (!yes) {
        ui.toast("error", mediaError("mic", new DOMException("", "NotAllowedError"))!.message, 8000);
        return onclose();
      }
      if (document.hidden) return onclose();
    }
    phase = "opening";
    const s = core.settings!;
    VoiceRecorder.open(
      { deviceId: s.inputDeviceId, echoCancellation: s.echoCancellation, noiseSuppression: s.noiseSuppression, voiceChange: s.voiceChange, volume: s.inputVolume },
      { onLevel, onStop, onRaw: () => gone || ui.toast("warning", "La suppression du bruit ne marche pas pour cet enregistrement : les bruits autour de toi s'entendent.", 8000) },
      abort.signal,
    ).then(
      (r) => {
        if (gone) return r.cancel();
        rec = r;
        phase = "recording";
        haptic("vocal");
      },
      (e) => {
        if (gone) return;
        ui.toast("error", e instanceof Error && /\s/.test(e.message) ? e.message : "L'enregistrement n'a pas pu démarrer. Réessaie.", 8000);
        onclose();
      },
    );
  }

  $effect(() => {
    const end = held?.end;
    if (!end) return;
    const now = untrack(() => phase);
    if (end === "cancel") onclose();
    else if (now === "asking" || now === "opening") {
      // Relâché avant que le micro soit prêt : rien ne s'enregistre dans le dos de la personne.
      ui.toast("info", "Relâché avant que le micro soit prêt : rien n'a été enregistré. Maintiens-le jusqu'à la vibration.");
      onclose();
    } else if (end === "send") void send();
    else void stop(); // geste interrompu par le téléphone : on garde ce qui est dit, sans continuer
  });

  // Un appel commence : il a besoin du micro, l'enregistrement s'arrête là.
  $effect(() => {
    if (!core.call && !call.joining) return;
    if (phase === "asking" || phase === "opening") onclose();
    else if (phase === "recording") {
      ui.toast("info", "L'enregistrement s'est arrêté : l'appel utilise ton micro. Tu peux encore l'envoyer.");
      void stop();
    }
  });

  // Fenêtre réduite ou rangée près de l'horloge : le micro ne reste pas ouvert sans qu'on le voie.
  function hidden() {
    if (!document.hidden) return;
    if (phase === "opening") onclose();
    else if (phase === "recording") {
      ui.toast("info", vp.mobile ? "L'enregistrement s'est arrêté : Declined n'était plus à l'écran. Tu peux encore l'envoyer." : "L'enregistrement s'est arrêté : la fenêtre n'était plus visible. Tu peux encore l'envoyer.");
      void stop();
    }
  }

  async function stop(): Promise<Clip | null> {
    const r = rec;
    if (!r || phase !== "recording") return clip;
    haptic("vocal"); // fin
    phase = "sending"; // boutons figés le temps de finir le fichier
    try {
      clip = await r.finish();
    } catch {
      clip = null;
    }
    if (gone) return null;
    if (!clip) {
      ui.toast("info", "C'était trop court pour un message vocal.");
      onclose();
      return null;
    }
    ms = clip.durationMs;
    phase = "review";
    return clip;
  }

  async function send() {
    if (phase !== "recording" && phase !== "review") return;
    silence();
    const c = await stop();
    if (!c || gone) return;
    phase = "sending";
    try {
      await onsend(c);
      onclose();
    } catch (e) {
      phase = "review";
      ui.toast("error", errorText(e));
    }
  }

  // ---------- Réécoute ----------
  let ctx: AudioContext | null = null;
  let node: AudioBufferSourceNode | null = null;
  let buffer: AudioBuffer | null = null;
  let playing = $state(false);
  let progress = $state(0);
  let raf = 0;

  async function listen(from = progress >= 1 ? 0 : progress) {
    if (!clip) return;
    pause();
    if (!buffer) {
      // 24 kHz : bien assez pour une voix, deux fois moins de mémoire.
      buffer = await new OfflineAudioContext(1, 1, 24_000).decodeAudioData(clip.bytes.slice().buffer as ArrayBuffer);
      if (gone) return;
    }
    ctx ??= new AudioContext();
    const sink = ctx as AudioContext & { setSinkId?(id: string): Promise<void> };
    const s = core.settings;
    if (s?.outputDeviceId) await sink.setSinkId?.(s.outputDeviceId).catch(() => {});
    if (gone || !ctx) return;
    const src = new AudioBufferSourceNode(ctx, { buffer });
    src.connect(new GainNode(ctx, { gain: Math.min(1, s?.outputVolume ?? 1) })).connect(ctx.destination);
    const start = ctx.currentTime - from * buffer.duration;
    src.start(0, from * buffer.duration);
    node = src;
    playing = true;
    const tick = () => {
      if (node !== src || !ctx || !buffer) return;
      progress = Math.min(1, (ctx.currentTime - start) / buffer.duration);
      if (progress >= 1) {
        pause();
        progress = 0;
        return;
      }
      raf = requestAnimationFrame(tick);
    };
    tick();
  }
  function pause() {
    cancelAnimationFrame(raf);
    node?.stop();
    node = null;
    playing = false;
  }
  function silence() {
    pause();
    void ctx?.close();
    ctx = null;
    buffer = null;
    progress = 0;
  }
  const play = () => (playing ? pause() : void listen().catch(() => ui.toast("error", "La réécoute n'a pas pu démarrer.")));

  function key(e: KeyboardEvent) {
    if (e.key === "Escape") {
      e.preventDefault();
      onclose();
    } else if (e.key === "Enter" && !(e.target as HTMLElement).closest("button")) {
      e.preventDefault();
      void send();
    }
  }
  const left = $derived(MAX_MS - ms);
</script>

<svelte:document onvisibilitychange={hidden} />

<!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
<div class="rec" bind:this={root} role="group" aria-label="Message vocal" tabindex="-1" onkeydown={key}>
  {#if !holding}
    <button type="button" class="ib" aria-label="Annuler l'enregistrement" use:tooltip={"Annuler"} onclick={onclose}><Trash2 size={20} /></button>
  {/if}
  {#if phase === "asking" || phase === "opening"}
    <span class="opening" role="status"><Spinner size={18} /> Ouverture du micro…</span>
  {:else}
    {#if clip}
      <button type="button" class="ib" disabled={phase === "sending"} aria-label={playing ? "Mettre en pause" : "Réécouter"} use:tooltip={playing ? "Pause" : "Réécouter"} onclick={play}>{#if playing}<Pause size={20} />{:else}<Play size={20} />{/if}</button>
      <Waveform bars={LIVE} peaks={clip.peaks} {progress} text={clock(progress * ms)} onseek={(at) => void listen(at)} />
    {:else}
      <span class="dot" aria-hidden="true"></span>
      <Waveform bars={LIVE} peaks={live} />
    {/if}
    <span class="time tabular" class:low={!clip && left < 30_000} role="timer" aria-label="Durée">{clock(playing ? progress * ms : ms)}</span>
    {#if holding}
      <span class="hint" style:transform="translateX({held!.dx / 2}px)" style:opacity={1 + held!.dx / 120}><ChevronLeft size={16} />Glisse pour annuler</span>
    {:else}
    {#if !clip}
      <button type="button" class="ib" disabled={phase !== "recording"} aria-label="Arrêter pour réécouter" use:tooltip={"Arrêter et réécouter"} onclick={() => void stop()}><Square size={18} fill="currentColor" /></button>
    {/if}
    <button type="button" class="ib go" disabled={phase === "sending"} aria-label="Envoyer le message vocal" use:tooltip={"Envoyer"} onclick={() => void send()}>
      {#if phase === "sending"}<Spinner size={18} />{:else}<Send size={18} />{/if}
    </button>
    {/if}
  {/if}
</div>

<style>
  .rec {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 56px;
    padding: 0 8px;
    outline: none;
    animation: fade var(--t-mid) var(--ease);
  }
  .ib {
    flex: none;
    width: 40px;
    height: 40px;
    display: flex;
    align-items: center;
    justify-content: center;
    border-radius: var(--r-8);
    color: var(--interactive-normal);
    transition: background-color var(--t-fast) var(--ease);
  }
  .ib:hover:not(:disabled) {
    color: var(--interactive-hover);
  }
  .go {
    background: var(--accent);
    color: var(--white);
  }
  .go:hover:not(:disabled) {
    background: var(--accent-hover);
    color: var(--white);
  }
  .dot {
    flex: none;
    width: 10px;
    height: 10px;
    margin: 0 15px;
    border-radius: 50%;
    background: var(--danger);
    animation: beat 1.4s ease-in-out infinite;
  }
  .time {
    flex: none;
    min-width: 44px;
    text-align: right;
    font-size: var(--fs-14);
    color: var(--text-normal);
  }
  .low {
    color: var(--danger-text);
  }
  .hint {
    flex: none;
    display: flex;
    align-items: center;
    gap: 4px;
    padding-right: 8px;
    font-size: var(--fs-14);
    color: var(--text-muted);
  }
  .opening {
    display: flex;
    align-items: center;
    gap: 10px;
    font-size: var(--fs-14);
    color: var(--text-muted);
  }
  @keyframes beat {
    50% {
      opacity: 0.35;
    }
  }
  @keyframes fade {
    from {
      opacity: 0;
    }
  }
</style>
