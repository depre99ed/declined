// Estimation locale et prudente de la solidité d'un mot de passe (rien n'est envoyé ni enregistré).
// On compte les choix restants après avoir retiré les raccourcis courants (mots connus, suites, répétitions).

const COMMON = [
  "password", "motdepasse", "azerty", "qwerty", "azertyuiop", "qwertyuiop", "admin", "bonjour", "soleil", "doudou", "loulou", "chouchou", "marseille", "france", "paris",
  "iloveyou", "jetaime", "monkey", "dragon", "football", "princesse", "nicolas", "camille", "abcdef", "letmein", "welcome", "secret", "discord", "declined", "123456", "12345678", "000000", "111111",
];

export interface Strength {
  bits: number;
  level: 0 | 1 | 2 | 3 | 4;
  label: string;
  advice: string;
}

function poolSize(s: string): number {
  let n = 0;
  if (/[a-z]/.test(s)) n += 26;
  if (/[A-Z]/.test(s)) n += 26;
  if (/[0-9]/.test(s)) n += 10;
  if (/[^A-Za-z0-9]/.test(s)) n += 33;
  return Math.max(n, 10);
}

export function strength(password: string): Strength {
  if (!password) return { bits: 0, level: 0, label: "", advice: "" };
  let rest = password.toLowerCase().normalize("NFD").replace(/[\u0300-\u036f]/g, "").replace(/0/g, "o").replace(/[1!]/g, "i").replace(/3/g, "e").replace(/@/g, "a").replace(/\$/g, "s");
  let bits = 0;
  for (const w of COMMON) {
    if (rest.includes(w) || password.toLowerCase().includes(w)) {
      rest = rest.replace(w, "");
      bits += 8;
    }
  }
  // Année ou date collée à la fin.
  if (/(19|20)\d\d/.test(password)) {
    bits += 6;
    rest = rest.slice(0, Math.max(0, rest.length - 4));
  }
  let useful = 0;
  for (let i = 0; i < rest.length; i++) {
    const prev = rest.charCodeAt(i - 1);
    const c = rest.charCodeAt(i);
    // Répétition (aaa) ou suite (abc, 321) : presque rien de plus à deviner.
    if (i > 0 && (c === prev || Math.abs(c - prev) === 1)) useful += 0.25;
    else useful += 1;
  }
  // Une phrase de plusieurs mots vaut environ 11 bits par mot, pas 4,7 bits par lettre.
  const words = password.trim().split(/[\s\-_.]+/).filter((w) => /^\p{L}{3,}$/u.test(w));
  const perChar = Math.log2(poolSize(password));
  const raw = useful * perChar;
  bits += words.length >= 3 ? Math.min(raw, words.length * 11 + (/\d|[^\p{L}\s\-_.]/u.test(password) ? 8 : 0)) : raw;
  bits = Math.round(bits);
  const level = bits < 35 ? 0 : bits < 50 ? 1 : bits < 65 ? 2 : bits < 85 ? 3 : 4;
  const label = ["Très faible", "Faible", "Moyen", "Solide", "Très solide"][level];
  const advice = level >= 3 ? "" : password.length < 12 ? "Allonge-le : cinq ou six mots sans lien entre eux font un bon mot de passe." : "Évite les mots courants, les suites et les dates.";
  return { bits, level: level as Strength["level"], label, advice };
}

export const MIN_PASSWORD = 10;
