// Sous-ensemble du Markdown de Discord, converti en arbre (jamais de HTML brut injecté).

export type MdNode =
  | { t: "text"; v: string }
  | { t: "emoji"; v: string }
  | { t: "br" }
  | { t: "b" | "i" | "u" | "s" | "spoiler"; c: MdNode[] }
  | { t: "code"; v: string }
  | { t: "codeblock"; lang: string; v: string }
  | { t: "quote"; c: MdNode[] }
  | { t: "h"; level: 1 | 2 | 3; c: MdNode[] }
  | { t: "sub"; c: MdNode[] }
  | { t: "list"; ordered: boolean; start: number; items: MdNode[][] }
  | { t: "p"; c: MdNode[] }
  | { t: "link"; href: string; c: MdNode[] }
  | { t: "mention"; kind: "user" | "channel" | "role" | "everyone" | "here"; id: string }
  | { t: "date"; at: number; style: string }
  | { t: "cemoji"; name: string; id: string; animated: boolean };

const EMOJI_RE =
  /(?:[\u{1F1E6}-\u{1F1FF}]{2})|(?:[0-9#*]\uFE0F?\u20E3)|(?:\p{Extended_Pictographic}(?:\uFE0F|\u200D\p{Extended_Pictographic}\uFE0F?|[\u{1F3FB}-\u{1F3FF}])*)/gu;

function pushText(out: MdNode[], s: string) {
  if (!s) return;
  let last = 0;
  for (const m of s.matchAll(EMOJI_RE)) {
    const idx = m.index ?? 0;
    if (idx > last) out.push({ t: "text", v: s.slice(last, idx) });
    out.push({ t: "emoji", v: m[0] });
    last = idx + m[0].length;
  }
  if (last < s.length) out.push({ t: "text", v: s.slice(last) });
}

type InlineRule = { re: RegExp; make: (m: RegExpExecArray, depth: number) => MdNode };

/** Au-delà, le texte reste brut : un message piégé (milliers d'étoiles imbriquées) ne doit pas bloquer l'appli. */
const MAX_DEPTH = 8;

const INLINE: InlineRule[] = [
  { re: /^`([^`\n]+)`/, make: (m) => ({ t: "code", v: m[1] }) },
  { re: /^\*\*([\s\S]+?)\*\*(?!\*)/, make: (m, d) => ({ t: "b", c: parseInline(m[1], d) }) },
  { re: /^__([\s\S]+?)__(?!_)/, make: (m, d) => ({ t: "u", c: parseInline(m[1], d) }) },
  { re: /^\*(?![\s*])([\s\S]*?[^\s\\])\*(?!\*)/, make: (m, d) => ({ t: "i", c: parseInline(m[1], d) }) },
  { re: /^_(?![\s_])([\s\S]*?[^\s\\])_(?![_\p{L}\p{N}])/u, make: (m, d) => ({ t: "i", c: parseInline(m[1], d) }) },
  { re: /^~~([\s\S]+?)~~/, make: (m, d) => ({ t: "s", c: parseInline(m[1], d) }) },
  { re: /^\|\|([\s\S]+?)\|\|/, make: (m, d) => ({ t: "spoiler", c: parseInline(m[1], d) }) },
  { re: /^<@!?([\w-]+)>/, make: (m) => ({ t: "mention", kind: "user", id: m[1] }) },
  { re: /^<@&([\w-]+)>/, make: (m) => ({ t: "mention", kind: "role", id: m[1] }) },
  { re: /^<#([\w-]+)>/, make: (m) => ({ t: "mention", kind: "channel", id: m[1] }) },
  { re: /^<t:(-?\d{1,13})(?::([tTdDfFR]))?>/, make: (m) => ({ t: "date", at: Number(m[1]) * 1000, style: m[2] ?? "f" }) },
  { re: /^<(a?):(\w{2,32}):([\w-]+)>/, make: (m) => ({ t: "cemoji", animated: m[1] === "a", name: m[2], id: m[3] }) },
  { re: /^@(everyone|here)(?![\w])/, make: (m) => ({ t: "mention", kind: m[1] as "everyone" | "here", id: m[1] }) },
  {
    re: /^\[([^\]\n]+)\]\(<?(https?:\/\/[^\s)>]+)>?\)/,
    make: (m, d) => ({ t: "link", href: m[2], c: parseInline(m[1], d) }),
  },
  {
    re: /^<?(https?:\/\/[^\s<>]*[^\s<>.,:;"')\]!?])>?/,
    make: (m) => ({ t: "link", href: m[1], c: [{ t: "text", v: m[1] }] }),
  },
];

export function parseInline(src: string, depth = 0): MdNode[] {
  const out: MdNode[] = [];
  if (depth >= MAX_DEPTH) {
    pushText(out, src);
    return out;
  }
  let buf = "";
  let i = 0;
  const flush = () => {
    pushText(out, buf);
    buf = "";
  };
  while (i < src.length) {
    const ch = src[i];
    if (ch === "\\" && i + 1 < src.length && /[\\*_~`|<>[\]#@:-]/.test(src[i + 1])) {
      buf += src[i + 1];
      i += 2;
      continue;
    }
    if (ch === "\n") {
      flush();
      out.push({ t: "br" });
      i++;
      continue;
    }
    // Les règles ne s'appliquent qu'aux caractères qui peuvent ouvrir un élément.
    if ("`*_~|<@[h".includes(ch)) {
      const rest = src.slice(i);
      let matched = false;
      for (const rule of INLINE) {
        // « _ » au milieu d'un mot (nom_de_fichier) n'ouvre pas d'italique.
        if (ch === "_" && rule.re.source.startsWith("^_(") && i > 0 && /[\p{L}\p{N}]/u.test(src[i - 1])) continue;
        const m = rule.re.exec(rest);
        if (m) {
          flush();
          out.push(rule.make(m, depth + 1));
          i += m[0].length;
          matched = true;
          break;
        }
      }
      if (matched) continue;
    }
    buf += ch;
    i++;
  }
  flush();
  return out;
}

function parseLines(text: string, depth = 0): MdNode[] {
  if (depth >= MAX_DEPTH) return [{ t: "p", c: [{ t: "text", v: text }] }];
  const lines = text.split("\n");
  const out: MdNode[] = [];
  let para: string[] = [];
  const flushPara = () => {
    if (para.length) {
      out.push({ t: "p", c: parseInline(para.join("\n")) });
      para = [];
    }
  };
  for (let i = 0; i < lines.length; i++) {
    const line = lines[i];
    if (line.startsWith(">>> ")) {
      flushPara();
      const rest = [line.slice(4), ...lines.slice(i + 1)].join("\n");
      out.push({ t: "quote", c: parseLines(rest, depth + 1) });
      return out;
    }
    if (line.startsWith("> ") || line === ">") {
      flushPara();
      const q: string[] = [];
      while (i < lines.length && (lines[i].startsWith("> ") || lines[i] === ">")) {
        q.push(lines[i].slice(2));
        i++;
      }
      i--;
      out.push({ t: "quote", c: parseLines(q.join("\n"), depth + 1) });
      continue;
    }
    const h = /^(#{1,3}) (.+)$/.exec(line);
    if (h) {
      flushPara();
      out.push({ t: "h", level: h[1].length as 1 | 2 | 3, c: parseInline(h[2]) });
      continue;
    }
    const sub = /^-# (.+)$/.exec(line);
    if (sub) {
      flushPara();
      out.push({ t: "sub", c: parseInline(sub[1]) });
      continue;
    }
    const li = /^(\s*)([-*]|\d{1,3}\.) (.+)$/.exec(line);
    if (li) {
      flushPara();
      const ordered = /\d/.test(li[2]);
      const start = ordered ? parseInt(li[2], 10) : 1;
      const items: MdNode[][] = [];
      while (i < lines.length) {
        const m = /^(\s*)([-*]|\d{1,3}\.) (.+)$/.exec(lines[i]);
        if (!m || /\d/.test(m[2]) !== ordered) break;
        items.push(parseInline(m[3]));
        i++;
      }
      i--;
      out.push({ t: "list", ordered, start, items });
      continue;
    }
    para.push(line);
  }
  flushPara();
  return out;
}

/** Analyse complète d'un message. */
export function parseMarkdown(src: string): MdNode[] {
  const out: MdNode[] = [];
  const re = /```(?:([\w+#.-]*)\n)?([\s\S]*?)```/g;
  let last = 0;
  for (const m of src.matchAll(re)) {
    const idx = m.index ?? 0;
    const before = src.slice(last, idx).replace(/\n$/, "");
    if (before.trim()) out.push(...parseLines(before));
    out.push({ t: "codeblock", lang: m[1] ?? "", v: m[2].replace(/\n$/, "") });
    last = idx + m[0].length;
  }
  const tail = src.slice(last).replace(/^\n/, "");
  if (tail.trim() || out.length === 0) out.push(...parseLines(tail));
  return out;
}

/** Vrai si le message ne contient que des emojis (affichage en grand, max 27 comme Discord). */
export function isEmojiOnly(nodes: MdNode[]): boolean {
  if (nodes.length !== 1 || nodes[0].t !== "p") return false;
  let count = 0;
  for (const n of nodes[0].c) {
    if (n.t === "emoji" || n.t === "cemoji") count++;
    else if (n.t === "text" && n.v.trim() === "") continue;
    else return false;
  }
  return count > 0 && count <= 27;
}

/** Texte brut (extraits de réponse, notifications, recherche). */
export function plainText(src: string, resolve?: (n: MdNode) => string | undefined): string {
  const walk = (nodes: MdNode[]): string =>
    nodes
      .map((n) => {
        const r = resolve?.(n);
        if (r !== undefined) return r;
        switch (n.t) {
          case "text":
          case "emoji":
          case "code":
            return n.v;
          case "codeblock":
            return n.v;
          case "br":
            return " ";
          case "cemoji":
            return `:${n.name}:`;
          case "mention":
            return n.kind === "everyone" || n.kind === "here" ? `@${n.id}` : `@${n.id}`;
          case "list":
            return n.items.map(walk).join(" ");
          case "spoiler":
            return "▮▮▮▮";
          default:
            return "c" in n ? walk(n.c) : "";
        }
      })
      .join("");
  return walk(parseMarkdown(src)).replace(/\s+/g, " ").trim();
}
