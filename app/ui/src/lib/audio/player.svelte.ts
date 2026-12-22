// Lecture des messages vocaux : un seul à la fois, dans toute l'appli.
import { core } from "../state/core.svelte";
import { ui } from "../state/ui.svelte";

export const RATES = [1, 1.5, 2] as const;

class VoicePlayer {
  /** Pièce jointe en cours, ou en pause. */
  id = $state<string | null>(null);
  playing = $state(false);
  /** De 0 à 1. */
  progress = $state(0);
  rate = $state<number>(1);
  private el: HTMLAudioElement | null = null;
  private raf = 0;

  private open(id: string, url: string): HTMLAudioElement {
    if (this.el && this.id === id) return this.el;
    this.stop();
    const el = new Audio(url) as HTMLAudioElement & { setSinkId?(id: string): Promise<void> };
    const s = core.settings;
    if (s?.outputDeviceId) void el.setSinkId?.(s.outputDeviceId).catch(() => {});
    el.volume = Math.min(1, s?.outputVolume ?? 1);
    el.playbackRate = this.rate;
    el.onended = () => {
      this.playing = false;
      this.progress = 0;
      el.currentTime = 0;
    };
    el.onpause = () => (this.playing = false);
    el.onplay = () => {
      this.playing = true;
      this.follow();
    };
    el.onerror = () => {
      if (this.el !== el) return;
      this.stop();
      ui.toast("error", "Ce message vocal n'a pas pu être lu.");
    };
    this.el = el;
    this.id = id;
    return el;
  }

  private follow() {
    cancelAnimationFrame(this.raf);
    const tick = () => {
      const el = this.el;
      if (!el || !this.playing) return;
      if (Number.isFinite(el.duration) && el.duration) this.progress = el.currentTime / el.duration;
      this.raf = requestAnimationFrame(tick);
    };
    tick();
  }

  toggle(id: string, url: string) {
    const el = this.open(id, url);
    if (el.paused) void el.play().catch(() => {});
    else el.pause();
  }

  seek(id: string, url: string, at: number) {
    const el = this.open(id, url);
    const go = () => {
      if (this.el !== el || !Number.isFinite(el.duration)) return;
      el.currentTime = Math.max(0, Math.min(0.999, at)) * el.duration;
      this.progress = at;
    };
    if (el.readyState >= 1) go();
    else el.addEventListener("loadedmetadata", go, { once: true });
    if (el.paused) void el.play().catch(() => {});
  }

  nextRate() {
    this.rate = RATES[(RATES.indexOf(this.rate as 1) + 1) % RATES.length];
    if (this.el) this.el.playbackRate = this.rate;
  }

  /** `id` : seulement si c'est lui qui joue (sa vignette disparaît). */
  stop(id?: string) {
    if (id && id !== this.id) return;
    cancelAnimationFrame(this.raf);
    const el = this.el;
    this.el = null;
    this.id = null;
    this.playing = false;
    this.progress = 0;
    if (!el) return;
    el.onerror = el.onpause = el.onended = el.onplay = null;
    el.pause();
    el.removeAttribute("src");
    el.load();
  }
}

export const player = new VoicePlayer();
