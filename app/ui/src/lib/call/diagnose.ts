// Dire en clair pourquoi un appel coupe, d'après les mesures seulement. Ne connaît ni Svelte ni l'interface.
import type { Link } from "./engine";

type Peer = Link["peers"][number];
export interface Trouble {
  /** `me` : ça vient de chez moi ; `them` : de chez ces personnes ; `pair` : à deux, on ne peut pas savoir. */
  who: "me" | "them" | "pair";
  ids: string[];
  /** Plus aucune réponse, voix hachée (dans quel sens), ou seulement en retard. */
  what: "gone" | "choppy" | "late";
  way: "out" | "in" | "both";
}

const LOSS = 0.08;
const LATE = 300;
const bad = (p: Peer) => p.stalled || Math.max(p.lossIn, p.lossOut) > LOSS || p.rtt > LATE;

export function diagnose(peers: Peer[]): Trouble | null {
  // Pas de liaison du tout, ou à travers Tor : d'autres avertissements le disent déjà.
  const live = peers.filter((p) => p.direct && !p.tor);
  const hurt = live.filter(bad);
  if (!hurt.length) return null;
  const who = live.length === 1 ? "pair" : hurt.length === live.length ? "me" : "them";
  const most = (f: (p: Peer) => boolean) => hurt.filter(f).length * 2 > hurt.length;
  const what = most((p) => p.stalled) ? "gone" : most((p) => Math.max(p.lossIn, p.lossOut) > LOSS) ? "choppy" : "late";
  const out = most((p) => p.lossOut > LOSS);
  const into = most((p) => p.lossIn > LOSS);
  return { who, ids: hurt.map((p) => p.userId), what, way: out === into ? "both" : out ? "out" : "in" };
}

/** Phrase courte, puis quoi faire. `names` : personnes concernées ; `heavy` : ma caméra ou mon partage est allumé. */
export function explain(t: Trouble, names: string, heavy: boolean): { short: string; text: string } {
  const many = t.ids.length > 1;
  if (t.who === "me") {
    const advice = heavy ? "Coupe ta caméra ou ton partage, ou rapproche-toi de ta box." : "Rapproche-toi de ta box, ou arrête ce qui télécharge ailleurs.";
    if (t.what === "gone") return { short: "Ta connexion ne répond plus", text: "Ta connexion ne répond plus : personne ne t'entend pour l'instant. L'appel reprendra tout seul." };
    if (t.what === "late") return { short: "Ta connexion est lente", text: `Ta connexion est lente : tout le monde t'entend avec du retard. ${advice}` };
    return { short: "Ta connexion sature", text: `Ta connexion sature : ${t.way === "in" ? "tu entends tout le monde haché" : t.way === "out" ? "ta voix arrive hachée chez tout le monde" : "le son coupe dans les deux sens"}. ${advice}` };
  }
  const link = t.who === "pair" ? `La liaison avec ${names}` : `La connexion de ${names}`;
  const unstable = t.who === "pair" ? "Liaison instable" : many ? "Connexions instables" : `Connexion de ${names} instable`;
  if (t.what === "gone") return { short: unstable, text: `${link} ne répond plus. Ça reprendra tout seul.` };
  if (t.what === "late") return { short: unstable, text: `${link} est lente : vous vous entendez avec du retard.` };
  const side = many || t.way === "both" ? "le son coupe" : t.way === "in" ? "sa voix t'arrive hachée" : "ta voix lui arrive hachée";
  return { short: unstable, text: `${link} est instable : ${side}.${t.who === "pair" ? "" : " Ça ne vient pas de chez toi."}` };
}

/** Ne dit rien pour un accroc, ne clignote pas : il faut `ON` secondes pour l'annoncer, `OFF` de calme pour l'enlever. */
export class Steady {
  static readonly ON = 4;
  static readonly OFF = 6;
  private since = 0;
  private calm = 0;
  shown: Trouble | null = null;

  /** `now` en secondes, environ une fois par seconde. */
  see(t: Trouble | null, now: number): Trouble | null {
    if (t) {
      this.calm = 0;
      this.since ||= now;
      if (now - this.since >= Steady.ON || this.shown) this.shown = t;
    } else {
      this.since = 0;
      this.calm ||= now;
      if (now - this.calm >= Steady.OFF) this.shown = null;
    }
    return this.shown;
  }
}
