// Avatars et images de démonstration générés localement (SVG en data URL, aucun réseau).

const PALETTE = ["#3b6ef5", "#23a55a", "#e67e22", "#9b59b6", "#e91e63", "#1abc9c", "#f0b232", "#607d8b", "#c0392b", "#16a085"];

export function hashString(s: string): number {
  let h = 2166136261;
  for (let i = 0; i < s.length; i++) {
    h ^= s.charCodeAt(i);
    h = Math.imul(h, 16777619);
  }
  return h >>> 0;
}

export function colorFor(seed: string): string {
  return PALETTE[hashString(seed) % PALETTE.length];
}

function svgUrl(svg: string): string {
  return "data:image/svg+xml;charset=utf-8," + encodeURIComponent(svg);
}

function esc(s: string): string {
  return s.replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]!);
}

/** Initiales façon Discord pour une icône de serveur sans image (« Les Copains » → « LC »). */
export function initials(name: string, max = 3): string {
  const words = name
    .replace(/['’]/g, " ")
    .split(/\s+/)
    .filter(Boolean);
  return words
    .map((w) => Array.from(w)[0])
    .join("")
    .slice(0, max);
}

/** Avatar monogramme : fond coloré + première lettre. */
export function monogramAvatar(name: string, seed = name): string {
  const bg = colorFor(seed);
  const letter = esc((Array.from(name.trim())[0] ?? "?").toUpperCase());
  return svgUrl(
    `<svg xmlns="http://www.w3.org/2000/svg" width="128" height="128" viewBox="0 0 128 128"><rect width="128" height="128" fill="${bg}"/><text x="64" y="64" dy=".35em" text-anchor="middle" font-family="Noto Sans, Arial, sans-serif" font-size="58" font-weight="600" fill="#fff">${letter}</text></svg>`,
  );
}

const monograms = new Map<string, string>();

/** Avatar à afficher : celui de la personne, sinon son initiale sur sa couleur (la même que sa bannière). */
export function avatarOf(u?: { avatar?: { url: string } | null; displayName: string; username: string } | null): string | undefined {
  if (!u) return undefined;
  if (u.avatar?.url) return u.avatar.url;
  const key = `${u.username}\n${u.displayName}`;
  let url = monograms.get(key);
  if (!url) monograms.set(key, (url = monogramAvatar(u.displayName || u.username, u.username)));
  return url;
}

/** Image abstraite (paysage en aplats) pour les pièces jointes de démonstration. */
export function sceneImage(seed: string, w = 800, h = 450): string {
  const n = hashString(seed);
  const hue = n % 360;
  const sky = `hsl(${hue} 45% 62%)`;
  const far = `hsl(${(hue + 30) % 360} 30% 38%)`;
  const near = `hsl(${(hue + 60) % 360} 35% 24%)`;
  const sun = `hsl(${(hue + 180) % 360} 70% 80%)`;
  const y1 = Math.round(h * 0.55);
  const y2 = Math.round(h * 0.72);
  return svgUrl(
    `<svg xmlns="http://www.w3.org/2000/svg" width="${w}" height="${h}" viewBox="0 0 ${w} ${h}"><rect width="${w}" height="${h}" fill="${sky}"/><circle cx="${w * 0.72}" cy="${h * 0.3}" r="${h * 0.1}" fill="${sun}"/><path d="M0 ${y1} L${w * 0.25} ${h * 0.32} L${w * 0.45} ${y1} L${w * 0.65} ${h * 0.38} L${w} ${y1} V${h} H0Z" fill="${far}"/><path d="M0 ${y2} Q${w * 0.3} ${h * 0.6} ${w * 0.6} ${y2} T${w} ${y2 - 20} V${h} H0Z" fill="${near}"/></svg>`,
  );
}

/** Petite image carrée pour un emoji personnalisé de démonstration. */
export function customEmojiImage(seed: string, glyph: string): string {
  const bg = colorFor(seed);
  return svgUrl(
    `<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64" viewBox="0 0 64 64"><rect x="2" y="2" width="60" height="60" rx="16" fill="${bg}"/><text x="32" y="32" dy=".35em" text-anchor="middle" font-family="Noto Sans, Arial, sans-serif" font-size="30" font-weight="700" fill="#fff">${esc(glyph)}</text></svg>`,
  );
}
