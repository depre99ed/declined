// Menus de l'appel : participant (volume, modération), micro, caméra, partage.
import { isPhone } from "../util/platform";
import type * as T from "../api/types";
import { core, errorText } from "../state/core.svelte";
import { ui, type MenuItem } from "../state/ui.svelte";
import { userMenuItems } from "../menus";
import { words } from "../util/words";
import { call, type Tile } from "./call.svelte";
import { SCREEN_PRESETS, type ScreenQuality } from "./codecs";
import { devices } from "./devices.svelte";
import type { MediaDevice } from "../api/types";
import { VOICE_MODES } from "./voiceModes";

const pct = (v: number) => `${Math.round(v * 100)} %`;
const NOISE = { off: "Désactivée", standard: "Standard", strong: "Forte" };
const fail = (e: unknown) => ui.toast("error", errorText(e));

/** Menu d'une vignette : ce qu'on peut faire de l'image, puis le menu de la personne. */
export function tileMenu(tile: Tile, serverId: T.Id | null, change: () => void, openSettings: () => void): MenuItem[] {
  const s = tile.state;
  const screen = tile.kind === "screen";
  const big = call.focus === tile.key;
  const view: MenuItem[] = [];
  if (!screen || core.isMe(s.userId) || call.watching.has(s.userId)) view.push({ label: big ? "Revenir à la grille" : "Agrandir", onclick: () => (call.focus = big ? null : tile.key) });
  view.push({ label: call.full ? "Quitter le plein écran" : "Plein écran", onclick: () => showFull(tile) });
  if (!core.isMe(s.userId)) return [...participantMenu(s, serverId, screen, view)];
  const own: MenuItem[] = screen
    ? screenMenu(change)
    : [{ label: call.camera ? "Couper la caméra" : "Activer la caméra", onclick: () => void call.toggleCamera() }, { label: "Choisir la caméra", submenu: cameraMenu(openSettings) }];
  return [...own, { kind: "separator" }, ...view, { kind: "separator" }, ...participantMenu(s, serverId)];
}

/** Plein écran sur cette image. Un partage pas encore regardé s'ouvre du même coup. */
export function showFull(tile: Tile) {
  if (tile.kind === "screen" && !core.isMe(tile.state.userId)) call.watch(tile.state.userId);
  call.focus = tile.key;
  void call.toggleFull();
}

export function participantMenu(s: T.VoiceState, serverId?: T.Id | null, stream = false, view: MenuItem[] = []): MenuItem[] {
  const base = userMenuItems(s.userId, { serverId });
  if (core.isMe(s.userId)) return base;
  const items: MenuItem[] = [];
  if (stream) {
    if (!call.watching.has(s.userId)) items.push({ label: "Regarder le stream", onclick: () => call.watch(s.userId) });
    items.push({ kind: "slider", title: "Volume du partage", value: call.volumeOf(s.userId, "stream"), min: 0, max: 2, format: pct, oninput: (v) => call.setVolume(s.userId, v, "stream") });
    items.push({ label: "Couper le son du partage", checked: call.isStreamMuted(s.userId), onclick: () => call.toggleStreamMute(s.userId) });
    if (call.watching.has(s.userId)) items.push({ label: "Arrêter de regarder", onclick: () => call.unwatch(s.userId) });
  } else {
    if (s.streaming && !call.watching.has(s.userId)) items.push({ label: "Regarder le stream", onclick: () => call.openStream(s) });
    items.push({ kind: "slider", title: "Volume de la personne", value: call.volumeOf(s.userId), min: 0, max: 2, format: pct, oninput: (v) => call.setVolume(s.userId, v) });
    items.push({ label: "Rendre muet pour moi", checked: call.isLocallyMuted(s.userId), onclick: () => call.toggleLocalMute(s.userId) });
    if (s.video) items.push({ label: "Masquer sa caméra", checked: call.hidden.has(s.userId), onclick: () => call.toggleHidden(s.userId) });
  }
  if (view.length) items.push({ kind: "separator" }, ...view);
  const [mute, move] = (["MUTE_MEMBERS", "MOVE_MEMBERS"] as const).map((p) => !!serverId && core.canIn(s.channelId, p));
  if (mute || move) {
    items.push({ kind: "separator" });
    if (mute)
      items.push({ label: "Couper le micro pour tous", danger: true, checked: s.serverMute, onclick: () => void core.backend.serverMuteMember({ channelId: s.channelId, userId: s.userId, muted: !s.serverMute }).catch(fail) });
    const others = move ? (core.server(serverId)?.channels ?? []).filter((c) => c.kind === "voice" && c.id !== s.channelId) : [];
    if (others.length) items.push({ label: "Déplacer vers", submenu: others.map((c) => ({ label: c.name, onclick: () => void core.backend.moveMember({ channelId: s.channelId, userId: s.userId, toChannelId: c.id }).catch(fail) })) });
    if (move) items.push({ label: "Déconnecter du salon", danger: true, onclick: () => void core.backend.disconnectMember({ channelId: s.channelId, userId: s.userId }).catch(fail) });
  }
  return [...items, { kind: "separator" }, ...base];
}

function deviceItems(kind: MediaDevice["kind"], current: string | null, pick: (id: string | null) => void): MenuItem[] {
  return [{ id: null as string | null, label: words.defaultDevice }, ...devices.of(kind)].map((d) => ({ label: d.label, radio: true, checked: current === d.id, onclick: () => pick(d.id) }));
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
    { label: "Modifier ma voix", hint: VOICE_MODES.find((m) => m.value === s.voiceChange)?.label, submenu: VOICE_MODES.map((m) => ({ label: m.label, radio: true, checked: s.voiceChange === m.value, onclick: () => core.setSettings({ voiceChange: m.value }) })) },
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
  return id ? (devices.of(kind).find((d) => d.id === id)?.label ?? "Appareil débranché") : words.defaultDevice;
}

export function cameraMenu(openSettings: () => void): MenuItem[] {
  const s = core.settings!;
  return [...deviceItems("videoinput", s.videoDeviceId, (id) => core.setSettings({ videoDeviceId: id })), { kind: "separator" }, { label: "Réglages de la vidéo", onclick: openSettings }];
}

export function screenMenu(change: () => void): MenuItem[] {
  return [
    { label: "Qualité", hint: SCREEN_PRESETS[call.quality].label, submenu: (Object.keys(SCREEN_PRESETS) as ScreenQuality[]).map((q) => ({ label: SCREEN_PRESETS[q].label, radio: true, checked: call.quality === q, onclick: () => call.setScreenQuality(q) })) },
    ...(isPhone ? [] : [{ label: "Partager autre chose", onclick: change }]),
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
