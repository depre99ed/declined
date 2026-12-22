// Réorganisation des serveurs et des salons : glisser-déposer, et mêmes actions au clavier par les menus.
import type * as T from "../api/types";
import { core, errorText } from "./core.svelte";
import { ui } from "./ui.svelte";

class DragState {
  kind = $state<"server" | "folder" | "channel" | null>(null);
  id = $state<T.Id | null>(null);
  overId = $state<T.Id | null>(null);
  after = $state(false);
  /** Déposer DANS la cible (dossier) au lieu d'à côté. */
  into = $state(false);

  start(e: DragEvent, kind: "server" | "folder" | "channel", id: T.Id) {
    this.kind = kind;
    this.id = id;
    e.stopPropagation();
    if (e.dataTransfer) {
      e.dataTransfer.effectAllowed = "move";
      e.dataTransfer.setData("application/x-declined", id);
    }
  }
  over(e: DragEvent, kind: "server" | "channel", id: T.Id) {
    if (this.kind !== kind || this.id === id) return;
    e.preventDefault();
    e.stopPropagation();
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    this.overId = id;
    this.after = e.clientY > r.top + r.height / 2;
    this.into = false;
  }
  /** Colonne des serveurs. `inside` : serveur d'un dossier ouvert ; `open` : tête d'un dossier ouvert. */
  overRail(e: DragEvent, id: T.Id, { inside = false, open = false } = {}) {
    if ((this.kind !== "server" && this.kind !== "folder") || (inside && this.kind === "folder")) return;
    e.stopPropagation();
    if (this.id === id) {
      this.overId = null;
      return;
    }
    e.preventDefault();
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    const y = (e.clientY - r.top) / r.height;
    this.overId = id;
    this.into = this.kind === "server" && !inside && id !== "end" && y > (open ? 0.1 : 0.25) && (open || y < 0.75);
    this.after = !this.into && y > 0.5;
  }
  end() {
    this.kind = this.id = this.overId = null;
    this.into = false;
  }
  mark(id: T.Id): string {
    return this.overId === id ? (this.into ? "drop-into" : this.after ? "drop-after" : "drop-before") : "";
  }
}
export const drag = new DragState();

const fail = (e: unknown) => ui.toast("error", errorText(e));

export const sortedServers = () => [...core.servers].sort((a, b) => a.position - b.position);

/** Élément de la colonne : un serveur seul, ou un dossier et ses serveurs. */
export interface RailEntry {
  id: T.Id;
  folder: T.ServerFolder | null;
  servers: T.Server[];
}

/** La colonne de haut en bas. Un dossier se place là où se trouve le premier de ses serveurs. */
export function railEntries(): RailEntry[] {
  const servers = sortedServers();
  const of = new Map<T.Id, RailEntry>();
  for (const folder of core.folders) {
    const e: RailEntry = { id: folder.id, folder, servers: folder.serverIds.flatMap((id) => servers.find((s) => s.id === id) ?? []) };
    if (e.servers.length > 1) for (const s of e.servers) of.set(s.id, e);
  }
  return [...new Set(servers.map((s) => of.get(s.id) ?? alone(s)))];
}

const alone = (s: T.Server): RailEntry => ({ id: s.id, folder: null, servers: [s] });
const without = (list: RailEntry[], id: T.Id) => list.map((e) => ({ ...e, servers: e.servers.filter((s) => s.id !== id) })).filter((e) => e.servers.length);

export const folderName = (f: T.ServerFolder) => f.name || f.serverIds.flatMap((id) => core.server(id)?.name ?? []).join(", ");

async function saveFolders(folders: T.ServerFolder[]) {
  core.folders = folders;
  await core.backend.setServerFolders({ folders: $state.snapshot(folders) as T.ServerFolder[] });
}

/** Enregistre la colonne telle quelle. Un dossier d'un seul serveur disparaît. */
async function saveRail(entries: RailEntry[]) {
  const ids = entries.flatMap((e) => e.servers.map((s) => s.id));
  const folders = entries.flatMap((e) => (e.folder && e.servers.length > 1 ? [{ ...e.folder, serverIds: e.servers.map((s) => s.id) }] : []));
  ids.forEach((id, i) => {
    const s = core.server(id);
    if (s) s.position = i;
  });
  try {
    await saveFolders(folders);
    await core.backend.reorderServers({ serverIds: ids });
  } catch (e) {
    fail(e);
    core.folders = await core.backend.getServerFolders().catch(() => core.folders);
  }
}

/** Où se trouve ce serveur ou ce dossier, parmi ses voisins. */
export function railPlace(id: T.Id): { at: number; count: number; folder: T.ServerFolder | null } {
  const list = railEntries();
  const top = list.findIndex((e) => e.id === id);
  if (top >= 0) return { at: top, count: list.length, folder: null };
  const e = list.find((x) => x.servers.some((s) => s.id === id));
  return { at: e?.servers.findIndex((s) => s.id === id) ?? -1, count: e?.servers.length ?? 0, folder: e?.folder ?? null };
}

/** Monte ou descend d'un rang, parmi ses voisins (la colonne, ou le dossier). */
export function moveInRail(id: T.Id, by: number) {
  const list = railEntries();
  const swap = <V,>(v: V[], i: number) => {
    if (i >= 0 && v[i + by]) [v[i], v[i + by]] = [v[i + by], v[i]];
  };
  const top = list.findIndex((e) => e.id === id);
  if (top >= 0) swap(list, top);
  else for (const e of list) swap(e.servers, e.servers.findIndex((s) => s.id === id));
  void saveRail(list);
}

/** Range un serveur dans un dossier, ou crée un dossier avec un autre serveur. */
export function putTogether(id: T.Id, target: T.Id, first = false) {
  const s = core.server(id);
  const list = without(railEntries(), id);
  const e = list.find((x) => x.id === target);
  if (!s || !e) return;
  e.servers = first ? [s, ...e.servers] : [...e.servers, s];
  if (!e.folder) {
    e.id = crypto.randomUUID();
    e.folder = { id: e.id, name: "", color: null, serverIds: [], open: false };
  }
  void saveRail(list);
}

/** Sort un serveur de son dossier : il se place juste après. */
export function leaveFolder(id: T.Id) {
  const s = core.server(id);
  const list = railEntries();
  const at = list.findIndex((e) => e.servers.some((x) => x.id === id));
  if (!s || at < 0) return;
  list[at] = { ...list[at], servers: list[at].servers.filter((x) => x.id !== id) };
  list.splice(at + 1, 0, alone(s));
  void saveRail(list);
}

export function undoFolder(id: T.Id) {
  void saveRail(railEntries().flatMap((e) => (e.id === id ? e.servers.map(alone) : [e])));
}

export async function setFolder(id: T.Id, patch: Partial<Pick<T.ServerFolder, "name" | "color" | "open">>) {
  await saveFolders(core.folders.map((f) => (f.id === id ? { ...f, ...patch } : f))).catch(fail);
}

export function dropInRail() {
  const { kind, id, overId, after, into } = drag;
  drag.end();
  if (!id || !overId || id === overId) return;
  if (into) return putTogether(id, overId, core.folders.find((f) => f.id === overId)?.open);
  const all = railEntries();
  const s = core.server(id);
  const moved = kind === "folder" ? all.find((e) => e.id === id) : s && alone(s);
  if (!moved) return;
  const list = kind === "folder" ? all.filter((e) => e.id !== id) : without(all, id);
  const at = overId === "end" ? list.length : list.findIndex((e) => e.id === overId);
  if (at >= 0) list.splice(at + (after ? 1 : 0), 0, moved);
  else {
    const e = list.find((x) => x.servers.some((y) => y.id === overId));
    if (!e || !s) return;
    e.servers.splice(e.servers.findIndex((y) => y.id === overId) + (after ? 1 : 0), 0, s);
  }
  void saveRail(list);
}

/** Salons d'une catégorie et d'un type, dans l'ordre affiché. */
export function siblings(s: T.Server, categoryId: T.Id | null, kind: T.ChannelKind): T.Channel[] {
  const known = new Set(s.categories.map((k) => k.id));
  return s.channels.filter((c) => c.kind === kind && (c.categoryId && known.has(c.categoryId) ? c.categoryId : null) === categoryId).sort((a, b) => a.position - b.position);
}

/** Place un salon à un rang donné, puis renumérote ceux qui ont bougé. */
export async function placeChannel(s: T.Server, c: T.Channel, categoryId: T.Id | null, index: number) {
  const list = siblings(s, categoryId, c.kind).filter((x) => x.id !== c.id);
  list.splice(Math.max(0, Math.min(index, list.length)), 0, c);
  try {
    for (const [i, x] of list.entries()) {
      if (x.position === i && x.categoryId === categoryId) continue;
      await core.backend.moveChannel({ channelId: x.id, categoryId, position: i });
    }
  } catch (e) {
    fail(e);
  }
}

export function dropOnChannel(s: T.Server, target: T.Channel) {
  const c = s.channels.find((x) => x.id === drag.id);
  const after = drag.after;
  drag.end();
  if (!c || c.id === target.id) return;
  const cat = s.categories.some((k) => k.id === target.categoryId) ? target.categoryId : null;
  const list = siblings(s, cat, c.kind).filter((x) => x.id !== c.id);
  // Texte et vocal restent groupés : déposé sur l'autre type, le salon va au bord le plus proche.
  const at = target.kind === c.kind ? list.findIndex((x) => x.id === target.id) + (after ? 1 : 0) : c.kind === "text" ? list.length : 0;
  void placeChannel(s, c, cat, at);
}

export function dropOnCategory(s: T.Server, categoryId: T.Id) {
  const c = s.channels.find((x) => x.id === drag.id);
  drag.end();
  if (c) void placeChannel(s, c, categoryId, 0);
}
