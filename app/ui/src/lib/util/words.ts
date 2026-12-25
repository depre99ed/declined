// Les mots qui dépendent de l'appareil qu'on tient.
import { vp } from "../state/viewport.svelte";
export const words = {
  get here() {
    return vp.mobile ? "ce téléphone" : "ce PC";
  },
  get mine() {
    return vp.mobile ? "Ton téléphone" : "Ton PC";
  },
  /** « ton PC » */
  get yours() {
    return vp.mobile ? "ton téléphone" : "ton PC";
  },
  /** La machine de quelqu'un d'autre, ou d'on ne sait qui. */
  get device() {
    return vp.mobile ? "appareil" : "PC";
  },
  get devices() {
    return vp.mobile ? "appareils" : "PC";
  },
  get another() {
    return vp.mobile ? "un autre appareil" : "un autre PC";
  },
  /** « d'un PC à l'autre » */
  get across() {
    return vp.mobile ? "d'un appareil à l'autre" : "d'un PC à l'autre";
  },
  get defaultDevice() {
    return vp.mobile ? "Par défaut" : "Par défaut (Windows)";
  },
};
