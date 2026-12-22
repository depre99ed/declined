// Participants simulés pour l'interface dans un navigateur (MockBackend) : chacun dessine une scène
// dans un canvas, encodée par le MÊME VideoSender que la vraie caméra. Aucun son.
// Jamais chargé dans l'appli réelle (seul mock.ts l'importe).
import { HEADER_LEN, MEDIA, buildFrame, parseFrame, parseKeyRequest, type VideoKind } from "./frame";
import { cameraPreset, screenPreset } from "./codecs";
import { VideoSender } from "./video";

/** Les identifiants de démonstration (« u_zephyr ») ne sont pas des empreintes : 32 octets UTF-8 complétés par des zéros. */
export function demoIdBytes(id: string): Uint8Array {
  const out = new Uint8Array(32);
  out.set(new TextEncoder().encode(id).subarray(0, 32));
  return out;
}
export function demoIdFrom(b: Uint8Array): string {
  const end = b.indexOf(0);
  return new TextDecoder().decode(end < 0 ? b : b.subarray(0, end));
}

function drawCamera(c: CanvasRenderingContext2D, t: number, hue: number) {
  const { width: w, height: h } = c.canvas;
  c.fillStyle = `hsl(${hue} 18% 16%)`;
  c.fillRect(0, 0, w, h);
  c.fillStyle = `hsl(${hue} 22% 24%)`;
  c.fillRect(w * 0.08, h * 0.1, w * 0.26, h * 0.5);
  c.fillStyle = `hsl(${(hue + 40) % 360} 35% 62%)`;
  c.fillRect(w * 0.1, h * 0.13, w * 0.22, h * 0.44);
  const x = w * 0.55 + Math.sin(t / 1300) * w * 0.02;
  const y = h * 0.46 + Math.sin(t / 900) * h * 0.012;
  c.fillStyle = `hsl(${(hue + 180) % 360} 22% 34%)`;
  c.beginPath();
  c.ellipse(x, h * 1.05, w * 0.2, h * 0.36, 0, 0, 7);
  c.fill();
  c.fillStyle = "hsl(24 34% 62%)";
  c.beginPath();
  c.ellipse(x, y, h * 0.15, h * 0.19, 0, 0, 7);
  c.fill();
  c.fillStyle = `hsl(${hue} 20% 14%)`;
  c.beginPath();
  c.ellipse(x, y - h * 0.09, h * 0.165, h * 0.13, 0, Math.PI, 0);
  c.fill();
}

const LINES = Array.from({ length: 26 }, (_, i) => [((i * 7) % 5) * 22, 90 + ((i * 53) % 260)]);
function drawScreen(c: CanvasRenderingContext2D, t: number) {
  const { width: w, height: h } = c.canvas;
  c.fillStyle = "#17181b";
  c.fillRect(0, 0, w, h);
  c.fillStyle = "#212327";
  c.fillRect(0, 0, w, 40);
  c.fillRect(0, 40, 220, h);
  c.font = "500 16px sans-serif";
  c.fillStyle = "#c9ccd1";
  c.fillText("Carte de la randonnée.txt", 240, 26);
  const off = (t / 40) % 26;
  LINES.forEach(([x, len], i) => {
    const y = 80 + ((i * 26 - off + 676) % 676);
    c.fillStyle = i % 6 === 0 ? "#7f8894" : "#4a4f58";
    c.fillRect(260 + x, y, len * 1.6, 10);
  });
  c.fillStyle = "#e6e7ea";
  c.fillRect(260 + ((t / 30) % 600), h - 60, 3, 22);
}

interface DemoPeer {
  userId: string;
  video: boolean;
  streaming: boolean;
  directUnavailable?: boolean;
}

class Source {
  readonly sender: VideoSender;
  private timer: ReturnType<typeof setInterval>;
  private track: MediaStreamTrack;
  constructor(kind: VideoKind, hue: number, emit: (f: Uint8Array) => void) {
    const cv = document.createElement("canvas");
    cv.width = kind === "camera" ? 640 : 1280;
    cv.height = kind === "camera" ? 360 : 720;
    const c = cv.getContext("2d")!;
    const draw = () => (kind === "camera" ? drawCamera(c, performance.now(), hue) : drawScreen(c, performance.now()));
    draw();
    this.timer = setInterval(draw, 66);
    this.track = cv.captureStream(15).getVideoTracks()[0];
    this.sender = new VideoSender({
      track: this.track,
      kind,
      preset: kind === "camera" ? cameraPreset : (n) => screenPreset("720p30", n),
      emit: (type, key, ts, payload) => emit(buildFrame({ type, key, ts, payload })),
      onDead: () => {},
    });
  }
  stop() {
    clearInterval(this.timer);
    this.sender.stop();
    this.track.stop();
  }
}

export class DemoPeers {
  private sources = new Map<string, Source>();
  private handlers = new Set<(f: Uint8Array) => void>();
  private peers: DemoPeer[] = [];
  private sharingSince = 0;
  /** Spectateurs imposés (window.__declinedMock.viewers) ; null : ils arrivent un par un, comme en vrai. */
  viewers: string[] | null = null;
  /** Chemin affiché : 0 en direct, 16 par un relais, 48 par un relais et par Tor (bits de parseReport). */
  path = 0;

  /** Appelé à chaque changement du salon ; liste vide : tout s'arrête. */
  update(peers: DemoPeer[]) {
    this.peers = peers;
    const want = new Set<string>();
    for (const p of peers) {
      if (p.video) want.add(`camera:${p.userId}`);
      if (p.streaming) want.add(`screen:${p.userId}`);
    }
    for (const [k, s] of this.sources) {
      if (want.has(k)) continue;
      s.stop();
      this.sources.delete(k);
    }
    for (const k of want) {
      if (this.sources.has(k)) continue;
      const [kind, userId] = k.split(":") as [VideoKind, string];
      const id = demoIdBytes(userId);
      const hue = [...userId].reduce((a, ch) => (a * 31 + ch.charCodeAt(0)) % 360, 7);
      const s = new Source(kind, hue, (f) => {
        const out = new Uint8Array(32 + f.length);
        out.set(id);
        out.set(f, 32);
        for (const h of this.handlers) h(out);
      });
      s.sender.setReceivers(Math.max(1, peers.length));
      this.sources.set(k, s);
    }
  }

  subscribe(h: (f: Uint8Array) => void): () => void {
    this.handlers.add(h);
    return () => this.handlers.delete(h);
  }

  /** Mesures de liaison inventées, au format du vrai cœur (voir parseReport). */
  private report(wish: Uint8Array) {
    const p = new Uint8Array(15 + 39 * this.peers.length);
    const sharing = new DataView(wish.buffer, wish.byteOffset).getUint32(4) > 0;
    this.sharingSince = sharing ? this.sharingSince || Date.now() : 0;
    const after = Date.now() - this.sharingSince;
    p.set(wish.subarray(0, 8));
    new DataView(p.buffer).setUint32(8, 40_000);
    p.set([1, 1, 1], 12);
    this.peers.forEach((x, i) => {
      p.set(demoIdBytes(x.userId), 15 + 39 * i);
      p[15 + 39 * i + 33] = x.directUnavailable ? 0 : 22 + 7 * i + Math.round(Math.random() * 3);
      const sees = sharing && !x.directUnavailable && (this.viewers ? this.viewers.includes(x.userId) : after > 2000 * (i + 1));
      p[15 + 39 * i + 38] = this.path | (x.directUnavailable ? 0 : sees ? 9 : 1);
    });
    const out = new Uint8Array(32 + HEADER_LEN + p.length);
    out.set(buildFrame({ type: MEDIA.local, key: false, ts: 0, payload: p }), 32);
    for (const h of this.handlers) h(out);
  }

  /** Trame envoyée par l'interface : seules les demandes d'image clé et de mesures concernent la simulation. */
  onFrame(b: Uint8Array) {
    const f = parseFrame(b);
    if (f?.type === MEDIA.local) this.report(f.payload);
    if (f?.type !== MEDIA.control) return;
    const q = parseKeyRequest(f.payload);
    if (!q) return;
    const kind = q.media === MEDIA.camera ? "camera" : "screen";
    for (const [k, s] of this.sources) if (k.startsWith(kind) && (!q.target || k === `${kind}:${demoIdFrom(q.target)}`)) s.sender.requestKey();
  }
}
