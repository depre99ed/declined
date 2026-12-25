// Recherche de messages (dans le coffre, sur cet appareil) : la même pour le panneau du PC et la page du téléphone.
import { untrack } from "svelte";
import type { Id, Message, SearchQuery } from "../../api/types";
import { core, errorText } from "../../state/core.svelte";
import { ui } from "../../state/ui.svelte";

/** Le cœur rend cent messages à la fois : il en reste peut-être. */
const PAGE = 100;

export class MessageSearch {
  results = $state<Message[]>([]);
  loading = $state(false);
  error = $state<string | null>(null);
  hasAttachment = $state(false);
  pinnedOnly = $state(false);
  from = $state<Id | null>(null);
  more = $state(false);
  loadingMore = $state(false);
  private turn = 0;
  private text: () => string;
  private scope: () => SearchQuery["scope"];

  readonly query = $derived.by<SearchQuery>(() => ({
    text: this.text(),
    scope: this.scope(),
    fromUserId: this.from ?? undefined,
    hasAttachment: this.hasAttachment || undefined,
    pinnedOnly: this.pinnedOnly || undefined,
  }));
  readonly empty = $derived.by(() => !this.query.text && !this.from && !this.hasAttachment && !this.pinnedOnly);
  /** Résultats par conversation, dans l'ordre où elles apparaissent. */
  readonly grouped = $derived.by(() => {
    const map = new Map<string, Message[]>();
    for (const m of this.results) (map.get(m.channelId) ?? map.set(m.channelId, []).get(m.channelId)!).push(m);
    return [...map.entries()];
  });

  /** À créer pendant l'initialisation d'un composant. */
  constructor(text: () => string, scope: () => SearchQuery["scope"]) {
    this.text = text;
    this.scope = scope;
    // Une chaîne : le serveur ou la conversation se met à jour sans arrêt, la recherche non.
    const asked = $derived(JSON.stringify(this.query));
    $effect(() => {
      const q = JSON.parse(asked) as SearchQuery;
      untrack(() => void this.run(q));
    });
  }

  private async run(q: SearchQuery) {
    const mine = ++this.turn;
    this.results = [];
    this.more = false;
    this.error = null;
    this.loadingMore = false;
    this.loading = !this.empty;
    if (!this.loading) return;
    try {
      const found = await core.backend.searchMessages(q);
      if (mine !== this.turn) return; // une recherche plus récente est partie
      this.results = found;
      this.more = found.length >= PAGE;
    } catch (e) {
      if (mine === this.turn) this.error = errorText(e);
    } finally {
      if (mine === this.turn) this.loading = false;
    }
  }

  async loadMore() {
    const mine = this.turn;
    this.loadingMore = true;
    try {
      const next = await core.backend.searchMessages({ ...this.query, before: this.results[this.results.length - 1].createdAt });
      if (mine !== this.turn) return;
      const fresh = next.filter((m) => !this.results.some((r) => r.id === m.id));
      this.results = [...this.results, ...fresh];
      this.more = next.length >= PAGE && fresh.length > 0;
    } catch (e) {
      ui.toast("error", errorText(e));
    } finally {
      if (mine === this.turn) this.loadingMore = false;
    }
  }
}
