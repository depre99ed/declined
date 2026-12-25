<!-- Recherche rapide sur téléphone : amis, groupes, salons, serveurs. Un code de conversations cachées s'y tape aussi. -->
<script lang="ts">
  import { core } from "../../state/core.svelte";
  import { quickHits, type Hit } from "../../privacy/quick";
  import { closeHidden } from "../../privacy/actions";
  import { initials } from "../../util/avatar";
  import { ArrowLeft, EyeOff, Hash, Users, Volume2 } from "../../icons";
  import Avatar from "../ui/Avatar.svelte";
  import Page from "./Page.svelte";
  import SearchField from "./SearchField.svelte";
  import TabStrip from "./TabStrip.svelte";

  let { onclose }: { onclose: () => void } = $props();
  type Tab = "all" | "user" | "channel" | "server";
  let q = $state("");
  let tab = $state<Tab>("all");
  const hits = $derived(quickHits(q));
  const shown = $derived(tab === "all" ? hits : hits.filter((h) => h.kind === tab || (tab === "user" && h.kind === "dm")));
  const opened = $derived(!!core.protection?.hiddenOpen);
  function go(h: Hit) {
    onclose();
    h.run();
  }
  /** Un code faux n'affiche rien de particulier : c'est une recherche sans résultat. */
  async function submit() {
    if (shown[0]) return go(shown[0]);
    const code = q.trim();
    if (!code || opened) return;
    try {
      await core.backend.openHidden({ code });
      onclose();
    } catch {
      /* même affichage que « Aucun résultat » */
    }
  }
</script>

<Page title="Recherche rapide" bar={false} {onclose}>
  <header>
    <button type="button" aria-label="Retour" onclick={onclose}><ArrowLeft size={26} /></button>
    <SearchField bind:value={q} placeholder="Rechercher" autofocus onsubmit={submit} />
  </header>
  <TabStrip
    label="Recherche rapide"
    bind:value={tab}
    tabs={[
      { value: "all", label: q ? "Tout" : "Récent" },
      { value: "user", label: "Personnes et groupes" },
      { value: "channel", label: "Salons" },
      { value: "server", label: "Serveurs" },
    ]}
  />
  <div class="body scroll">
    {#if !q.trim()}<h3>Suggestions</h3>{/if}
    {#each shown as h (h.kind + h.key)}
      <button type="button" class="row" onclick={() => go(h)}>
        <span class="lead">
          {#if h.kind === "user"}<Avatar src={h.avatar} size={32} status={h.status} alt="" />{:else if h.kind === "channel"}{#if h.voice}<Volume2 size={20} />{:else}<Hash size={20} />{/if}{:else if h.kind === "dm"}<Users size={20} />{:else}<span class="si">{initials(h.label, 2)}</span>{/if}
        </span>
        <span class="l"><span class="ellipsis">{h.label}</span><span class="s ellipsis">{h.sub}</span></span>
        {#if h.hidden}<span role="img" aria-label="Conversation cachée"><EyeOff size={16} /></span>{/if}
      </button>
    {:else}
      <p class="none">{tab === "channel" && !q.trim() ? "Tape le nom d'un salon." : "Aucun résultat. Essaie un autre nom."}</p>
    {/each}
    {#if opened}<button type="button" class="shut" onclick={() => (onclose(), closeHidden())}>Refermer les conversations cachées</button>{/if}
  </div>
</Page>

<style>
  header {
    flex: none;
    display: flex;
    align-items: center;
    height: calc(var(--safe-t) + 53px);
    padding: calc(var(--safe-t) + 4px) 16px 0 0;
  }
  header button {
    flex: none;
    display: flex;
    align-items: center;
    justify-content: center;
    width: 52px;
    height: 48px;
    color: var(--interactive-normal);
  }
  .body {
    flex: 1;
    min-height: 0;
    padding: 8px 16px calc(24px + var(--safe-b));
  }
  h3 {
    padding: 8px 0 6px;
    font-size: var(--fs-14);
    font-weight: 600;
    line-height: calc(20px * var(--font-scale));
    color: var(--interactive-normal);
  }
  .row {
    display: flex;
    align-items: center;
    gap: 12px;
    width: 100%;
    min-height: 52px;
    color: var(--interactive-normal);
    text-align: left;
  }
  .row:active {
    opacity: 0.6;
  }
  .lead {
    flex: none;
    display: flex;
    align-items: center;
    justify-content: center;
    width: 32px;
  }
  .si {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 32px;
    height: 32px;
    border-radius: 10px;
    background: var(--bg-icon);
    font-size: 12px;
    font-weight: 500;
    color: var(--text-normal);
  }
  .l {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    font-size: var(--fs-16);
    font-weight: 500;
    line-height: calc(20px * var(--font-scale));
    color: var(--text-normal);
  }
  .s {
    font-size: var(--fs-12);
    font-weight: 400;
    line-height: calc(16px * var(--font-scale));
    color: var(--text-muted);
  }
  .none {
    padding: 48px 16px;
    font-size: var(--fs-14);
    text-align: center;
    color: var(--text-muted);
  }
  .shut {
    width: 100%;
    min-height: 44px;
    margin-top: 16px;
    font-size: var(--fs-14);
    font-weight: 500;
    text-align: center;
    color: var(--link);
  }
</style>
