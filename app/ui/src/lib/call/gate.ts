// Détection de voix : seuil qui suit le bruit de fond de la pièce, ouverture immédiate,
// fermeture après 300 ms de calme. Module pur.

export class VoiceGate {
  open = false;
  private floor = -60;
  private hold = 0;
  private holdFrames: number;

  constructor(holdFrames = 15) {
    this.holdFrames = holdFrames;
  }

  get threshold(): number {
    return Math.min(-32, Math.max(-52, this.floor + 9));
  }

  /** rms d'une trame de 20 ms. Renvoie ce qu'il faut faire de cette trame. */
  step(rms: number): { send: boolean; start: boolean; end: boolean } {
    const db = rms > 0 ? 20 * Math.log10(rms) : -100;
    // Le plancher descend vite et monte lentement : une phrase ne l'emporte pas.
    this.floor += db < this.floor ? (db - this.floor) * 0.2 : Math.min(0.05, (db - this.floor) * 0.01);
    this.floor = Math.max(-80, this.floor);
    const loud = db > (this.open ? this.threshold - 4 : this.threshold);
    if (loud) this.hold = this.holdFrames;
    else if (this.hold > 0) this.hold--;
    const was = this.open;
    this.open = this.hold > 0;
    return { send: this.open || was, start: this.open && !was, end: was && !this.open };
  }

  close() {
    this.open = false;
    this.hold = 0;
  }
}
