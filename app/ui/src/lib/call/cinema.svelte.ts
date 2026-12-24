// Cinéma : la vidéo de l'appel chez moi (fichier, téléchargement, volume) et ce que les autres en font.
// Vit ici et non dans l'écran : le téléchargement continue quand on regarde ailleurs.
import type * as T from "../api/types";
import { core, errorText } from "../state/core.svelte";
import { ui } from "../state/ui.svelte";
import { clock } from "../util/format";

const VOLUME_KEY = "declined.filmVolume";
/** Au-delà, on demande avant de télécharger. */
const AUTO_MAX = 4 * 2 ** 30;
export const UNREADABLE = "Declined ne lit pas cette vidéo (les MKV et AVI ne passent pas) : choisis un MP4 (H.264), un WebM ou un MOV.";

/** Ce que l'appli sait afficher (même liste que le cœur). */
const PLAYABLE = ["video/mp4", "video/webm", "video/quicktime"];
export const knownFormat = (mime: string) => PLAYABLE.includes(mime);

/** Essaie de lire le début d'une vidéo, sans son ni image à l'écran. */
export function playable(url: string): Promise<boolean> {
  return new Promise((resolve) => {
    const v = document.createElement("video");
    const done = (ok: boolean) => {
      clearTimeout(late);
      v.onloadeddata = v.onerror = null;
      v.removeAttribute("src");
      v.load();
      resolve(ok);
    };
    const late = setTimeout(() => done(false), 20_000);
    v.muted = true;
    v.preload = "auto";
    v.onloadeddata = () => done(v.videoWidth > 0); // 0 : le son seul se lit, pas l'image
    v.onerror = () => done(false);
    v.src = url;
  });
}

class Cinema {
  /** La pièce jointe du film, une fois trouvée dans la conversation. */
  file = $state.raw<T.Attachment | null>(null);
  volume = $state(Math.min(1, Math.max(0, Number(localStorage.getItem(VOLUME_KEY) ?? 0.8))));
  /** « Camille a mis en pause », le temps de le lire. */
  notice = $state("");
  /** La liste des personnes reste ouverte. */
  people = $state(false);
  private last: T.FilmView | null = null;
  private channel: T.Id | null = null;
  private retry: ReturnType<typeof setTimeout> | null = null;
  private noticeTimer: ReturnType<typeof setTimeout> | null = null;
  private told = -1;
  private asked = false;

  readonly percent = $derived(this.file?.state === "available" ? 100 : Math.floor((this.file?.progress ?? 0) * 100));

  setVolume(v: number) {
    this.volume = v;
    localStorage.setItem(VOLUME_KEY, String(v));
  }

  /** À chaque nouvel état de l'appel. */
  sync(film: T.FilmView | null, channel: T.Id | null) {
    const before = this.last;
    this.last = film;
    this.channel = channel;
    if (!film || !channel) return this.clear();
    const changed = before?.attachmentId !== film.attachmentId;
    if (changed) {
      this.clear();
      this.last = film;
      this.channel = channel;
      void this.find();
    }
    if (before && before.order !== film.order) this.say(film, before, changed);
    else if (!before && !core.isMe(film.by)) this.say(film, null, true);
    if (before && !before.joined && film.joined) {
      this.told = -1;
      this.asked = false;
    }
    if (before?.joined && !film.joined && this.file?.state === "downloading") core.backend.cancelTransfer({ attachmentId: this.file.id }).catch(() => {});
    this.advance();
  }

  onEvent(e: T.CoreEvent) {
    const film = this.last;
    if (!film) return;
    if (e.type === "transfer.progress" && e.attachmentId === film.attachmentId && this.file) {
      // Un envoi en cours chez moi (« available ») ne change pas ce que j'ai.
      if (this.file.state !== "available") {
        this.file = { ...this.file, progress: e.progress, state: e.state };
        if (e.state === "available") void this.find();
        else this.advance();
      }
    } else if ((e.type === "message.created" || e.type === "message.updated") && e.message.id === film.messageId) this.take(e.message);
    else if (e.type === "message.deleted" && e.messageId === film.messageId) this.file = null;
  }

  download() {
    if (!this.file) return;
    this.asked = true;
    core.backend.downloadAttachment({ attachmentId: this.file.id }).catch((e) => ui.toast("error", errorText(e)));
  }

  /** Vrai : trop gros pour partir sans qu'on le demande. */
  get tooBig() {
    return !!this.file && this.file.size > AUTO_MAX && this.file.state !== "available" && this.file.state !== "downloading" && !this.asked;
  }

  get readable() {
    return !this.file || knownFormat(this.file.mime);
  }

  private async find() {
    const film = this.last;
    const channel = this.channel;
    if (this.retry) clearTimeout(this.retry);
    if (!film || !channel) return;
    try {
      const page = await core.backend.getMessagesAround({ channelId: channel, messageId: film.messageId, limit: 2 });
      const m = page.messages.find((m) => m.id === film.messageId);
      if (this.last?.attachmentId !== film.attachmentId) return;
      if (m) return this.take(m);
    } catch {
      // Le message n'est pas encore arrivé.
    }
    if (this.last?.attachmentId === film.attachmentId) this.retry = setTimeout(() => void this.find(), 2000);
  }

  private take(m: T.Message) {
    const a = m.attachments.find((a) => a.id === this.last?.attachmentId);
    if (!a) return;
    this.file = a;
    this.advance();
  }

  /** Télécharge ce qu'il faut et dit aux autres où j'en suis (par pas de 5 %). */
  private advance() {
    const film = this.last;
    const f = this.file;
    if (!film?.joined || !f || !this.readable) return; // illisible : rien à télécharger
    if ((f.state === "waiting_peer" || f.state === "failed") && !this.asked && f.size <= AUTO_MAX) this.download();
    const pct = this.percent === 100 ? 100 : this.percent - (this.percent % 5);
    const mine = film.viewers.find((v) => core.isMe(v.userId))?.percent;
    if (pct === this.told && mine === pct) return;
    this.told = pct;
    if (mine !== pct) core.backend.filmReady({ attachmentId: f.id, percent: pct }).catch(() => {});
  }

  private say(film: T.FilmView, before: T.FilmView | null, newFilm: boolean) {
    const who = core.isMe(film.by) ? null : core.displayName(film.by);
    const what = newFilm ? "lancé un film" : before!.playing !== film.playing ? (film.playing ? "lancé la lecture" : "mis en pause") : `avancé à ${clock(film.positionMs)}`;
    this.notice = who ? `${who} a ${what}` : `Tu as ${what}`;
    if (this.noticeTimer) clearTimeout(this.noticeTimer);
    this.noticeTimer = setTimeout(() => (this.notice = ""), 2500);
  }

  private clear() {
    if (this.retry) clearTimeout(this.retry);
    this.retry = null;
    this.file = null;
    this.last = null;
    this.told = -1;
    this.asked = false;
    this.notice = "";
    this.people = false;
  }

  // ---------- Commandes ----------
  order(playing: boolean, positionMs: number) {
    const f = this.last;
    if (f) core.backend.filmState({ attachmentId: f.attachmentId, playing, positionMs: Math.max(0, Math.round(positionMs)) }).catch((e) => ui.toast("error", errorText(e)));
  }
  join(on: boolean) {
    const f = this.last;
    if (f) core.backend.filmJoin({ attachmentId: f.attachmentId, join: on }).catch((e) => ui.toast("error", errorText(e)));
  }
}

export const cinema = new Cinema();
