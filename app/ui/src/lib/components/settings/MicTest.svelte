<!-- Test du micro : barre de niveau en direct (capture 33). Rien n'est enregistré ni envoyé. -->
<script lang="ts">
  import { core } from "../../state/core.svelte";
  import Button from "../ui/Button.svelte";
  const N = 69;
  let running = $state(false);
  let level = $state(0);
  let error = $state<string | null>(null);
  let stop: (() => void) | null = null;

  async function start() {
    error = null;
    const s = core.settings!;
    let stream: MediaStream;
    try {
      stream = await navigator.mediaDevices.getUserMedia({
        audio: { deviceId: s.inputDeviceId ? { exact: s.inputDeviceId } : undefined, noiseSuppression: false, echoCancellation: s.echoCancellation, autoGainControl: false },
      });
    } catch (e) {
      const n = (e as DOMException).name;
      error = n === "NotAllowedError" ? "Windows refuse l'accès au micro. Vérifie Paramètres, Confidentialité, Microphone." : n === "NotFoundError" || n === "OverconstrainedError" ? "Aucun micro trouvé." : "Le micro est occupé par une autre appli.";
      return;
    }
    const ctx = new AudioContext();
    const src = ctx.createMediaStreamSource(stream);
    const an = ctx.createAnalyser();
    an.fftSize = 1024;
    src.connect(an);
    const buf = new Float32Array(an.fftSize);
    running = true;
    let raf = 0;
    const tick = () => {
      an.getFloatTimeDomainData(buf);
      let sum = 0;
      for (const v of buf) sum += v * v;
      const rms = Math.sqrt(sum / buf.length) * (core.settings?.inputVolume ?? 1);
      // De -60 dB (silence) à 0 dB (saturation).
      const v = Math.max(0, Math.min(1, (20 * Math.log10(rms || 1e-6) + 60) / 60));
      level = v > level ? v : level * 0.9 + v * 0.1;
      raf = requestAnimationFrame(tick);
    };
    tick();
    stop = () => {
      cancelAnimationFrame(raf);
      stream.getTracks().forEach((t) => t.stop());
      void ctx.close();
      running = false;
      level = 0;
      stop = null;
    };
  }
  $effect(() => () => stop?.());
</script>

<div class="mt">
  <Button size="lg" variant={running ? "secondary" : "primary"} onclick={() => (running ? stop?.() : start())}>{running ? "Arrêter le test" : "Test du micro"}</Button>
  <div class="bars" role="meter" aria-label="Niveau du micro" aria-valuemin="0" aria-valuemax="100" aria-valuenow={Math.round(level * 100)}>
    {#each { length: N } as _, i (i)}<span class={{ on: running && i / N < level }}></span>{/each}
  </div>
</div>
{#if error}<p role="alert">{error}</p>{:else if running && level < 0.05}<p class="q">Parle dans ton micro : la barre doit bouger.</p>{/if}

<style>
  .mt {
    display: flex;
    align-items: center;
    gap: 18px;
  }
  .bars {
    flex: 1;
    display: flex;
    justify-content: space-between;
    height: 24px;
  }
  .bars span {
    width: 4px;
    border-radius: 2px;
    background: var(--interactive-muted);
  }
  .bars .on {
    background: var(--status-online);
  }
  p {
    margin-top: 8px;
    font-size: var(--fs-14);
    color: var(--danger-text);
  }
  .q {
    color: var(--interactive-normal);
  }
</style>
