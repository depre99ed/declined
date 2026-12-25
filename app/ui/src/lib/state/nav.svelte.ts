// Navigation (où suis-je ?) + préférences d'affichage des panneaux, avec historique précédent/suivant.
import type * as T from "../api/types";
import { core } from "./core.svelte";
import { onBack, vp } from "./viewport.svelte";

export type Route =
  | { view: "friends" }
  | { view: "requests" }
  | { view: "shop" }
  | { view: "dm"; dmId: T.Id }
  | { view: "server"; serverId: T.Id; channelId: T.Id | null };

export type FriendsTab = "online" | "all" | "pending" | "blocked" | "add";

const PREFS_KEY = "declined.layout";

interface LayoutPrefs {
  showMembers: boolean;
  showDmProfile: boolean;
  sidebarWidth: number;
}

function loadPrefs(): LayoutPrefs {
  try {
    return { showMembers: true, showDmProfile: true, sidebarWidth: 303, ...JSON.parse(localStorage.getItem(PREFS_KEY) ?? "{}") };
  } catch {
    return { showMembers: true, showDmProfile: true, sidebarWidth: 303 };
  }
}

class NavStore {
  route = $state<Route>({ view: "friends" });
  /** Téléphone : la conversation (ou la page) couvre l'accueil. */
  opened = $state(false);
  /** Téléphone : l'écran d'appel est affiché (sinon, une vignette flottante). */
  callOpen = $state(false);
  /** Téléphone : la liste montre « Serveurs » (créer ou rejoindre). */
  adding = $state(false);
  /** Téléphone : salon vocal qu'on regarde avant d'y entrer. */
  voicePeek = $state<T.Id | null>(null);
  /** Téléphone : salon d'où l'on a ouvert ce fil ; le geste de retour y ramène. */
  private threadFrom: { serverId: T.Id; channelId: T.Id; threadId: T.Id } | null = null;
  friendsTab = $state<FriendsTab>("online");
  prefs = $state<LayoutPrefs>(loadPrefs());
  /** Fil ouvert dans le panneau latéral, par salon parent. */
  openThread = $state<T.Id | null>(null);
  /** Panneau de résultats de recherche ouvert. */
  searchOpen = $state(false);
  searchText = $state("");
  /** Message à mettre en évidence (saut depuis épinglés/recherche). */
  highlight = $state<{ channelId: T.Id; messageId: T.Id } | null>(null);

  private lastChannel: Record<T.Id, T.Id> = {};
  private lastHome: Route = { view: "friends" };
  private back: Route[] = [];
  private forward: Route[] = [];
  canBack = $state(false);
  canForward = $state(false);

  savePrefs() {
    localStorage.setItem(PREFS_KEY, JSON.stringify(this.prefs));
  }

  private same(a: Route, b: Route) {
    return JSON.stringify(a) === JSON.stringify(b);
  }

  /** `open` : sur téléphone, affiche aussitôt ce lieu par-dessus la liste. */
  go(r: Route, record = true, open = true) {
    this.opened = open;
    this.adding = false;
    if (this.same(r, this.route)) return;
    if (record) {
      this.back.push(this.route);
      if (this.back.length > 50) this.back.shift();
      this.forward = [];
    }
    // Une recherche appartient à son serveur ou à sa conversation : ailleurs, le champ repart vide.
    const place = (x: Route) => (x.view === "server" ? x.serverId : x.view === "dm" ? x.dmId : null);
    if (place(r) !== place(this.route)) this.searchText = "";
    this.route = r;
    this.openThread = null;
    this.searchOpen = false;
    if (r.view === "server" && r.channelId) this.lastChannel[r.serverId] = r.channelId;
    if (r.view !== "server") this.lastHome = r;
    this.canBack = this.back.length > 0;
    this.canForward = this.forward.length > 0;
  }

  /** Oublie les endroits qui ne sont plus visibles (conversation cachée, serveur quitté). */
  prune(keep: (r: Route) => boolean) {
    this.back = this.back.filter(keep);
    this.forward = this.forward.filter(keep);
    if (!keep(this.lastHome)) this.lastHome = { view: "friends" };
    if (!keep(this.route)) this.go({ view: "friends" }, false, false);
    // « Précédent » ne ramène pas à l'endroit où l'on est déjà.
    while (this.back.length && this.same(this.back[this.back.length - 1], this.route)) this.back.pop();
    this.canBack = this.back.length > 0;
    this.canForward = this.forward.length > 0;
  }

  /** Verrouillage : aucune recherche ne reste en mémoire. */
  reset() {
    this.searchText = "";
    this.searchOpen = false;
    this.highlight = null;
  }

  goBack() {
    const r = this.back.pop();
    if (!r) return;
    this.forward.push(this.route);
    this.go(r, false);
  }

  goForward() {
    const r = this.forward.pop();
    if (!r) return;
    this.back.push(this.route);
    this.go(r, false);
  }

  home() {
    this.go(this.lastHome, true, false);
  }

  /** Geste de retour, sans feuille ni page ouverte : du fil à son salon, puis à la liste. */
  leave(): boolean {
    if (!this.opened) return false;
    const t = this.threadFrom;
    this.threadFrom = null;
    if (this.openThread) this.openThread = null;
    else if (t && this.route.view === "server" && this.route.channelId === t.threadId) this.openChannel(t.serverId, t.channelId);
    else this.opened = false;
    return true;
  }

  /** Fil d'un salon : à côté sur PC, en pleine page sur téléphone. */
  showThread(id: T.Id) {
    const th = core.threads[id];
    const s = th && core.serverOfChannel(th.parentChannelId);
    if (!vp.mobile || !th || !s || core.channel(th.parentChannelId)?.forum) {
      this.openThread = id;
      return;
    }
    const from = this.opened && this.channelId === th.parentChannelId;
    this.openChannel(s.id, id);
    this.threadFrom = from ? { serverId: s.id, channelId: th.parentChannelId, threadId: id } : null;
  }

  /** Salons textuels visibles, dans l'ordre de la colonne. */
  private textChannels(s: T.Server): T.Channel[] {
    return s.channels.filter((c) => c.kind === "text").sort((a, b) => this.channelOrder(s, a) - this.channelOrder(s, b));
  }

  openServer(serverId: T.Id, record = true) {
    const s = core.server(serverId);
    if (!s) return;
    const remembered = this.lastChannel[serverId];
    const first = this.textChannels(s)[0];
    const channelId = remembered && s.channels.some((c) => c.id === remembered) ? remembered : (first?.id ?? null);
    this.go({ view: "server", serverId, channelId }, record, !vp.mobile);
  }

  /** Le salon affiché n'existe plus, ou je ne le vois plus : au premier salon visible, et l'historique l'oublie. */
  leaveChannel(serverId: T.Id, channelId: T.Id) {
    const here = (r: Route) => r.view === "server" && r.channelId === channelId;
    if (this.lastChannel[serverId] === channelId) delete this.lastChannel[serverId];
    this.openServer(serverId, false);
    if (!here(this.route)) this.prune((r) => !here(r));
  }

  /**
   * Salon ou conversation d'à côté (Alt+flèches). `unread` : seulement ce qui n'est pas lu, d'abord ici, puis
   * dans les conversations privées et les autres serveurs.
   */
  step(dir: 1 | -1, unread = false) {
    type Spot = { id: T.Id; go: () => void; unread: boolean };
    const inServer = (s: T.Server): Spot[] => this.textChannels(s).map((c) => ({ id: c.id, go: () => this.openChannel(s.id, c.id), unread: c.unread || c.mentionCount > 0 }));
    const dms: Spot[] = core.dms.filter((d) => !d.isRequest).sort((a, b) => (b.lastMessageAt ?? 0) - (a.lastMessageAt ?? 0)).map((d) => ({ id: d.id, go: () => this.openDm(d.id), unread: d.unread }));
    const s = core.server(this.serverId);
    // Dans un fil, on part de son salon.
    const at = this.channelId ? (core.threads[this.channelId]?.parentChannelId ?? this.channelId) : null;
    const pick = (list: Spot[]): Spot | undefined => {
      const i = list.findIndex((x) => x.id === at);
      const n = list.length;
      for (let k = 1; k <= n; k++) {
        const x = list[((i < 0 && dir < 0 ? 0 : i) + dir * k + n * k) % n];
        if (x.id !== at && (!unread || x.unread)) return x;
      }
    };
    const next = pick(s ? inServer(s) : dms) ?? (unread ? pick([...dms, ...core.servers.flatMap(inServer)]) : undefined);
    next?.go();
  }

  /** Ordre d'affichage : catégorie puis position (salons sans catégorie en premier). */
  channelOrder(s: T.Server, c: T.Channel): number {
    const cat = s.categories.find((k) => k.id === c.categoryId);
    return (cat ? (cat.position + 1) * 1000 : 0) + (c.kind === "voice" ? 500 : 0) + c.position;
  }

  openChannel(serverId: T.Id, channelId: T.Id) {
    if (vp.mobile && core.channel(channelId)?.kind === "voice") {
      // Au doigt, on regarde qui est là avant d'entrer.
      if (this.serverId !== serverId) this.openServer(serverId);
      if (core.call?.channelId === channelId) this.callOpen = true;
      else this.voicePeek = channelId;
      return;
    }
    this.go({ view: "server", serverId, channelId });
  }

  openDm(dmId: T.Id) {
    this.go({ view: "dm", dmId });
  }

  /** `serverId` : écrire sous l'identité que j'ai sur ce serveur. */
  async openDmWith(userId: T.Id, serverId?: T.Id | null) {
    const dm = await core.backend.openDm({ userId, serverId });
    if (!core.dm(dm.id)) core.dms.unshift(dm);
    this.openDm(dm.id);
  }

  get serverId(): T.Id | null {
    return this.route.view === "server" ? this.route.serverId : null;
  }

  /** Salon/MP actuellement affiché dans la colonne principale. */
  get channelId(): T.Id | null {
    if (vp.mobile && !this.opened) return null; // la liste seule est à l'écran
    if (this.route.view === "server") return this.route.channelId;
    if (this.route.view === "dm") return this.route.dmId;
    return null;
  }

  jumpTo(channelId: T.Id, messageId: T.Id) {
    const th = core.threads[channelId];
    if (th) {
      this.showThread(th.id);
    } else if (core.dm(channelId)) {
      this.openDm(channelId);
    } else {
      const s = core.serverOfChannel(channelId);
      if (s) this.openChannel(s.id, channelId);
    }
    this.highlight = { channelId, messageId };
    setTimeout(() => {
      if (this.highlight?.messageId === messageId) this.highlight = null;
    }, 2500);
  }
}

export const nav = new NavStore();
onBack(() => nav.leave());
