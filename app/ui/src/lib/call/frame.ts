// Format des trames média échangées avec le cœur, et petits en-têtes de charge utile.
// Module pur (aucun accès au DOM) : testé dans tests/call/frame.test.ts.
//
// TRAME (contrat du cœur)
//   envoi     : [type u8][drapeaux u8 : bit0 image clé][horodatage µs u64 BE][charge utile]
//   réception : [32 octets : identité de l'émetteur][même format]
//
// CHARGE UTILE AUDIO (types 0 et 3), < 1000 octets
//   [seq u16 BE][drapeaux u8][niveau u8][k u8][k+1 longueurs u16 BE][trames n-k … n-1][trame n][zéros]
//   drapeaux : bit0 début de prise de parole, bit1 fin, bit3 stéréo, bit4 remplissage (rien à jouer :
//   part quand on se tait ou que le micro est coupé, pour que le débit ne dise pas qui parle ; son
//   numéro est celui de la prochaine vraie trame)
//   La taille totale ne dépend que du débit et du nombre de copies choisis, jamais de ce qui est dit :
//   des tailles variables laisseraient deviner des mots sans rien déchiffrer (RFC 6562).
//   niveau   : 0 (silence) à 127 (pleine échelle), en dB : dBFS = niveau - 127
//   k copies rendent invisible une rafale de k pertes. Le cœur choisit k selon les pertes que les
//   autres constatent.
//
// CHARGE UTILE VIDÉO (types 1 et 2)
//   [version u4 = 1 | drapeaux u4 : bit0 configuration présente][seq u16 BE]
//   si configuration (toujours et seulement sur les images clés) :
//     [largeur codée u16 BE][hauteur codée u16 BE][images/s u8]
//     [longueur u8 + chaîne de codec ASCII][longueur u16 BE + description (avcC…), 0 en Annex B]
//   puis l'image encodée. seq augmente de 1 par image : l'ordre d'arrivée n'est pas garanti.
//
// CONTRÔLE (type 9) : [ordre u8][32 octets : identité visée]
//   ordre : 1 ou 2, image clé demandée (caméra, écran) ; 0x11/0x12 « je regarde » ; 0x21/0x22 « je ne
//   regarde plus ». Le cœur n'envoie l'ordre qu'à la personne visée. Identité d'émetteur nulle : c'est
//   mon propre cœur qui demande une image clé (il a dû abandonner des images en retard).
//
// LOCAL (type 10, entre l'interface et le cœur, jamais sur le réseau)
//   demande : [débit caméra souhaité u32][écran u32], bit/s, 0 si rien à envoyer [débit constant u8]
//   réponse : [caméra u32][écran u32][voix u32][copies u8][spectateurs caméra u8][écran u8], puis par
//   personne [identité 32][aller-retour ms u16][perte de ma voix ‰ u16][perte de la sienne ‰ u16]
//   [bit0 liaison établie, bit1 coupée, bit2 regarde ma caméra, bit3 mon écran, bit4 par un relais, bit5 par Tor]

export const MEDIA = { mic: 0, camera: 1, screen: 2, screenAudio: 3, control: 9, local: 10 } as const;
export type VideoKind = "camera" | "screen";
export type AudioKind = "mic" | "screenAudio";

export const SENDER_LEN = 32;
export const HEADER_LEN = 10;
export const MAX_AUDIO_PAYLOAD = 1000;

export interface Frame {
  type: number;
  key: boolean;
  /** Microsecondes, horloge de l'émetteur. */
  ts: number;
  payload: Uint8Array;
}

export function buildFrame(f: Frame): Uint8Array {
  const out = new Uint8Array(HEADER_LEN + f.payload.length);
  const v = new DataView(out.buffer);
  out[0] = f.type;
  out[1] = f.key ? 1 : 0;
  v.setBigUint64(2, BigInt(Math.max(0, Math.round(f.ts))));
  out.set(f.payload, HEADER_LEN);
  return out;
}

export function parseFrame(b: Uint8Array): Frame | null {
  if (b.length < HEADER_LEN) return null;
  const v = new DataView(b.buffer, b.byteOffset, b.byteLength);
  const ts = v.getBigUint64(2);
  if (ts > BigInt(Number.MAX_SAFE_INTEGER)) return null;
  return { type: b[0], key: (b[1] & 1) === 1, ts: Number(ts), payload: b.subarray(HEADER_LEN) };
}

/** Trame reçue : l'identité (32 octets) puis la trame. */
export function parseReceived(b: Uint8Array): { sender: Uint8Array; frame: Frame } | null {
  if (b.length < SENDER_LEN + HEADER_LEN) return null;
  const frame = parseFrame(b.subarray(SENDER_LEN));
  return frame && { sender: b.subarray(0, SENDER_LEN), frame };
}

export function hexId(b: Uint8Array): string {
  let s = "";
  for (const x of b) s += x.toString(16).padStart(2, "0");
  return s;
}

export function hexToBytes(id: string): Uint8Array | null {
  if (!/^[0-9a-f]{64}$/.test(id)) return null;
  const out = new Uint8Array(32);
  for (let i = 0; i < 32; i++) out[i] = parseInt(id.slice(i * 2, i * 2 + 2), 16);
  return out;
}

// ---------- Audio ----------
export interface AudioPayload {
  seq: number;
  start: boolean;
  end: boolean;
  stereo: boolean;
  level: number;
  /** Trame de remplissage : `data` est vide. */
  filler?: boolean;
  data: Uint8Array;
  /** Trames précédentes répétées, de la plus ancienne à la plus récente. */
  copies: Uint8Array[];
}

/** Taille d'une charge utile audio de `copies` copies, chaque trame encodée tenant dans `slot` octets. */
export const audioSize = (slot: number, copies: number) => 5 + (copies + 1) * (2 + slot);

/** `size` : taille exacte à produire. Ce qui manque est rempli de zéros, les copies en trop sautent. */
export function buildAudio(p: AudioPayload, size: number): Uint8Array {
  let copies = p.copies;
  const used = () => 5 + 2 * (copies.length + 1) + copies.reduce((n, c) => n + c.length, 0) + p.data.length;
  while (copies.length && used() > size) copies = copies.slice(1);
  const out = new Uint8Array(Math.max(size, used()));
  const v = new DataView(out.buffer);
  v.setUint16(0, p.seq & 0xffff);
  out[2] = (p.start ? 1 : 0) | (p.end ? 2 : 0) | (p.stereo ? 8 : 0) | (p.filler ? 16 : 0);
  out[3] = Math.min(127, Math.max(0, Math.round(p.level)));
  out[4] = copies.length;
  const list = [...copies, p.data];
  let o = 5 + 2 * list.length;
  list.forEach((c, i) => {
    v.setUint16(5 + 2 * i, c.length);
    out.set(c, o);
    o += c.length;
  });
  return out;
}

export function parseAudio(b: Uint8Array): AudioPayload | null {
  if (b.length < 8 || b[4] > 8) return null;
  const v = new DataView(b.buffer, b.byteOffset, b.byteLength);
  const n = b[4] + 1;
  let o = 5 + 2 * n;
  if (b.length < o) return null;
  const list: Uint8Array[] = [];
  for (let i = 0; i < n; i++) {
    const len = v.getUint16(5 + 2 * i);
    if ((!len && !(b[2] & 16)) || o + len > b.length) return null;
    list.push(b.subarray(o, o + len));
    o += len;
  }
  const f = b[2];
  return { seq: v.getUint16(0), start: !!(f & 1), end: !!(f & 2), stereo: !!(f & 8), filler: !!(f & 16), level: b[3] & 127, data: list.pop()!, copies: list };
}

/** Niveau RMS (0..1) → 0..127. */
export function levelOf(rms: number): number {
  return rms <= 0 ? 0 : Math.min(127, Math.max(0, Math.round(127 + 20 * Math.log10(rms))));
}

// ---------- Vidéo ----------
export interface VideoConfig {
  codec: string;
  width: number;
  height: number;
  fps: number;
  description?: Uint8Array;
}
export interface VideoPayload {
  seq: number;
  config?: VideoConfig;
  data: Uint8Array;
}

export function buildVideo(p: VideoPayload): Uint8Array {
  const c = p.config;
  const desc = c?.description;
  const head = 3 + (c ? 5 + 1 + c.codec.length + 2 + (desc?.length ?? 0) : 0);
  const out = new Uint8Array(head + p.data.length);
  const v = new DataView(out.buffer);
  out[0] = (1 << 4) | (c ? 1 : 0);
  v.setUint16(1, p.seq & 0xffff);
  if (c) {
    v.setUint16(3, c.width);
    v.setUint16(5, c.height);
    out[7] = Math.min(255, Math.round(c.fps));
    out[8] = c.codec.length;
    for (let i = 0; i < c.codec.length; i++) out[9 + i] = c.codec.charCodeAt(i);
    const o = 9 + c.codec.length;
    v.setUint16(o, desc?.length ?? 0);
    if (desc) out.set(desc, o + 2);
  }
  out.set(p.data, head);
  return out;
}

const CODEC = /^[a-z0-9.]{3,40}$/i;

export function parseVideo(b: Uint8Array): VideoPayload | null {
  if (b.length < 4 || b[0] >> 4 !== 1) return null;
  const v = new DataView(b.buffer, b.byteOffset, b.byteLength);
  const seq = v.getUint16(1);
  if (!(b[0] & 1)) return { seq, data: b.subarray(3) };
  if (b.length < 11) return null;
  const n = b[8];
  const o = 9 + n;
  if (b.length < o + 2) return null;
  const codec = String.fromCharCode(...b.subarray(9, o));
  const d = v.getUint16(o);
  const width = v.getUint16(3);
  const height = v.getUint16(5);
  if (!CODEC.test(codec) || b.length <= o + 2 + d || !width || !height || width > 7680 || height > 7680) return null;
  return {
    seq,
    config: { codec, width, height, fps: b[7], description: d ? b.slice(o + 2, o + 2 + d) : undefined },
    data: b.subarray(o + 2 + d),
  };
}

// ---------- Contrôle ----------
export const CONTROL = { key: 0, watch: 0x10, unwatch: 0x20 } as const;

export function buildControl(order: number, media: number, target: Uint8Array | null): Uint8Array {
  const out = new Uint8Array(target ? 33 : 1);
  out[0] = order | media;
  if (target) out.set(target, 1);
  return out;
}

/** Demande d'image clé (les autres ordres s'arrêtent au cœur). */
export function parseKeyRequest(b: Uint8Array): { media: number; target: Uint8Array | null } | null {
  if (!b.length || (b[0] !== MEDIA.camera && b[0] !== MEDIA.screen)) return null;
  return { media: b[0], target: b.length >= 33 ? b.subarray(1, 33) : null };
}

// ---------- Échanges avec le cœur ----------
export interface LinkPeer {
  id: Uint8Array;
  rtt: number;
  /** Pertes (0..1) : de ma voix chez cette personne, et de la sienne ici. */
  lossOut: number;
  lossIn: number;
  direct: boolean;
  stalled: boolean;
  /** Affiche en ce moment ma caméra, mon partage. */
  seesCamera: boolean;
  seesScreen: boolean;
  /** La liaison passe par un relais (adresse IP cachée), et par Tor. */
  relay: boolean;
  tor: boolean;
}
export interface LinkReport {
  camera: number;
  screen: number;
  voice: number;
  copies: number;
  viewers: { camera: number; screen: number };
  peers: LinkPeer[];
}

export function buildRateRequest(camera: number, screen: number, constant: boolean): Uint8Array {
  const v = new DataView(new ArrayBuffer(9));
  v.setUint32(0, camera);
  v.setUint32(4, screen);
  v.setUint8(8, constant ? 1 : 0);
  return new Uint8Array(v.buffer);
}

export function parseReport(b: Uint8Array): LinkReport | null {
  if (b.length < 15 || (b.length - 15) % 39) return null;
  const v = new DataView(b.buffer, b.byteOffset, b.byteLength);
  const peers: LinkPeer[] = [];
  for (let o = 15; o < b.length; o += 39) {
    peers.push({ id: b.subarray(o, o + 32), rtt: v.getUint16(o + 32), lossOut: v.getUint16(o + 34) / 1000, lossIn: v.getUint16(o + 36) / 1000, direct: !!(b[o + 38] & 1), stalled: !!(b[o + 38] & 2), seesCamera: !!(b[o + 38] & 4), seesScreen: !!(b[o + 38] & 8), relay: !!(b[o + 38] & 16), tor: !!(b[o + 38] & 32) });
  }
  return { camera: v.getUint32(0), screen: v.getUint32(4), voice: v.getUint32(8), copies: b[12], viewers: { camera: b[13], screen: b[14] }, peers };
}

/** Émetteur « nul » : le message vient de mon propre cœur. */
export const isLocal = (id: Uint8Array) => id.every((x) => x === 0);
