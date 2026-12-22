// Menus de l'appel : participant (volume, modération), micro, caméra, partage.
import type * as T from "../api/types";
import { core, errorText } from "../state/core.svelte";
import { ui, type MenuItem } from "../state/ui.svelte";
import { userMenuItems } from "../menus";
import { call } from "./call.svelte";
import { SCREEN_PRESETS, type ScreenQuality } from "./codecs";
import { devices } from "./devices.svelte";
import type { MediaDevice } from "../api/types";

const pct = (v: number) => `${Math.round(v * 100)} %`;
const NOISE = { off: "Désactivée", standard: "Standard", strong: "Forte" };
const VOICE = { off: "Ma vraie voix", low: "Plus grave", high: "Plus aiguë", neutral: "Neutre" };
const fail = (e: unknown) => ui.toast("error", errorText(e));

export function participantMenu(s: T.VoiceState, serverId?: T.Id | null, stream = false): MenuItem[] {
  const base = userMenuItems(s.userId, { serverId });
  if (core.isMe(s.userId)) return base;
  const items: MenuItem[] = [];
  if (stream) {
    items.push({ kind: "slider", title: "Volume du partage", value: call.volumeOf(s.userId, "stream"), min: 0, max: 2, format: pct, oninput: (v) => call.setVolume(s.userId, v, "stream") });
    if (call.watching.has(s.userId)) items.push({ label: "Arrêter de regarder", onclick: () => call.unwatch(s.userId) });
  } else {
    items.push({ kind: "slider", title: "Volume de la personne", value: call.volumeOf(s.userId), min: 0, max: 2, format: pct, oninput: (v) => call.setVolume(s.userId, v) });
    items.push({ label: "Rendre muet pour moi", checked: call.isLocallyMuted(s.userId), onclick: () => call.toggleLocalMute(s.userId) });
  }
  const [mute, move] = (["MUTE_MEMBERS", "MOVE_MEMBERS"] as const).map((p) => !!serverId && core.canIn(s.channelId, p));
  if (mute || move) {
    items.push({ kind: "separator" });
    if (mute)
      items.push({ label: "Couper le micro pour tous", danger: true, checked: s.serverMute, onclick: () => void core.backend.serverMuteMember({ channelId: s.channelId, userId: s.userId, muted: !s.serverMute }).catch(fail) });
    if (move) items.push({ label: "Déconnecter du salon", danger: true, onclick: () => void core.backend.disconnectMember({ channelId: s.channelId, userId: s.userId }).catch(fail) });
  }
  return [...items, { kind: "separator" }, ...base];
}

function deviceItems(kind: MediaDevice["kind"], current: string | null, pick: (id: string | null) => void): MenuItem[] {
  return [{ id: null as string | null, label: "Par défaut (Windows)" }, ...devices.of(kind)].map((d) => ({ label: d.label, radio: true, checked: current === d.id, onclick: () => pick(d.id) }));
}

export function micMenu(openSettings: () => void): MenuItem[] {
  const s = core.settings!;
  return [
    { label: "Micro", hint: name("audioinput", s.inputDeviceId), submenu: deviceItems("audioinput", s.inputDeviceId, (id) => core.setSettings({ inputDeviceId: id })) },
    { label: "Sortie audio", hint: name("audiooutput", s.outputDeviceId), submenu: deviceItems("audiooutput", s.outputDeviceId, (id) => core.setSettings({ outputDeviceId: id })) },
    { kind: "separator" },
    { kind: "slider", title: "Volume du micro", value: s.inputVolume, min: 0, max: 2, format: pct, oninput: volumeSetter("inputVolume") },
    { kind: "slider", title: "Volume de sortie", value: s.outputVolume, min: 0, max: 2, format: pct, oninput: volumeSetter("outputVolume") },
    { kind: "separator" },
    { label: "Suppression du bruit", hint: NOISE[s.noiseSuppression], submenu: (Object.keys(NOISE) as (keyof typeof NOISE)[]).map((m) => ({ label: NOISE[m], radio: true, checked: s.noiseSuppression === m, onclick: () => core.setSettings({ noiseSuppression: m }) })) },
    { label: "Modifier ma voix", hint: VOICE[s.voiceChange], submenu: (Object.keys(VOICE) as (keyof typeof VOICE)[]).map((m) => ({ label: VOICE[m], radio: true, checked: s.voiceChange === m, onclick: () => core.setSettings({ voiceChange: m }) })) },
    { label: "Appuyer pour parler", checked: s.pushToTalk, onclick: () => (!s.pushToTalk && !s.pushToTalkKey ? openSettings() : core.setSettings({ pushToTalk: !s.pushToTalk })) },
    { kind: "separator" },
    { label: "Réglages de la voix", onclick: openSettings },
  ];
}

/** Le curseur bouge en continu : effet immédiat, enregistrement une fois immobile. */
function volumeSetter(key: "inputVolume" | "outputVolume") {
  let timer: ReturnType<typeof setTimeout>;
  return (v: number) => {
    if (key === "inputVolume") call.engine?.audio.setMicVolume(v);
    else call.engine?.audio.setMasterVolume(v);
    clearTimeout(timer);
    timer = setTimeout(() => core.setSettings({ [key]: v }), 250);
  };
}

function name(kind: MediaDevice["kind"], id: string | null): string {
  return id ? (devices.of(kind).find((d) => d.id === id)?.label ?? "Appareil débranché") : "Par défaut (Windows)";
}

export function cameraMenu(openSettings: () => void): MenuItem[] {
  const s = core.settings!;
  return [...deviceItems("videoinput", s.videoDeviceId, (id) => core.setSettings({ videoDeviceId: id })), { kind: "separator" }, { label: "Réglages de la vidéo", onclick: openSettings }];
}

export function screenMenu(change: () => void): MenuItem[] {
  return [
    { label: "Qualité", hint: SCREEN_PRESETS[call.quality].label, submenu: (Object.keys(SCREEN_PRESETS) as ScreenQuality[]).map((q) => ({ label: SCREEN_PRESETS[q].label, radio: true, checked: call.quality === q, onclick: () => call.setScreenQuality(q) })) },
    { label: "Partager autre chose", onclick: change },
    { kind: "separator" },
    { label: "Arrêter le partage", danger: true, onclick: () => call.stopScreen() },
  ];
}

/** Ouvre un menu au-dessus d'un bouton (barres en bas de la fenêtre). */
export function menuAbove(el: HTMLElement, items: MenuItem[], label: string, shift = 80) {
  const r = el.getBoundingClientRect();
  const h = items.reduce((n, i) => n + (i.kind === "separator" ? 17 : i.kind === "slider" ? 54 : i.kind === "reactions" ? 60 : i.hint ? 46 : 36), 18);
  ui.contextMenu = { x: Math.max(8, r.left - shift), y: Math.max(8, r.top - 8 - h), items, label };
}
