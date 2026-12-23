// Tous les sons de l'appli : fichiers composés une fois pour toutes (outils/sons.py), embarqués et décodés
// à la première utilisation. Même sortie que les voix.
export type Cue =
  | "launch" | "lock" | "unlock"
  | "message" | "mention" | "friend"
  | "join" | "leave" | "hangup"
  | "mute" | "unmute" | "deafen" | "undeafen"
  | "streamStart" | "streamStop";

const FILES = import.meta.glob<string>(["../../assets/sounds/*.ogg", "../../assets/soundboard/*.ogg"], { query: "?inline", import: "default" });
/** Durée exacte des boucles : l'encodage peut ajouter quelques échantillons à la fin. */
const LOOP = { ring_in: 4.8, ring_out: 3.6 } as const;

async function bytes(name: string): Promise<ArrayBuffer> {
  const uri = await FILES[`../../assets/${name.includes("/") ? name : `sounds/${name}`}.ogg`]();
  // Pas de fetch : l'appli s'interdit toute requête, même vers elle-même.
  return Uint8Array.from(atob(uri.slice(uri.indexOf(",") + 1)), (c) => c.charCodeAt(0)).buffer;
}

class Sounds {
  private ctx: AudioContext | null = null;
  private cache = new Map<string, Promise<AudioBuffer>>();
  private ringing: { src?: AudioBufferSourceNode; out: GainNode } | null = null;
  /** Sons choisis par la personne, à la place des nôtres. */
  private own = new Map<string, ArrayBuffer>();
  private idle: ReturnType<typeof setTimeout> | null = null;
  private sink = "";
  volume = 1;

  setSink(id: string | null) {
    this.sink = id ?? "";
  }

  private open(): AudioContext {
    if (this.idle) clearTimeout(this.idle);
    this.ctx ??= new AudioContext({ latencyHint: "interactive", sampleRate: 48_000 });
    const c = this.ctx as AudioContext & { sinkId?: string; setSinkId?(id: string): Promise<void> };
    // Même sortie que les voix : sinon la référence de l'annulation d'écho changerait d'appareil.
    if (c.setSinkId && (c.sinkId ?? "") !== this.sink) c.setSinkId(this.sink).catch(() => {});
    if (c.state === "suspended") c.resume().catch(() => {}); // refermé entre-temps
    // Contexte libéré après 20 s sans son : rien ne tourne au repos.
    this.idle = setTimeout(() => {
      if (this.ringing) return;
      this.ctx?.close().catch(() => {});
      this.ctx = null;
    }, 20_000);
    return this.ctx;
  }

  setOwn(list: { cue: string; data: string }[]) {
    for (const k of this.own.keys()) this.cache.delete(k);
    this.own = new Map(list.filter((c) => c.data).map((c) => [c.cue, Uint8Array.from(atob(c.data), (x) => x.charCodeAt(0)).buffer]));
    for (const k of this.own.keys()) this.cache.delete(k);
  }

  private load(ctx: AudioContext, name: string) {
    let b = this.cache.get(name);
    if (!b) {
      const own = this.own.get(name);
      b = (own ? Promise.resolve(own.slice(0)) : bytes(name)).then((x) => ctx.decodeAudioData(x));
      b.catch(() => this.cache.delete(name));
      this.cache.set(name, b);
    }
    return b;
  }

  /** `loop` : fin de la boucle en secondes, 0 pour tout le son. */
  private async start(name: string, out: GainNode, loop?: number) {
    const ctx = out.context as AudioContext;
    const src = new AudioBufferSourceNode(ctx, { buffer: await this.load(ctx, name) });
    if (loop !== undefined) Object.assign(src, { loop: true, loopStart: 0, loopEnd: loop });
    src.connect(out);
    src.start();
    return src;
  }

  play(c: Cue) {
    try {
      const ctx = this.open();
      const out = new GainNode(ctx, { gain: Math.min(1, this.volume) });
      out.connect(ctx.destination);
      this.start(c.replace(/[A-Z]/g, (l) => "_" + l.toLowerCase()), out).then((s) => (s.onended = () => out.disconnect()), () => {});
    } catch {
      // Aucun appareil de sortie : pas de son, l'interface montre déjà l'état.
    }
  }

  /** Son livré avec la table de sons ; rend de quoi l'arrêter. */
  board(name: string, gain: number, onend: () => void): () => void {
    const ctx = this.open();
    const out = new GainNode(ctx, { gain: Math.min(1, gain) });
    out.connect(ctx.destination);
    let stopped = false;
    let src: AudioBufferSourceNode | null = null;
    this.start(`soundboard/${name}`, out).then(
      (s) => {
        src = s;
        s.onended = () => {
          out.disconnect();
          onend();
        };
        if (stopped) s.stop();
      },
      () => onend(),
    );
    return () => {
      stopped = true;
      src?.stop();
    };
  }

  /** Écoute dans les paramètres ; rend de quoi l'arrêter. */
  hear(name: string, onend: () => void): () => void {
    const ctx = this.open();
    const out = new GainNode(ctx, { gain: Math.min(1, this.volume) });
    out.connect(ctx.destination);
    let stopped = false;
    let src: AudioBufferSourceNode | null = null;
    this.start(name, out).then(
      (s) => {
        src = s;
        s.onended = () => {
          out.disconnect();
          onend();
        };
        if (stopped) s.stop();
      },
      () => onend(),
    );
    return () => {
      stopped = true;
      src?.stop();
    };
  }

  ring(kind: "incoming" | "outgoing") {
    this.stopRing();
    try {
      const ctx = this.open();
      const mine = { out: new GainNode(ctx, { gain: Math.min(1, this.volume) }) } as { src?: AudioBufferSourceNode; out: GainNode };
      mine.out.connect(ctx.destination);
      this.ringing = mine;
      const name = kind === "incoming" ? "ring_in" : "ring_out";
      this.start(name, mine.out, this.own.has(name) ? 0 : LOOP[name]).then(
        (s) => {
          mine.src = s;
          if (this.ringing !== mine) s.stop(); // raccroché pendant le décodage
        },
        () => {},
      );
    } catch {
      // idem
    }
  }

  stopRing() {
    const r = this.ringing;
    if (!r) return;
    this.ringing = null;
    r.out.gain.setTargetAtTime(0, r.out.context.currentTime, 0.04);
    setTimeout(() => {
      r.src?.stop();
      r.out.disconnect();
    }, 400);
    this.open(); // relance le compte à rebours de libération
  }
}

export const sounds = new Sounds();
