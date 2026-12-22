// Range des paquets Opus dans un fichier Ogg (RFC 3533 et 7845), en mono ou en stéréo. Aucun nom, aucune date :
// le cœur réécrit de toute façon le fichier avant de l'envoyer.

const RATE = 48_000;
const text = (s: string) => Uint8Array.from(s, (c) => c.charCodeAt(0));

function crc(b: Uint8Array): number {
  let c = 0;
  for (const x of b) {
    c ^= x << 24;
    for (let i = 0; i < 8; i++) c = c & 0x8000_0000 ? (c << 1) ^ 0x04c1_1db7 : c << 1;
  }
  return c >>> 0;
}

function page(flags: number, granule: number, seq: number, packets: Uint8Array[]): Uint8Array {
  const lacing: number[] = [];
  for (const p of packets) {
    for (let n = p.length; n >= 255; n -= 255) lacing.push(255);
    lacing.push(p.length % 255);
  }
  const head = 27 + lacing.length;
  const out = new Uint8Array(head + packets.reduce((n, p) => n + p.length, 0));
  const v = new DataView(out.buffer);
  out.set(text("OggS"));
  out[5] = flags;
  v.setBigUint64(6, BigInt(granule), true);
  v.setUint32(14, 1, true);
  v.setUint32(18, seq, true);
  out[26] = lacing.length;
  out.set(lacing, 27);
  let at = head;
  for (const p of packets) {
    out.set(p, at);
    at += p.length;
  }
  v.setUint32(22, crc(out), true);
  return out;
}

/**
 * `packets` : trames de 20 ms. `samples` : durée utile ; `skip` : échantillons à jeter au début (retard de
 * l'encodeur). Une trame de plus que nécessaire doit suivre, sinon la fin du son manque.
 */
export function oggOpus(packets: Uint8Array[], channels: number, samples: number, skip: number): Uint8Array {
  const head = new Uint8Array(19);
  head.set(text("OpusHead"));
  head[8] = 1;
  head[9] = channels;
  const v = new DataView(head.buffer);
  v.setUint16(10, skip, true);
  v.setUint32(12, RATE, true);
  const tags = new Uint8Array(16);
  tags.set(text("OpusTags"));
  // L'encodeur rend parfois un paquet de silence en trop.
  packets = packets.slice(0, Math.ceil((samples + skip) / 960));
  const pages = [page(2, 0, 0, [head]), page(0, 0, 1, [tags])];
  // Une seconde par page : la lecture peut sauter dans le fichier.
  for (let i = 0; i < packets.length; i += 50) {
    const last = i + 50 >= packets.length;
    pages.push(page(last ? 4 : 0, last ? Math.min(packets.length * 960, samples + skip) : (i + 50) * 960, pages.length, packets.slice(i, i + 50)));
  }
  const out = new Uint8Array(pages.reduce((n, p) => n + p.length, 0));
  let at = 0;
  for (const p of pages) {
    out.set(p, at);
    at += p.length;
  }
  return out;
}
