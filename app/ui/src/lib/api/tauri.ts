// Implémentation réelle : tout passe par la commande unique `core` (voir App::dispatch côté Rust).
// Quelques méthodes ont besoin de la coque (dialogues, octets bruts, médias) et sont écrites ici.
import { Channel, invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { Backend } from "./backend";
import type * as T from "./types";
import { learnFiles } from "../util/files";
import { isPhone } from "../util/platform";

const core = (method: string, args?: unknown) => invoke("core", { method, args: args ?? {} });

// Les boîtes de dialogue sont ouvertes par la coque : le cœur n'accepte que les fichiers qui y ont
// été choisis (ou déposés sur la fenêtre).
const save = (defaultName: string) => invoke<string | null>("pick_save", { defaultName });

/** Taille et aperçu d'un fichier que l'utilisateur vient de choisir ; le cœur refuse tout autre chemin. */
const describe = (path: string) => core("describeFile", { path }) as Promise<T.FileInfo>;

/** Trames d'appel sur Android : un canal à part. Le pont ordinaire y écrirait chaque octet en toutes lettres.
 *  Octets bruts, ou base64 si le moteur d'affichage du téléphone est trop ancien : Android le dit en réponse à « ready ». */
interface PhoneMedia {
  postMessage(m: ArrayBufferLike | string): void;
  onmessage: ((e: MessageEvent<ArrayBuffer | string>) => void) | null;
}
const phoneMedia = (globalThis as { declinedMedia?: PhoneMedia }).declinedMedia;
let rawBytes = false;

function toText(b: Uint8Array): string {
  let s = "";
  for (let i = 0; i < b.length; i += 0x8000) s += String.fromCharCode(...b.subarray(i, i + 0x8000));
  return btoa(s);
}
const fromText = (t: string) => Uint8Array.from(atob(t), (c) => c.charCodeAt(0));

const special: Partial<Backend> = {
  // À l'écran, les messages de service (« X a épinglé… ») se mêlent aux vrais.
  listMessages: (a) => core("listMessages", { ...a, notices: true }) as Promise<T.MessagePage>,
  getMessagesAround: (a) => core("getMessagesAround", { ...a, notices: true }) as Promise<T.MessagePage>,
  async pickFiles({ multiple, images }) {
    const paths = await invoke<string[]>("pick_files", { multiple, images: images ?? false });
    const known = learnFiles(paths, describe);
    // Une icône ou une photo de profil s'affiche dès qu'elle est choisie : son aperçu doit être prêt.
    if (images) await known;
    return paths;
  },
  async clipboardFiles() {
    const paths = await invoke<string[]>("clipboard_files");
    void learnFiles(paths, describe);
    return paths;
  },
  pickSavePath: ({ defaultName }) => save(defaultName),
  // Android : le pont ne porte que du texte. En base64, une photo passe en un instant ; en liste de nombres, en secondes.
  stageFile: ({ name, bytes }) =>
    isPhone ? invoke<string>("phone_stage", { name, data: toText(bytes) }) :
    invoke<string>("stage_file", bytes, { headers: { "x-name": encodeURIComponent(name) } }),
  idleMs: () => invoke<number>("idle_ms"),
  journal: ({ on }) => invoke<[boolean, T.JournalLine[]]>("journal", { on: on ?? null }),
  rest: ({ on }) => invoke("rest", { on }),
  overlayUpdate: ({ content }) => invoke<{ missing: string[] }>("overlay_update", { content }),
  overlayAvatar: ({ url }) => invoke<void>("overlay_avatar", { url }),
  appIcon: ({ name }) => invoke<string>("app_icon", { name }),
  copyText: ({ text, guard }) => invoke<void>("copy_text", { text, guard }),
  phoneState: async () => (isPhone ? invoke<T.PhoneState>("phone_state") : null),
  phoneWatch: async () => (isPhone ? invoke<T.PhoneWatch | null>("phone_watch") : null),
  phoneAsk: async ({ what }) => isPhone && invoke<boolean>("phone_ask", { what }),
  phoneOpenMode: ({ mode, password }) => invoke<void>("phone_open_mode", { mode, password }),
  async phonePhotos() {
    const paths = await invoke<string[]>("phone_photos");
    void learnFiles(paths, describe);
    return paths;
  },
  async phoneCamera() {
    const data = await invoke<string | null>("phone_camera");
    return data ? new File([fromText(data).slice()], "photo.jpg", { type: "image/jpeg" }) : null;
  },
  phoneRoutes: async () => (isPhone ? invoke<T.AudioRoute[]>("phone_routes") : []),
  phoneRoute: ({ id }) => invoke<void>("phone_route", { id }),
  onPhoneRequest(handler) {
    if (!isPhone) return () => {};
    const un = listen<{ stale: boolean }>("phone-request", (e) => handler(e.payload));
    return () => void un.then((f) => f());
  },
  firewallStatus: () => invoke<T.FirewallState>("firewall_status"),
  firewallAllow: () => invoke<boolean>("firewall_allow"),
  torStatus: () => invoke<T.TorStatus>("tor_status"),
  torBridges: () => invoke<T.TorBridges>("tor_bridges"),
  torSetBridges: ({ text }) => invoke<void>("tor_set_bridges", { text }),
  updateCheck: ({ manual }) => invoke<T.UpdateInfo>("update_check", { manual }),
  updateInstall({ onProgress }) {
    const progress = new Channel<number>();
    progress.onmessage = onProgress;
    return invoke<void>("update_install", { progress });
  },
  async saveAttachment({ attachmentId }) {
    const name = await core("attachmentName", { attachmentId });
    const path = await save(String(name));
    if (!path) return null;
    await core("saveAttachment", { attachmentId, path });
    return path;
  },
  sendMediaFrame(frame) {
    if (phoneMedia) return phoneMedia.postMessage(!rawBytes ? toText(frame) : frame.buffer.byteLength === frame.byteLength ? frame.buffer : frame.slice().buffer);
    void invoke("media_send", frame).catch(() => {});
  },
  subscribeMedia(handler) {
    const [channel, video] = [new Channel<ArrayBuffer>(), new Channel<ArrayBuffer>()];
    let active = true;
    if (phoneMedia) {
      phoneMedia.onmessage = ({ data }) => {
        if (data === "bytes" || data === "text") rawBytes = data === "bytes";
        else if (active) handler(typeof data === "string" ? fromText(data) : new Uint8Array(data));
      };
      phoneMedia.postMessage("ready"); // Android ne répond qu'à qui lui a déjà parlé
    }
    channel.onmessage = video.onmessage = (b) => active && handler(new Uint8Array(b));
    void invoke("media_subscribe", { channel, video });
    return () => {
      active = false;
    };
  },
  subscribe(handler) {
    const un = listen<T.CoreEvent>("core-event", (e) => handler(e.payload));
    return () => void un.then((f) => f());
  },
};

/** Les autres méthodes de Backend sont transmises telles quelles au cœur. */
export const TauriBackend = class {
  constructor() {
    return new Proxy(special, {
      get(target, prop) {
        if (typeof prop !== "string" || prop === "then") return undefined;
        return (target as Record<string, unknown>)[prop] ?? ((args?: unknown) => core(prop, args));
      },
    }) as object;
  }
} as unknown as new () => Backend;
