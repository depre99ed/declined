// Cinéma : comment rattraper la position commune. Moins de 80 ms d'écart : rien ; jusqu'à 1,5 s : la vitesse
// s'ajuste de 5 % au plus ; au-delà : saut. Aucune dépendance : essayé tel quel.

export const NEAR_MS = 80;
export const JUMP_MS = 1500;
const MAX_SHIFT = 0.05;

export interface Correction {
  rate: number;
  /** Position où sauter (ms), ou null. */
  seek: number | null;
}

/** `expected` : position commune ; `actual` : la mienne. En pause, on ne joue pas sur la vitesse. */
export function correct(expected: number, actual: number, playing: boolean): Correction {
  const late = expected - actual;
  const off = Math.abs(late);
  if (off < NEAR_MS) return { rate: 1, seek: null };
  if (!playing || off > JUMP_MS) return { rate: 1, seek: expected };
  return { rate: 1 + Math.max(-MAX_SHIFT, Math.min(MAX_SHIFT, late / 10_000)), seek: null };
}

/** Position commune `elapsed` ms après avoir reçu l'état. */
export const expectedAt = (positionMs: number, playing: boolean, elapsed: number) => positionMs + (playing ? Math.max(0, elapsed) : 0);
