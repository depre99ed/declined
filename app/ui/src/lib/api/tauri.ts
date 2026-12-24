// Implémentation réelle : tout passe par la commande unique `core` (voir App::dispatch côté Rust).
// Quelques méthodes ont besoin de la coque (dialogues, octets bruts, médias) et sont écrites ici.
import { Channel, invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { Backend } from "./backend";
import type * as T from "./types";
import { learnFiles } from "../util/files";

const core = (method: string, args?: unknown) => invoke("core", { method, args: args ?? {} });

// Les boîtes de dialogue sont ouvertes par la coque : le cœur n'accepte que les fichiers qui y ont
// été choisis (ou déposés sur la fenêtre).
const save = (defaultName: string) => invoke<string | null>("pick_save", { defaultName });

/** Taille et aperçu d'un fichier que l'utilisateur vient de choisir ; le cœur refuse tout autre chemin. */
const describe = (path: string) => core("describeFile", { path }) as Promise<T.FileInfo>;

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
  stageFile: ({ name, bytes }) =>
    invoke<string>("stage_file", bytes, { headers: { "x-name": encodeURIComponent(name) } }),
  idleMs: () => invoke<number>("idle_ms"),
  journal: ({ on }) => invoke<[boolean, T.JournalLine[]]>("journal", { on: on ?? null }),
  rest: ({ on }) => invoke("rest", { on }),
  overlayUpdate: ({ content }) => invoke<{ missing: string[] }>("overlay_update", { content }),
  overlayAvatar: ({ url }) => invoke<void>("overlay_avatar", { url }),
  copyText: ({ text, guard }) => invoke<void>("copy_text", { text, guard }),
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
    void invoke("media_send", frame).catch(() => {});
  },
  subscribeMedia(handler) {
    const [channel, video] = [new Channel<ArrayBuffer>(), new Channel<ArrayBuffer>()];
    let active = true;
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
