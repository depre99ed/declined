// Les voix proposées : mêmes libellés et mêmes phrases dans les paramètres, le questionnaire et le menu du micro.
import type { Settings } from "../api/types";

export const VOICE_MODES: { value: Settings["voiceChange"]; label: string; text: string }[] = [
  { value: "off", label: "Normale", text: "Ta vraie voix." },
  { value: "very_low", label: "Très grave", text: "Beaucoup plus grave que la tienne." },
  { value: "low", label: "Grave", text: "Un peu plus grave que la tienne." },
  { value: "high", label: "Aiguë", text: "Un peu plus aiguë que la tienne." },
  { value: "very_high", label: "Très aiguë", text: "Beaucoup plus aiguë que la tienne." },
  { value: "report", label: "Reportage", text: "Comme un témoin anonyme à la télé. Gêne beaucoup la reconnaissance, sans garantir l'anonymat : tes mots, ton accent et ton rythme restent." },
];
