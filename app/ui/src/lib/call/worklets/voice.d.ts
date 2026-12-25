export type VoiceMode = "off" | "very_low" | "low" | "high" | "very_high" | "report";
/** Retard ajouté, en échantillons à 48 kHz. */
export const VOICE_LATENCY: number;
export class VoiceShift {
  constructor(mode: VoiceMode, random?: () => number);
  setMode(mode: VoiceMode): void;
  /** Mono, 48 kHz. La sortie a VOICE_LATENCY échantillons de retard. */
  process(input: Float32Array | undefined, output: Float32Array): void;
}
