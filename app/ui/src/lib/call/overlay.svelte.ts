// Affichage en jeu : dit à la coque qui est dans l'appel. Elle seule décide de le montrer (verrouillage, mode
// fantôme, Declined devant) et le dessine ; ici, au plus dix envois par seconde, seulement si quelque chose change.
import type * as T from "../api/types";
import { core } from "../state/core.svelte";
import { colorFor } from "../util/avatar";
import { call } from "./call.svelte";

const EVERY = 100;
export const PREVIEW_MS = 6000;

class OverlayPreview {
  on = $state(false);
  private timer: ReturnType<typeof setTimeout> | null = null;

  show() {
    this.on = true;
    if (this.timer) clearTimeout(this.timer);
    this.timer = setTimeout(() => (this.on = false), PREVIEW_MS);
  }
}
export const overlayPreview = new OverlayPreview();

function person(userId: T.Id, serverId: T.Id | undefined, state: { muted: boolean; deaf: boolean; speaking: boolean }): T.OverlayPerson {
  const name = core.displayName(userId, serverId);
  const url = core.avatarUrl(userId, serverId);
  const persona = core.asPersona(userId, serverId);
  const username = (core.isMe(userId) ? core.me?.username : core.users[userId]?.username) ?? name;
  // Sans photo (image dessinée par l'interface), la coque fait la même initiale sur la même couleur.
  return { name, color: colorFor(persona ? name : username), avatar: url && !url.startsWith("data:") ? url : null, ...state };
}

function content(): T.OverlayContent | null {
  const s = core.settings;
  if (!s || !core.me || s.ghostMode) return null;
  const look = { corner: s.overlayCorner, size: s.overlaySize, speakingOnly: s.overlaySpeakingOnly, opacity: s.overlayOpacity, enabled: s.overlayEnabled };
  if (overlayPreview.on) {
    const me = person(core.me.userId, undefined, { muted: false, deaf: false, speaking: true });
    const sample = (name: string, muted: boolean): T.OverlayPerson => ({ name, color: colorFor(name), avatar: null, muted, deaf: false, speaking: false });
    return { ...look, speakingOnly: false, preview: true, people: [me, sample("Alex", false), sample("Sam", true)] };
  }
  if (!s.overlayEnabled || !call.channelId) return null;
  const serverId = call.server?.id;
  const people = call.participants.map((p) => person(p.userId, serverId, { muted: p.selfMute || p.serverMute, deaf: p.selfDeaf || p.serverDeaf, speaking: call.isSpeaking(p) }));
  return { ...look, preview: false, people };
}

export function startOverlay(): () => void {
  let wanted: T.OverlayContent | null = null;
  let sent: string | undefined;
  let last = 0;
  let timer: ReturnType<typeof setTimeout> | null = null;
  const asked = new Set<string>();

  const flush = () => {
    timer = null;
    // Au tout début, rien n'est encore chargé : rien à dire à la coque.
    if (!core.settings && sent === undefined) return;
    const key = JSON.stringify([call.channelId, wanted]);
    if (key === sent) return;
    sent = key;
    last = performance.now();
    core.backend
      .overlayUpdate({ content: wanted })
      .then(({ missing }) => {
        for (const url of missing) {
          if (asked.has(url)) continue;
          asked.add(url);
          core.backend
            .overlayAvatar({ url })
            .catch(() => {})
            .finally(() => asked.delete(url));
        }
      })
      .catch(() => (sent = undefined));
  };

  $effect(() => {
    wanted = content();
    if (timer) return;
    const wait = last + EVERY - performance.now();
    if (wait > 0) timer = setTimeout(flush, wait);
    else flush();
  });

  return () => {
    if (timer) clearTimeout(timer);
  };
}
