<!-- S'enregistrer quelques secondes et comparer : avec et sans suppression du bruit, et la voix modifiée. En mémoire seulement, effacé en quittant la page. -->
<script lang="ts">
  import { core } from "../../state/core.svelte";
  import { clean, disguise, Player, record } from "../../call/denoise/compare";
  import { mediaError } from "../../call/errors";
  import { VOICE_MODES } from "../../call/voiceModes";
  import Button from "../ui/Button.svelte";

  const SECONDS = 8;
  type Step = "idle" | "opening" | "recording" | "working" | "ready";
  let step = $state<Step>("idle");
  let progress = $state(0);
  let heard = $state<0 | 1 | 2>(1);
  let playing = $state(false);
  let quiet = $state(false);
  let error = $state<string | null>(null);

  let raw: Float32Array<ArrayBuffer> | null = null;
  let player: Player | null = null;
  let stopRecording: AbortController | null = null;
  let frame = 0;
  let turn = 0; // une action plus récente annule la précédente

  const mode = $derived(core.settings?.noiseSuppression === "standard" ? "standard" : "strong");
  const voice = $derived(core.settings?.voiceChange ?? "off");
  const voiceName = $derived(VOICE_MODES.find((m) => m.value === voice)?.label ?? "");
  const modeName = $derived(mode === "standard" ? "standard" : "forte");

  function erase() {
    turn++;
    cancelAnimationFrame(frame);
    stopRecording?.abort();
    stopRecording = null;
    player?.clear();
    player = null;
    raw?.fill(0);
    raw = null;
    playing = false;
    progress = 0;
    step = "idle";
  }
  $effect(() => erase);

  async function start() {
    erase();
    const me = turn;
    error = null;
    step = "opening";
    const s = core.settings!;
    let stream: MediaStream | null = null;
    try {
      // Mêmes réglages du micro que pendant un appel.
      stream = await navigator.mediaDevices.getUserMedia({
        audio: { deviceId: s.inputDeviceId ? { exact: s.inputDeviceId } : undefined, echoCancellation: s.echoCancellation, noiseSuppression: false, autoGainControl: true, channelCount: 1 },
      });
      if (me !== turn) return;
      step = "recording";
      stopRecording = new AbortController();
      let top = 0;
      const got = await record(stream, SECONDS, stopRecording.signal, (done, level) => {
        progress = done;
        top = Math.max(top, level);
      });
      if (me !== turn) return void got.fill(0);
      quiet = top < 0.003;
      if (got.length < 24000) return erase(); // moins d'une demi-seconde : rien à comparer
      raw = got;
      await prepare();
    } catch (e) {
      if (me !== turn) return;
      erase();
      error = e instanceof DOMException ? (mediaError("mic", e)?.message ?? null) : "Le test n'a pas pu se faire. Réessaie.";
      console.error("[bruit] test", e);
    } finally {
      stream?.getTracks().forEach((t) => t.stop());
    }
  }

  async function prepare() {
    if (!raw) return;
    const me = turn;
    step = "working";
    const cleaned = await clean(raw, mode);
    if (me !== turn || !raw) return void cleaned.fill(0);
    player?.stop();
    // Comme dans un appel : la voix est modifiée après la suppression du bruit.
    const other = voice === "off" ? null : disguise(core.settings?.noiseSuppression === "off" ? raw : cleaned, voice);
    if (other) heard = 2;
    else if (heard === 2) heard = 1;
    player = new Player([raw, cleaned, ...(other ? [other] : [])], () => (playing = false));
    step = "ready";
    await play();
  }

  // Le niveau choisi juste au-dessus change : on recalcule le même enregistrement.
  let shown: string | null = null;
  $effect(() => {
    const m = `${mode} ${voice}`;
    if (shown !== null && shown !== m && raw) {
      playing = false;
      player?.stop();
      prepare().catch(() => (error = "Le test n'a pas pu se faire. Réessaie."));
    }
    shown = m;
  });

  async function play() {
    if (!player) return;
    playing = true;
    await player.play(heard, core.settings?.outputDeviceId ?? null, core.settings?.outputVolume ?? 1);
    cancelAnimationFrame(frame);
    const tick = () => {
      if (!playing || !player) return;
      progress = player.progress;
      frame = requestAnimationFrame(tick);
    };
    tick();
  }
  function stop() {
    player?.stop();
    playing = false;
  }
  function choose(v: 0 | 1 | 2) {
    heard = v;
    if (playing) player?.choose(v);
    else void play();
  }
</script>

<div class="nt">
  <div class="line">
    {#if step === "recording"}
      <Button size="lg" variant="secondary" onclick={() => stopRecording?.abort()}>Terminer</Button>
    {:else if step === "ready"}
      <Button size="lg" onclick={() => (playing ? stop() : play())}>{playing ? "Arrêter" : "Réécouter"}</Button>
      <Button size="lg" variant="secondary" onclick={start}>Recommencer</Button>
    {:else}
      <Button size="lg" variant="secondary" loading={step !== "idle"} onclick={start}>Enregistrer un essai</Button>
    {/if}
    <div class="track" role="progressbar" aria-label={step === "recording" ? "Enregistrement" : "Lecture"} aria-valuemin="0" aria-valuemax="100" aria-valuenow={Math.round(progress * 100)}>
      <span style:transform="scaleX({step === 'recording' || playing ? progress : 0})"></span>
    </div>
  </div>
  {#if step === "ready"}
    <div class="pick" role="group" aria-label="Version écoutée">
      {#each [...(voice === "off" ? [] : [{ v: 2 as const, l: voice === "report" ? voiceName : `Voix ${voiceName.toLowerCase()}` }]), { v: 1 as const, l: `Avec suppression ${modeName}` }, { v: 0 as const, l: "Sans suppression" }] as o (o.v)}
        <button type="button" aria-pressed={heard === o.v} onclick={() => choose(o.v)}>{o.l}</button>
      {/each}
    </div>
  {/if}
  <p role="status">
    {#if step === "recording"}Parle normalement, et tape au clavier en même temps.
    {:else if step === "ready" && quiet}Presque rien n'a été capté. Vérifie le micro choisi et son volume.
    {:else if step === "ready"}Change de version pendant l'écoute pour entendre la différence.
    {:else}Enregistre {SECONDS} secondes, puis compare avec et sans suppression, et avec ta voix modifiée si tu en as choisi une. L'essai reste en mémoire et s'efface quand tu quittes la page.{/if}
  </p>
  {#if error}<p class="err" role="alert">{error}</p>{/if}
</div>

<style>
  .nt {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .line {
    display: flex;
    align-items: center;
    gap: 12px;
  }
  .track {
    flex: 1;
    height: 4px;
    border-radius: 2px;
    background: var(--interactive-muted);
    overflow: hidden;
  }
  .track span {
    display: block;
    height: 100%;
    background: var(--accent);
    transform-origin: left;
  }
  .pick {
    display: grid;
    grid-auto-flow: column;
    grid-auto-columns: 1fr;
    gap: 4px;
    padding: 4px;
    border-radius: var(--r-8);
    background: var(--bg-card);
  }
  .pick button {
    padding: 8px 12px;
    text-align: center;
    border-radius: var(--r-4);
    font-size: var(--fs-14);
    font-weight: 500;
    color: var(--interactive-normal);
  }
  .pick button:hover {
    color: var(--text-normal);
  }
  .pick button[aria-pressed="true"] {
    background: var(--interactive-muted);
    color: var(--text-normal);
  }
  .pick button:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 1px;
  }
  p {
    font-size: var(--fs-14);
    line-height: calc(18px * var(--font-scale));
    color: var(--interactive-normal);
  }
  .err {
    color: var(--danger-text);
  }
</style>
