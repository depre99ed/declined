// Formats français identiques à l'interface française de Discord.

const pad = (n: number) => String(n).padStart(2, "0");

/** Ancienneté en très court (« 3 min », « 5 h », « 2 j », « 4 mois »), pour les listes du téléphone. */
export function shortAgo(t: number, now = Date.now()): string {
  const m = Math.max(0, Math.floor((now - t) / 60_000));
  if (m < 1) return "1 min";
  if (m < 60) return `${m} min`;
  if (m < 1440) return `${Math.floor(m / 60)} h`;
  const d = Math.floor(m / 1440);
  if (d < 30) return `${d} j`;
  return d < 365 ? `${Math.floor(d / 30)} mois` : `${Math.floor(d / 365)} an${d >= 730 ? "s" : ""}`;
}

export function sameDay(a: number, b: number): boolean {
  const x = new Date(a);
  const y = new Date(b);
  return x.getFullYear() === y.getFullYear() && x.getMonth() === y.getMonth() && x.getDate() === y.getDate();
}

export function timeOnly(t: number): string {
  const d = new Date(t);
  return `${pad(d.getHours())}:${pad(d.getMinutes())}`;
}

export function shortDate(t: number): string {
  const d = new Date(t);
  return `${pad(d.getDate())}/${pad(d.getMonth() + 1)}/${d.getFullYear()}`;
}

/** En-tête de message : « 19:18 », « Hier à 10:07 » ou « 15/12/2026 19:08 ». */
export function messageTimestamp(t: number, now = Date.now()): string {
  if (sameDay(t, now)) return timeOnly(t);
  if (sameDay(t, now - 86_400_000)) return `Hier à ${timeOnly(t)}`;
  return `${shortDate(t)} ${timeOnly(t)}`;
}

const dayLong = new Intl.DateTimeFormat("fr-FR", { day: "numeric", month: "long", year: "numeric" });
const fullFmt = new Intl.DateTimeFormat("fr-FR", {
  weekday: "long",
  day: "numeric",
  month: "long",
  year: "numeric",
  hour: "2-digit",
  minute: "2-digit",
});

/** Séparateur de date : « 16 décembre 2026 ». */
export function dayLabel(t: number): string {
  return dayLong.format(t);
}

/** Info-bulle : « mardi 16 décembre 2026 à 12:12 ». */
export function fullDate(t: number): string {
  return fullFmt.format(t).replace(" ", " ");
}


/** Taille de fichier : « 512 octets », « 350,45 Ko », « 8,17 Mo ». */
export function fileSize(bytes: number): string {
  if (bytes < 1024) return `${Math.round(bytes)} octet${bytes >= 1.5 ? "s" : ""}`;
  const units = ["Ko", "Mo", "Go", "To"];
  let v = bytes / 1024;
  let i = 0;
  while (v >= 1024 && i < units.length - 1) {
    v /= 1024;
    i++;
  }
  return `${v.toFixed(2).replace(".", ",")} ${units[i]}`;
}

/** Fin d'une exclusion : « jusqu'à 14:05 », « jusqu'au 23/12/2026 à 14:05 ». */
export function untilLabel(t: number, now = Date.now()): string {
  return sameDay(t, now) ? `jusqu'à ${timeOnly(t)}` : `jusqu'au ${shortDate(t)} à ${timeOnly(t)}`;
}

/** Durée d'un appel : « quelques secondes », « 2 minutes », « une heure ». */
export function callDuration(ms: number): string {
  const s = Math.round(ms / 1000);
  if (s < 60) return "quelques secondes";
  const m = Math.round(s / 60);
  if (m < 60) return m === 1 ? "une minute" : `${m} minutes`;
  const h = Math.round(m / 60);
  return h === 1 ? "une heure" : `${h} heures`;
}

/** Valeur d'un champ « datetime-local » : heure de cet appareil, à la minute. */
export function localInput(t: number): string {
  const d = new Date(t);
  const p = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())}T${p(d.getHours())}:${p(d.getMinutes())}`;
}
/** Minuteur de salon vocal « 4:35:04 ». */
export function clock(ms: number): string {
  const s = Math.max(0, Math.floor(ms / 1000));
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const sec = s % 60;
  return h > 0 ? `${h}:${pad(m)}:${pad(sec)}` : `${pad(m)}:${pad(sec)}`;
}

/** Temps restant d'un message éphémère : « 59 min », « 3 h », « 2 j ». */
export function remaining(ms: number): string {
  const s = Math.max(0, Math.floor(ms / 1000));
  if (s < 60) return `${s} s`;
  const m = Math.floor(s / 60);
  if (m < 60) return `${m} min`;
  const h = Math.floor(m / 60);
  if (h < 48) return `${h} h`;
  return `${Math.floor(h / 24)} j`;
}

/** Durée réglable (invitations, éphémère) : « 30 minutes », « 1 heure », « 7 jours », « Jamais ». */
export function durationLabel(seconds: number | null): string {
  if (seconds === null) return "Jamais";
  if (seconds < 3600) return `${Math.round(seconds / 60)} minutes`;
  if (seconds < 86400) {
    const h = Math.round(seconds / 3600);
    return h === 1 ? "1 heure" : `${h} heures`;
  }
  const d = Math.round(seconds / 86400);
  return d === 1 ? "1 jour" : `${d} jours`;
}

export function plural(n: number, one: string, many: string): string {
  return `${n} ${n > 1 ? many : one}`;
}
