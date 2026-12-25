// Partage d'écran du téléphone. Android filme et compresse, et le code natif envoie les images au moteur chiffré : elles ne
// passent pas par la page. Ici, on décide seulement du débit, de la définition et du moment des images clés.
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { ladder, type VideoPreset } from "./codecs";
import type { VideoSenderStats } from "./video";

/** Une définition plus haute n'est retentée qu'après ce délai. */
const UP_AFTER_MS = 6000;
const KEY_MIN_GAP_MS = 500;

/** Les mêmes gestes qu'un `VideoSender`, sans image à encoder ici. */
export class PhoneScreenSender {
  readonly stats: VideoSenderStats = { codec: "avc1", hardware: true, width: 0, height: 0, encoded: 0, skipped: 0, keys: 0, bitrate: 0, fps: 0 };
  previews = false; // personne ne reçoit d'image sans regarder
  readonly nextSeq = 0;
  private receivers = 0;
  private grant = { bps: 0, viewers: 0 };
  private plan: VideoPreset;
  private planAt = -1e9;
  private lastKey = -1e9;
  private lateKey: ReturnType<typeof setTimeout> | null = null;
  private sent = "";
  private stopped = false;
  private preset: (receivers: number) => VideoPreset;
  private text: boolean;
  private unlisten: Promise<() => void>;

  private constructor(preset: (receivers: number) => VideoPreset, text: boolean, onEnded: () => void) {
    this.preset = preset;
    this.text = text;
    this.plan = preset(1);
    this.unlisten = listen("phone-screen-end", () => !this.stopped && onEnded());
  }

  /** `null` : la personne a refusé, ou Android n'a pas pu. */
  static async open(preset: (receivers: number) => VideoPreset, text: boolean, onEnded: () => void): Promise<PhoneScreenSender | null> {
    const s = new PhoneScreenSender(preset, text, onEnded);
    const ok = await invoke<boolean>("phone_screen", { plan: { ...s.message(false), maintenant: Math.round(performance.now() * 1000) } }).catch(() => false);
    if (ok) return s;
    s.stopped = true;
    void s.unlisten.then((f) => f());
    return null;
  }

  private message(key: boolean) {
    const p = this.plan;
    return { large: p.width, haut: p.height, ips: p.fps, debit: p.bitrate, regarde: this.grant.viewers > 0 && this.grant.bps > 0, cle: key };
  }

  private tell(key = false) {
    if (this.stopped) return;
    const m = this.message(key);
    const same = JSON.stringify(m);
    if (!key && same === this.sent) return;
    this.sent = JSON.stringify({ ...m, cle: false });
    Object.assign(this.stats, { width: m.large, height: m.haut, fps: m.ips, bitrate: m.regarde ? m.debit : 0 });
    void invoke("phone_screen_set", { plan: m }).catch(() => {});
  }

  get wish(): number {
    return this.receivers ? this.preset(this.receivers).bitrate : 0;
  }

  setGrant(bps: number, viewers: number) {
    this.grant = { bps, viewers };
    if (bps) {
      const now = performance.now();
      const p = ladder("screen", this.text, this.preset(this.receivers), bps, this.plan);
      const up = p.height > this.plan.height || p.fps > this.plan.fps;
      // Chaque changement de définition refait l'encodeur ; un débit presque égal ne vaut pas une demande.
      if (up && now - this.planAt < UP_AFTER_MS) this.plan = { ...this.plan, bitrate: p.bitrate };
      else if (p.height !== this.plan.height || p.fps !== this.plan.fps) {
        this.planAt = now;
        this.plan = p;
      } else if (Math.abs(p.bitrate - this.plan.bitrate) > this.plan.bitrate * 0.08) this.plan = p;
    }
    this.tell();
  }

  requestKey() {
    const wait = KEY_MIN_GAP_MS - (performance.now() - this.lastKey);
    if (wait > 0) {
      this.lateKey ??= setTimeout(() => ((this.lateKey = null), this.requestKey()), wait);
      return;
    }
    this.lastKey = performance.now();
    this.stats.keys++;
    this.tell(true);
  }

  setReceivers(n: number) {
    this.receivers = n;
  }

  setPreset(preset: (receivers: number) => VideoPreset, text: boolean) {
    this.preset = preset;
    this.text = text;
    this.plan = preset(Math.max(1, this.receivers));
    this.planAt = -1e9;
    this.tell(true);
  }

  stop() {
    if (this.stopped) return;
    this.stopped = true;
    if (this.lateKey) clearTimeout(this.lateKey);
    void this.unlisten.then((f) => f());
    void invoke("phone_screen_set", { plan: null }).catch(() => {});
  }
}

/** Ce que je vois de mon propre partage : filmer l'écran où il s'affiche ferait un tunnel sans fin. */
export function selfCard(): MediaStream {
  const c = document.createElement("canvas");
  [c.width, c.height] = [640, 360];
  const g = c.getContext("2d")!;
  g.fillStyle = "#111214";
  g.fillRect(0, 0, 640, 360);
  g.fillStyle = "#dbdee1";
  g.font = "500 28px sans-serif";
  g.textAlign = "center";
  g.fillText("Tu partages ton écran", 320, 172);
  g.fillStyle = "#949ba4";
  g.font = "400 20px sans-serif";
  g.fillText("Declined y apparaît en noir", 320, 208);
  return c.captureStream(1);
}
