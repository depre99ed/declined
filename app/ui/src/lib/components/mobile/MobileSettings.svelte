<!-- Paramètres utilisateur sur téléphone : recherche, sommaire en cartes, puis une page par rubrique. -->
<script lang="ts">
  import { tick } from "svelte";
  import { core } from "../../state/core.svelte";
  import { nav } from "../../state/nav.svelte";
  import { ui } from "../../state/ui.svelte";
  import { openProfileEditor } from "../../open";
  import { GROUPS, PAGES, type PageId } from "../settings/pages";
  import { setGoto } from "../settings/settingsNav";
  import { fold } from "../../util/composeText";
  import { CircleUserRound, Lock, Store } from "../../icons";
  import Page from "./Page.svelte";
  import SearchField from "./SearchField.svelte";
  import type { SettingGroup, SettingItem } from "./settingsItem";
  import SettingsList from "./SettingsList.svelte";

  let { page: initial, section, onclose }: { page?: PageId; section?: string; onclose: () => void } = $props();
  // svelte-ignore state_referenced_locally
  let page = $state<PageId | null>(initial ?? null);
  // svelte-ignore state_referenced_locally
  let target = $state<string | undefined>(section);
  let query = $state("");
  let scroller = $state<HTMLDivElement>();
  const current = $derived(PAGES.find((p) => p.id === page));
  const mentions = $derived(core.dms.reduce((n, d) => n + (d.isRequest ? 0 : d.mentionCount), 0) + core.servers.reduce((n, s) => n + s.mentionCount, 0));

  function open(p: PageId, sec?: string): void {
    page = p;
    target = sec;
  }
  setGoto(open);
  $effect(() => {
    void page;
    const id = target;
    void tick().then(() => {
      if (!scroller) return;
      const el = id && scroller.querySelector<HTMLElement>(`[data-section="${id}"]`);
      scroller.scrollTo({ top: el && el !== scroller.querySelector("[data-section]") ? el.offsetTop - 8 : 0 });
    });
  });

  /** Sans objet sur un téléphone : le jeu par-dessus lequel s'afficher, le clavier, Windows, l'USB. */
  const GONE = new Set<string>(["overlay", "shortcuts"]);
  const GONE_SECTIONS = new Set(["network/parefeu", "voice/partage", "security/cleusb", "notifications/fond"]);
  // « Mode de saisie » ne reste que pour sortir d'« appuyer pour parler », réglé ailleurs.
  const gone = (id: string) => GONE_SECTIONS.has(id) || (id === "voice/mode" && !core.settings?.pushToTalk);
  const pages = $derived(PAGES.filter((p) => !GONE.has(p.id)).map((p) => ({ ...p, label: p.phone ?? p.label, sections: p.sections.filter((x) => !gone(`${p.id}/${x.id}`)).map((x) => ({ ...x, label: x.phone ?? x.label })) })));

  const s = $derived(core.settings);
  const value = (id: PageId): string | undefined =>
    id === "voice" ? (s?.pushToTalk ? "Appuyer pour parler" : "Détection de la voix") : id === "appearance" ? (s?.colorTheme ? "Mes couleurs" : s?.theme === "dark" ? "Sombre" : "Noir") : undefined;
  const groups = $derived.by((): SettingGroup[] => {
    const q = fold(query.trim());
    if (q) {
      const items = pages.flatMap((p) => p.sections.filter((x) => fold(`${p.label} ${x.label} ${x.keywords}`).includes(q)).map((x) => ({ label: x.label, sub: p.label, icon: p.icon, onclick: () => void open(p.id, x.id) })));
      return items.length ? [{ items }] : [];
    }
    return [
      ...GROUPS.map((g, i) => ({
        title: g.title ?? "Paramètres du compte",
        items: [
          ...g.pages.filter((p) => !GONE.has(p.id)).flatMap((p): SettingItem[] => [
            { label: p.phone ?? p.label, icon: p.icon, value: value(p.id), onclick: () => void open(p.id) },
            ...(p.id === "account" ? [{ label: "Profil", icon: CircleUserRound, onclick: () => void openProfileEditor() }] : []),
          ]),
          ...(i ? [] : [{ label: "Boutique", icon: Store, onclick: () => void (ui.reset(), nav.go({ view: "shop" })) }]),
        ],
      })),
      { items: [{ label: "Verrouiller", icon: Lock, danger: true, onclick: () => void core.backend.lock() }] },
    ];
  });
</script>

<Page title="Paramètres" panel left line={false} icon="close" count={mentions} onclose={onclose} onback={() => (query ? (query = "") : onclose())}>
  <div class="body scroll">
    <div class="find"><SearchField bind:value={query} placeholder="Rechercher" /></div>
    <SettingsList {groups} />
    {#if !groups.length}<p class="none">Aucun réglage ne correspond à « {query} ».</p>{/if}
    {#if !query}<p class="ver">Declined {core.appState?.version}</p>{/if}
  </div>
</Page>

{#if current}
  {#key current.id}
    <Page title={current.phone ?? current.label} panel left line={false} count={mentions} onclose={() => (initial && !query ? onclose() : (page = null))}>
      <div class="body sub scroll m-settings" data-page={current.id} bind:this={scroller}><current.component /></div>
    </Page>
  {/key}
{/if}

<style>
  .body {
    position: relative;
    flex: 1;
    min-height: 0;
    padding: 8px 16px calc(24px + var(--safe-b));
  }
  .sub {
    padding-top: 24px;
  }
  .find {
    display: flex;
    margin: 15px 0 0;
  }
  .none {
    padding: 48px 16px;
    font-size: var(--fs-14);
    text-align: center;
    color: var(--text-muted);
  }
  .ver {
    padding: 16px 0;
    font-size: var(--fs-12);
    text-align: center;
    color: var(--text-muted);
  }
</style>
