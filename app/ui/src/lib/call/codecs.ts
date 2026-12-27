// Choix du codec vidéo, tailles et débits. Le débit dépend du nombre de destinataires : la liaison
// est directe, donc l'émetteur envoie une copie à chacun.
import type { VideoKind } from "./frame";

export type ScreenQuality = "720p30" | "1080p30" | "1080p60" | "text";

export interface VideoPreset {
  width: number;
  height: number;
  fps: number;
  bitrate: number;
}

export const SCREEN_PRESETS: Record<ScreenQuality, VideoPreset & { label: string; hint: string }> = {
  "720p30": { width: 1280, height: 720, fps: 30, bitrate: 2_500_000, label: "720p, 30 images/s", hint: "Pour une connexion modeste." },
  "1080p30": { width: 1920, height: 1080, fps: 30, bitrate: 4_500_000, label: "1080p, 30 images/s", hint: "Bon équilibre pour la plupart des partages." },
  "1080p60": { width: 1920, height: 1080, fps: 60, bitrate: 7_000_000, label: "1080p, 60 images/s", hint: "Pour les jeux et les vidéos. Demande un bon débit d'envoi." },
  text: { width: 2560, height: 1440, fps: 15, bitrate: 3_500_000, label: "Texte net", hint: "Définition d'origine, 15 images/s. Pour du code ou un document." },
};

/** Débit d'envoi total visé, toutes copies confondues. */
const UPLOAD_BUDGET: Record<VideoKind, number> = { camera: 6_000_000, screen: 14_000_000 };

/** Caméra : plus il y a de destinataires, plus l'image est petite. */
/** Choix du menu « Avancé », lus au moment de s'en servir. */
export const videoChoice = { codec: "auto" as "auto" | "h264" | "vp9" | "vp8", hardware: true, previews: false, camera: { height: 720, fps: 30 } };

export function cameraPreset(receivers: number): VideoPreset {
  const { height, fps } = videoChoice.camera;
  // Une définition choisie plus haute coûte plus de débit ; à plusieurs, l'appli réduit toujours.
  if (receivers <= 2 && (height !== 720 || fps !== 30)) return adapt("camera", { width: Math.round((height * 16) / 9 / 2) * 2, height, fps, bitrate: Math.round((1_800_000 * (height / 720) ** 1.5 * fps) / 30) }, receivers);
  const p = receivers <= 2 ? { width: 1280, height: 720, fps: 30, bitrate: 1_800_000 } : receivers <= 4 ? { width: 960, height: 540, fps: 30, bitrate: 1_100_000 } : { width: 640, height: 360, fps: 24, bitrate: 600_000 };
  return adapt("camera", p, receivers);
}

export function screenPreset(q: ScreenQuality, receivers: number): VideoPreset {
  return adapt("screen", SCREEN_PRESETS[q], receivers);
}

function adapt(kind: VideoKind, p: VideoPreset, receivers: number): VideoPreset {
  const per = UPLOAD_BUDGET[kind] / Math.max(1, receivers);
  const floor = kind === "camera" ? 250_000 : 900_000;
  return { width: p.width, height: p.height, fps: p.fps, bitrate: Math.round(Math.max(floor, Math.min(p.bitrate, per))) };
}

/** Marches de définition (hauteur) et débit à partir duquel chacune reste nette, à 30 images/s. */
const STEPS: Record<VideoKind, [height: number, bitrate: number][]> = {
  camera: [[720, 800_000], [540, 420_000], [360, 180_000], [240, 0]],
  // Un écran se compresse bien mieux qu'une caméra, et la personne a choisi cette définition : on la rend dès que possible.
  screen: [[1440, 2_400_000], [1080, 1_200_000], [900, 950_000], [720, 600_000], [540, 300_000], [360, 0]],
};

/**
 * Adapte un préréglage au débit que la liaison supporte vraiment : le débit d'abord, puis la définition,
 * puis les images par seconde. « Texte net » fait l'inverse (images/s avant définition) : un document
 * flou ne sert à rien. `now` : réglage en cours, pour ne pas osciller entre deux marches.
 */
export function ladder(kind: VideoKind, text: boolean, p: VideoPreset, bps: number, now?: VideoPreset): VideoPreset {
  const bitrate = Math.min(p.bitrate, Math.round(bps));
  // Remonter d'une marche demande 25 % de marge : chaque changement coûte une image clé.
  const enough = (need: number, up: boolean) => bitrate >= need * (up ? 1.25 : 1);
  if (text) {
    const fps = [p.fps, 8, 4].find((f, i) => i === 2 || enough(i ? 350_000 : 900_000, !!now && f > now.fps))!;
    const small = !enough(250_000, !!now && now.height < p.height);
    return { width: small ? 1280 : p.width, height: small ? 720 : p.height, fps, bitrate };
  }
  const most = p.fps > 30 ? 1.5 : 1;
  const step = STEPS[kind].find(([h, need]) => h <= p.height && enough(need * most, !!now && h > now.height)) ?? [p.height, 0];
  const height = Math.min(p.height, step[0]);
  const caps: [number, number][] = kind === "camera" ? [[p.fps, 150_000], [15, 0]] : [[p.fps, p.fps > 30 ? 900_000 : 250_000], [30, 250_000], [15, 0]];
  const fps = Math.min(p.fps, caps.find(([f, need]) => f <= p.fps && enough(need, !!now && f > now.fps))?.[0] ?? 15);
  return { width: Math.round((p.width * height) / p.height / 2) * 2, height, fps, bitrate };
}

/** Inscrit l'image dans le cadre sans l'agrandir ; dimensions paires (exigé par H.264). */
export function fit(w: number, h: number, maxW: number, maxH: number): { width: number; height: number } {
  // Le cadre suit l'orientation de la source (téléphone branché, fenêtre haute).
  if (h > w) [maxW, maxH] = [maxH, maxW];
  const k = Math.min(1, maxW / w, maxH / h);
  const even = (v: number) => Math.max(16, Math.round((v * k) / 2) * 2);
  return { width: even(w), height: even(h) };
}

/** Niveau H.264 minimal pour la taille et la cadence. */
function avcLevel(w: number, h: number, fps: number): string {
  const mbs = Math.ceil(w / 16) * Math.ceil(h / 16);
  const rate = mbs * fps;
  if (mbs <= 3600 && rate <= 108_000) return "1F"; // 3.1 : 720p30
  if (mbs <= 8192 && rate <= 245_760) return "28"; // 4.0 : 1080p30
  if (mbs <= 8704 && rate <= 522_240) return "2A"; // 4.2 : 1080p60
  return "33"; // 5.1
}

/**
 * Ordre de préférence. H.264 matériel d'abord (encodé ET décodé par la carte graphique presque
 * partout), puis VP9 et VP8 logiciels. « Texte net » : VP9 d'abord, bien meilleur sur du texte.
 */
export function candidates(kind: VideoKind, w: number, h: number, fps: number, text: boolean): VideoEncoderConfig[] {
  const lvl = avcLevel(w, h, fps);
  const hw = "prefer-hardware" as const;
  const any = "no-preference" as const;
  const avc = (p: string, acc: HardwareAcceleration): VideoEncoderConfig => ({ codec: `avc1.${p}${lvl}`, width: w, height: h, hardwareAcceleration: acc, avc: { format: "annexb" } });
  const vp9: VideoEncoderConfig = { codec: w * h > 1920 * 1088 ? "vp09.00.50.08" : "vp09.00.41.08", width: w, height: h, hardwareAcceleration: any };
  const vp8: VideoEncoderConfig = { codec: "vp8", width: w, height: h, hardwareAcceleration: any };
  const h264 = [avc("6400", hw), avc("4D00", hw), avc("42E0", hw)];
  if (kind === "screen" && text) return [{ ...vp9, hardwareAcceleration: hw }, vp9, ...h264, avc("42E0", any), vp8];
  return [...h264, { ...vp9, hardwareAcceleration: hw }, avc("42E0", any), vp9, vp8];
}

export async function pickEncoder(kind: VideoKind, w: number, h: number, p: VideoPreset, text: boolean, banned: Set<string>): Promise<VideoEncoderConfig | null> {
  const all = candidates(kind, w, h, p.fps, text);
  const is = (c: VideoEncoderConfig) => ({ auto: true, h264: c.codec.startsWith("avc1"), vp9: c.codec.startsWith("vp09"), vp8: c.codec === "vp8" })[videoChoice.codec];
  // Le format choisi d'abord ; les autres restent en secours si ce PC ne sait pas l'encoder.
  const order = [...all.filter(is), ...all.filter((c) => !is(c))].map((c) => (videoChoice.hardware ? c : { ...c, hardwareAcceleration: "prefer-software" as const }));
  for (const c of order) {
    if (banned.has(c.codec.slice(0, 9) + c.hardwareAcceleration)) continue;
    const config: VideoEncoderConfig = { ...c, bitrate: p.bitrate, framerate: p.fps, latencyMode: "realtime", bitrateMode: "variable" };
    if (kind === "screen") config.contentHint = text ? "text" : "motion";
    try {
      const r = await VideoEncoder.isConfigSupported(config);
      if (r.supported) return config;
    } catch {
      // codec inconnu de ce navigateur : au suivant
    }
  }
  return null;
}

export const banKey = (c: VideoEncoderConfig) => c.codec.slice(0, 9) + c.hardwareAcceleration;
