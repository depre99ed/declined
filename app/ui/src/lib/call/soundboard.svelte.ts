// Table de sons : ce que chacun joue dans l'appel, avec MA copie du son et au volume que j'ai choisi.
import type * as T from "../api/types";
import { core, errorText } from "../state/core.svelte";
import { ui } from "../state/ui.svelte";
import { call } from "./call.svelte";
import { sounds } from "./sounds";
import { mySounds } from "../state/mySounds.svelte";

export interface BoardSound {
  id: T.Id;
  name: string;
  emoji: string;
  /** 0 à 1. */
  volume: number;
  url?: string;
  /** Pas encore arrivé chez moi. */
  missing: boolean;
}

const NOTE = "🔊";
/** Mêmes identifiants que dans le cœur (`engine/sounds.rs`). */
export const BUILTIN: BoardSound[] = (
  [
    ["goutte", "Goutte", "💧"],
    ["ressort", "Ressort", "🌀"],
    ["victoire", "Victoire", "🎉"],
    ["rate", "Raté", "😬"],
    ["suspense", "Suspense", "🥁"],
    ["grillons", "Grillons", "🦗"],
  ] as const
).map(([id, name, emoji]) => ({ id: `builtin:${id}`, name, emoji, volume: 1, missing: false }));

/** Mes sons, joués avec « mine:<empreinte> ». */
export const mineSounds = (): BoardSound[] => mySounds.list.map((s) => ({ id: `mine:${s.id}`, name: s.name, emoji: s.emoji ?? NOTE, volume: s.volume / 100, url: s.url, missing: false }));

export const soundsOf = (s: T.Server | undefined): BoardSound[] =>
  [...(s?.sounds ?? [])].sort((a, b) => a.createdAt - b.createdAt).map((x) => ({ id: x.id, name: x.name, emoji: x.emoji ?? NOTE, volume: x.volume / 100, url: x.audio?.url, missing: !x.audio }));

/** Sons superposés par personne : au-delà, le plus ancien s'arrête. Le cœur limite aussi les rafales. */
const LAYERS = 8;
const MARK_MS = 2500;

class Soundboard {
  /** Marque sur la vignette de la personne qui joue. */
  marks = $state<Record<T.Id, { emoji: string; name: string; n: number }>>({});
  /** Écoute en cours, avant l'envoi. */
  preview = $state<T.Id | null>(null);
  private playing = new Map<string, (() => void)[]>();
  private n = 0;

  find(id: T.Id, server = call.server): BoardSound | undefined {
    return BUILTIN.find((s) => s.id === id) ?? mineSounds().find((s) => s.id === id) ?? soundsOf(server).find((s) => s.id === id);
  }

  /** Pourquoi je ne peux pas en jouer, sinon null. */
  get blocked(): string | null {
    if (!core.call) return "Rejoins un appel pour jouer un son.";
    if (ui.deafened) return "Réactive ton casque pour jouer un son.";
    if (call.mine?.serverMute) return "Un modérateur a coupé ton micro dans ce salon.";
    if (ui.micMuted) return "Réactive ton micro pour jouer un son.";
    if (call.server && !core.canIn(call.channelId, "SPEAK")) return "Tu n'as pas la permission de parler dans ce salon.";
    return null;
  }

  async play(id: T.Id) {
    if (this.blocked) return;
    this.stop("écoute");
    try {
      await core.backend.playSound({ soundId: id });
    } catch (e) {
      ui.toast("error", errorText(e));
    }
  }

  onSound(channelId: T.Id, userId: T.Id, soundId: T.Id, heard?: T.HeardSound) {
    if (core.call?.channelId !== channelId) return;
    // Son perso : le sien arrive avec ce qu'il faut pour le jouer.
    const s: BoardSound | undefined = heard
      ? { id: soundId, name: heard.entry ? "Son d'entrée" : "Son perso", emoji: heard.emoji ?? NOTE, volume: heard.volume / 100, url: heard.url, missing: false }
      : this.find(soundId);
    if (!s) return;
    const n = ++this.n;
    this.marks[userId] = { emoji: s.emoji, name: s.name, n };
    setTimeout(() => {
      if (this.marks[userId]?.n === n) delete this.marks[userId];
    }, MARK_MS);
    if (ui.deafened || call.isLocallyMuted(userId)) return;
    this.start(userId, s);
  }

  listen(s: BoardSound) {
    if (this.preview === s.id) return this.stop("écoute");
    this.start("écoute", s, true);
  }

  /** Les sons d'une même personne se superposent ; une écoute remplace la précédente. */
  private start(who: string, s: BoardSound, preview = false) {
    if (preview) this.stop(who);
    const set = core.settings;
    const gain = Math.min(1, set?.soundboardVolume ?? 0) * Math.min(1, s.volume) * Math.min(1, set?.outputVolume ?? 1);
    if (!gain || s.missing) return;
    if (preview) this.preview = s.id;
    let stop = () => {};
    const ended = () => {
      const l = this.playing.get(who);
      if (!l?.includes(stop)) return;
      this.playing.set(
        who,
        l.filter((x) => x !== stop),
      );
      if (preview) this.preview = null;
    };
    try {
      if (s.url) {
        const el = new Audio(s.url) as HTMLAudioElement & { setSinkId?(id: string): Promise<void> };
        el.volume = gain;
        if (set?.outputDeviceId) void el.setSinkId?.(set.outputDeviceId).catch(() => {});
        stop = () => {
          el.pause();
          el.removeAttribute("src");
        };
        el.onended = el.onerror = () => ended();
        el.play().catch(() => ended());
      } else {
        sounds.setSink(set?.outputDeviceId ?? null);
        stop = sounds.board(s.id.slice("builtin:".length), gain, () => ended());
      }
    } catch {
      return; // aucune sortie audio : la marque sur la vignette suffit
    }
    const l = [...(this.playing.get(who) ?? []), stop];
    while (l.length > LAYERS) l.shift()?.();
    this.playing.set(who, l);
  }

  private stop(who: string) {
    const all = this.playing.get(who) ?? [];
    this.playing.delete(who);
    if (who === "écoute") this.preview = null;
    for (const stop of all) stop();
  }

  /** Fin de l'appel, verrouillage. */
  silence() {
    for (const who of [...this.playing.keys()]) this.stop(who);
    this.marks = {};
  }
}

export const board = new Soundboard();
