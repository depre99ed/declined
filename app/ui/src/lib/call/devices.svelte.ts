// Liste réactive des appareils audio/vidéo, tenue à jour quand on branche ou débranche.
import type { MediaDevice } from "../api/types";

class Devices {
  list = $state<MediaDevice[]>([]);
  private listening = false;

  async refresh() {
    if (!navigator.mediaDevices) return;
    const all = await navigator.mediaDevices.enumerateDevices();
    const names = { audioinput: "Micro", audiooutput: "Sortie audio", videoinput: "Caméra" };
    // « default » et « communications » sont des doublons de Windows : le choix « par défaut » les remplace.
    this.list = all
      .filter((d) => d.deviceId && d.deviceId !== "default" && d.deviceId !== "communications")
      .map((d, i) => ({ id: d.deviceId, kind: d.kind, label: d.label || `${names[d.kind]} ${i + 1}` }));
  }

  watch(onchange: () => void) {
    if (this.listening || !navigator.mediaDevices) return;
    this.listening = true;
    navigator.mediaDevices.addEventListener("devicechange", async () => {
      await this.refresh();
      onchange();
    });
    void this.refresh();
  }

  of(kind: MediaDevice["kind"]) {
    return this.list.filter((d) => d.kind === kind);
  }
}

export const devices = new Devices();
