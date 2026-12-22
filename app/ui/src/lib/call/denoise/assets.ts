// Moteur et poids, intégrés au code en base64 : la règle de sécurité de l'appli interdit d'aller chercher
// un fichier par le réseau, même local. Ce module n'est chargé qu'au premier appel ou au test du micro.
import wasm from "./engine/declined_denoise.wasm?url&inline";
import weights from "./engine/strong.bin?url&inline";

function bytes(dataUrl: string): Uint8Array<ArrayBuffer> {
  const s = atob(dataUrl.slice(dataUrl.indexOf(",") + 1));
  const out = new Uint8Array(s.length);
  for (let i = 0; i < s.length; i++) out[i] = s.charCodeAt(i);
  return out;
}

export const readWasm = () => bytes(wasm);
export const readWeights = () => bytes(weights);
