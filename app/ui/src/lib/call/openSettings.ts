// Un seul endroit pour ouvrir « Voix et vidéo » depuis l'appel.
import { ui } from "../state/ui.svelte";
import UserSettings from "../components/settings/UserSettings.svelte";

export function openVoiceSettings() {
  ui.openModal(UserSettings, { page: "voice" });
}
