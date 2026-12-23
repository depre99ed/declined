// Partage d'écran par la coque : elle capture et met à la bonne taille, ici on remet les images et le son dans un
// MediaStream ordinaire. Le reste de l'appel (encodage, aperçu, qualité) ne voit aucune différence.
import { Channel, invoke } from "@tauri-apps/api/core";

const HEAD = 64;
const SLOT = (2560 * 1440 * 3) / 2;
const END = 999;
const RATE = 48_000;

export interface ScreenSource {
  id: string;
  kind: "screen" | "window";
  name: string;
  app: string;
  width: number;
  height: number;
  thumbnail: string | null;
  icon: string | null;
}
export interface ScreenSize {
  width: number;
  height: number;
  fps: number;
}
export interface NativeScreen {
  stream: MediaStream;
  resize(s: ScreenSize): void;
  /** Le son demandé n'a pas pu être capté. */
  silent: boolean;
}

interface SharedEvent {
  additionalData?: { for?: string; take?: number };
  getBuffer(): ArrayBuffer;
}
interface WebViewHost {
  addEventListener(t: "sharedbufferreceived", f: (e: SharedEvent) => void): void;
  removeEventListener(t: "sharedbufferreceived", f: (e: SharedEvent) => void): void;
  releaseBuffer(b: ArrayBuffer): void;
}
type Generator<T> = MediaStreamTrack & { writable: WritableStream<T> };
declare const MediaStreamTrackGenerator: { new (o: { kind: "video" }): Generator<VideoFrame>; new (o: { kind: "audio" }): Generator<AudioData> };

const host = () => (window as unknown as { chrome?: { webview?: WebViewHost } }).chrome?.webview;

export const listScreens = () => invoke<ScreenSource[]>("capture_sources");

let stopCurrent: (() => void) | null = null;
let takes = 0;

export async function openScreen(id: string, size: ScreenSize, audio: boolean): Promise<NativeScreen> {
  stopCurrent?.();
  const h = host();
  if (!h) throw new Error("Le partage d'écran n'est pas disponible ici.");
  const take = ++takes;
  let buffer: ArrayBuffer | null = null;
  let done = false;
  const video = new MediaStreamTrackGenerator({ kind: "video" });
  const sound = audio ? new MediaStreamTrackGenerator({ kind: "audio" }) : null;
  const vw = video.writable.getWriter();
  const aw = sound?.writable.getWriter();

  const received = (e: SharedEvent) => {
    if (e.additionalData?.for !== "capture" || e.additionalData.take !== take) return;
    buffer = e.getBuffer();
    new Uint32Array(buffer, 0, 3).fill(0); // images annoncées avant l'arrivée de la mémoire : leurs places sont libres
    h.removeEventListener("sharedbufferreceived", received);
  };
  h.addEventListener("sharedbufferreceived", received);

  /** `gone` : pourquoi le partage s'est arrêté tout seul. Une piste arrêtée ici ne le dit pas d'elle-même. */
  const stop = (gone: string | null) => {
    if (done) return;
    done = true;
    if (stopCurrent === quit) stopCurrent = null;
    // Avant de fermer la piste, qui s'annoncerait finie sans dire pourquoi.
    if (gone) video.dispatchEvent(new CustomEvent("ended", { detail: gone }));
    h.removeEventListener("sharedbufferreceived", received);
    void invoke("capture_stop", { take });
    void vw.close().catch(() => {});
    void aw?.close().catch(() => {});
    for (const t of [video, sound]) if (t) MediaStreamTrack.prototype.stop.call(t);
    if (buffer) h.releaseBuffer(buffer);
    buffer = null;
  };
  const quit = () => stop(null);
  // L'appel arrête un partage en arrêtant ses pistes, comme pour une caméra.
  video.stop = quit;

  const frames = new Channel<[number, number, number]>();
  frames.onmessage = ([slot, w, hgt]) => {
    if (slot === END) return stop(w ? `Ton partage s'est arrêté : Windows a coupé la capture (code ${(hgt >>> 0).toString(16).toUpperCase()}).` : id.startsWith("w:") ? "Ton partage s'est arrêté : la fenêtre s'est fermée." : "Ton partage s'est arrêté : cet écran n'est plus disponible.");
    if (done || !buffer) return;
    const flags = new Uint32Array(buffer, 0, 3);
    const data = new Uint8Array(buffer, HEAD + slot * SLOT, (w * hgt * 3) / 2);
    try {
      // La création copie les points : la place est aussitôt rendue.
      const f = new VideoFrame(data, { format: "NV12", codedWidth: w, codedHeight: hgt, timestamp: Math.round(performance.now() * 1000), colorSpace: { matrix: "bt709", primaries: "bt709", transfer: "bt709", fullRange: false } });
      if ((vw.desiredSize ?? 0) > 0) void vw.write(f).catch(() => f.close());
      else f.close();
    } finally {
      flags[slot] = 0;
    }
  };
  let heard = 0; // horloge du son : les blancs entre deux sons restent des blancs
  const samples = new Channel<ArrayBuffer>();
  samples.onmessage = (b) => {
    if (done || !aw) return;
    const data = new Float32Array(b);
    const n = data.length / 2;
    heard = Math.max(heard, performance.now() * 1000 - 40_000);
    void aw.write(new AudioData({ format: "f32", sampleRate: RATE, numberOfFrames: n, numberOfChannels: 2, timestamp: Math.round(heard), data })).catch(() => {});
    heard += (n / RATE) * 1e6;
  };

  let ok = false;
  try {
    ok = await invoke<boolean>("capture_start", { take, id, ...size, audio, frames, samples });
  } catch (e) {
    stop(null);
    throw e instanceof Error ? e : new Error(String(e));
  }
  if (done) throw new Error("Cette fenêtre s'est fermée. Choisis-en une autre.");
  stopCurrent = quit;
  const tracks: MediaStreamTrack[] = [video];
  if (sound && ok) tracks.push(sound);
  return { stream: new MediaStream(tracks), silent: audio && !ok, resize: (s) => void invoke("capture_quality", { ...s }) };
}
