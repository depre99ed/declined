// Sons hors appel : message, demande d'ami, ouverture. Un message ne sonne que si sa conversation n'est pas sous les yeux.
import type { Message } from "../api/types";
import { core } from "./core.svelte";
import { nav } from "./nav.svelte";
import { sounds, type Cue } from "../call/sounds";

let last = 0;

export function onMessageForChime(m: Message) {
  const s = core.settings;
  if (!s?.notificationSounds || core.isMe(m.authorId) || m.silent || core.me?.status === "dnd") return;
  const channel = core.channel(m.channelId);
  const dm = core.dm(m.channelId);
  // Conversation que l'interface ne connaît pas (cachée) : silence.
  if (!dm && !channel && !core.threads[m.channelId]) return;
  // Comme les notifications du cœur : messages privés et mentions seulement.
  if (!(dm && !dm.isRequest) && !m.mentionsMe) return;
  if (channel?.muted) return;
  if (document.hasFocus() && (nav.channelId === m.channelId || nav.openThread === m.channelId)) return;
  const now = Date.now();
  if (now - last < 1500) return;
  last = now;
  cue(m.mentionsMe ? "mention" : "message");
}

/** Joue un son hors appel, sur la sortie et au volume choisis. */
export function cue(c: Cue) {
  const s = core.settings;
  if (!s) return;
  sounds.setSink(s.outputDeviceId);
  sounds.volume = s.outputVolume;
  sounds.play(c);
}

/** Demande d'ami reçue. */
export function onFriendRequest() {
  if (core.settings?.notificationSounds && core.me?.status !== "dnd") cue("friend");
}

let launched = false;
/** Ouverture (la signature une fois par lancement, puis un rappel court) et verrouillage. */
export function onDoor(open: boolean) {
  const s = core.settings;
  if (!s?.launchSound || s.ghostMode || core.me?.status === "dnd") return;
  cue(open ? (launched ? "unlock" : "launch") : "lock");
  if (open) launched = true;
}
