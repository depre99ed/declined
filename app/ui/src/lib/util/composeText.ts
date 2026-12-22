// Conversion entre le texte affiché dans la zone de saisie (« @Brindille », « #général », « :ouf: »)
// et le contenu envoyé (« <@id> », « <#id> », « <:ouf:id> »), comme le fait Discord.
import { emojiByName } from "./emoji";

export type TokenMap = Map<string, string>;

/** Texte comparable, sans majuscules ni accents (comme `fold` dans engine/chat.rs). */
export const fold = (s: string) => s.toLowerCase().normalize("NFD").replace(/[\u0300-\u036f]/g, "").replace(/œ/g, "oe").replace(/æ/g, "ae").replace(/ß/g, "ss").replace(/’/g, "'");

const esc = (s: string) => s.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");

export function encode(text: string, map: TokenMap): string {
  let out = text;
  const entries = [...map.entries()].sort((a, b) => b[0].length - a[0].length);
  for (const [display, token] of entries) {
    out = out.replace(new RegExp(`${esc(display)}(?![\\p{L}\\p{N}_])`, "gu"), token);
  }
  // :nom: connu → emoji Unicode (hors blocs de code).
  out = out.replace(/(`{1,3}[\s\S]*?`{1,3})|:([\w+-]{2,32}):/g, (m, code, name) => {
    if (code) return code;
    const e = emojiByName(name);
    return e ? e.char : m;
  });
  return out;
}

export function decode(content: string, resolve: { user: (id: string) => string; channel: (id: string) => string }, map: TokenMap): string {
  return content
    .replace(/<@!?([\w-]+)>/g, (m, id) => {
      const d = "@" + resolve.user(id);
      map.set(d, m);
      return d;
    })
    .replace(/<#([\w-]+)>/g, (m, id) => {
      const d = "#" + resolve.channel(id);
      map.set(d, m);
      return d;
    })
    .replace(/<a?:(\w+):([\w-]+)>/g, (m, name) => {
      const d = `:${name}:`;
      map.set(d, m);
      return d;
    });
}
