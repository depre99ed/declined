// Remise en ordre des images vidéo reçues (chaque image voyage sur son propre flux : elle peut
// arriver en retard, dans le désordre, ou jamais). Module pur.

const MAX_HELD = 40;

export interface Ordered<P> {
  seq: number;
  key: boolean;
  item: P;
}

export class FrameReorder<P> {
  readonly stats = { delivered: 0, dropped: 0, keyRequests: 0 };
  /** Patience devant une image manquante : le temps que QUIC la renvoie (réglé selon l'aller-retour). */
  waitMs = 220;
  private held = new Map<number, Ordered<P>>();
  private next = -1;
  private last = -1;
  private gapSince = 0;

  private extend(seq: number): number {
    if (this.last < 0) return seq + 0x10000;
    let ext = this.last - (this.last & 0xffff) + seq;
    if (ext - this.last > 0x8000) ext -= 0x10000;
    else if (this.last - ext > 0x8000) ext += 0x10000;
    return ext;
  }

  /** Renvoie les images à décoder maintenant, dans l'ordre. needKey : demander une image clé. */
  push(f: Ordered<P>, now: number): { out: Ordered<P>[]; needKey: boolean } {
    // Changement de caméra ou d'encodeur : la numérotation repart d'ailleurs.
    if (f.key && this.last >= 0 && Math.abs(this.extend(f.seq) - this.last) > 500) {
      this.lose();
      this.last = -1;
    }
    const ext = this.extend(f.seq);
    if (ext > this.last) this.last = ext;
    if (this.next >= 0 && ext < this.next) {
      this.stats.dropped++;
      return { out: [], needKey: false };
    }
    if (this.next < 0 && !f.key) {
      // Avant la première image clé (ou après une perte) : rien n'est décodable.
      this.held.set(ext, f);
      this.trim();
      return { out: [], needKey: this.ask() };
    }
    if (f.key && ext !== this.next) {
      // Une image clé plus récente rend inutile tout ce qui précède.
      for (const k of [...this.held.keys()]) if (k < ext) this.held.delete(k);
      this.next = ext;
    }
    this.held.set(ext, f);
    const out: Ordered<P>[] = [];
    for (let g = this.held.get(this.next); g; g = this.held.get(this.next)) {
      this.held.delete(this.next++);
      out.push(g);
      this.stats.delivered++;
    }
    this.gapSince = this.held.size ? this.gapSince || now : 0;
    return { out, needKey: this.check(now) };
  }

  /** Rien n'est décodable avant la prochaine image clé. */
  get lost(): boolean {
    return this.next < 0;
  }

  /** Une image manque depuis trop longtemps : on abandonne la suite et on demande une image clé. */
  check(now: number): boolean {
    if (!this.gapSince || now - this.gapSince < this.waitMs) return false;
    this.lose();
    return this.ask();
  }

  /** Le décodeur a perdu le fil. */
  lose() {
    this.stats.dropped += this.held.size;
    this.held.clear();
    this.next = -1;
    this.gapSince = 0;
  }

  private ask() {
    this.stats.keyRequests++;
    return true;
  }
  private trim() {
    while (this.held.size > MAX_HELD) {
      this.held.delete(Math.min(...this.held.keys()));
      this.stats.dropped++;
    }
  }
}
