<!-- Recherche rapide (Ctrl+K) : amis, MP, salons, serveurs. -->
<script lang="ts">
  import { core } from "../../state/core.svelte";
  import { quickHits } from "../../privacy/quick";
  import { closeHidden } from "../../privacy/actions";
  import { initials } from "../../util/avatar";
  import { Hash, Volume2, Users, EyeOff } from "../../icons";
  import Avatar from "../ui/Avatar.svelte";
  import EmptyState from "../ui/EmptyState.svelte";
  import { trapFocus } from "../../actions/trapFocus";

  import { vp } from "../../state/viewport.svelte";
  import HomeSearch from "../mobile/HomeSearch.svelte";

  let { onclose }: { onclose: () => void } = $props();
  let q = $state("");
  let active = $state(0);

  const hits = $derived(quickHits(q));
  const opened = $derived(!!core.protection?.hiddenOpen);

  /** Un code de conversations cachées se tape ici. S'il est faux, rien ne change à l'écran : c'est une recherche sans résultat. */
  async function tryCode() {
    const code = q.trim();
    if (!code || opened) return;
    try {
      await core.backend.openHidden({ code });
      onclose();
    } catch {
      /* même affichage que « Aucun résultat » */
    }
  }

  $effect(() => {
    q;
    active = 0;
  });

  function key(e: KeyboardEvent) {
    if (e.key === "ArrowDown") {
      e.preventDefault();
      active = Math.min(hits.length - 1, active + 1);
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      active = Math.max(0, active - 1);
    } else if (e.key === "Enter") {
      if (!hits[active]) return void tryCode();
      hits[active].run();
      onclose();
    } else if (e.key === "Escape") onclose();
  }
</script>

{#if vp.mobile}
  <HomeSearch {onclose} />
{:else}
<div class="layer">
  <!-- svelte-ignore a11y_click_events_have_key_events -->
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="overlay" onclick={onclose}></div>
  <div class="box" role="dialog" aria-modal="true" aria-label="Recherche rapide" use:trapFocus>
    <input bind:value={q} placeholder="Où veux-tu aller ?" aria-label="Où veux-tu aller ?" onkeydown={key} data-autofocus role="combobox" aria-expanded="true" aria-controls="qs-list" aria-activedescendant={hits[active] ? `qs-${hits[active].key}` : undefined} />
    <ul class="list scroll" id="qs-list" role="listbox">
      {#each hits as h, i (h.kind + h.key)}
        <li id="qs-{h.key}" role="option" aria-selected={i === active}>
          <button class="row" class:active={i === active} type="button" onmouseenter={() => (active = i)} onclick={() => { h.run(); onclose(); }}>
            {#if h.kind === "user"}
              <Avatar src={h.avatar} size={20} status={h.status} />
            {:else if h.kind === "channel"}
              {#if h.voice}<Volume2 size={18} />{:else}<Hash size={18} />{/if}
            {:else if h.kind === "dm"}
              <Users size={18} />
            {:else}
              <span class="si">{initials(h.label, 2)}</span>
            {/if}
            <span class="l">{h.label}</span>
            {#if h.hidden}<span class="hid" role="img" aria-label="Conversation cachée"><EyeOff size={14} /></span>{/if}
            <span class="s">{h.sub}</span>
          </button>
        </li>
      {:else}
        <li><EmptyState text="Aucun résultat. Essaie un autre nom." /></li>
      {/each}
    </ul>
    <div class="tip">
      <p>Astuce : ouvre cette recherche à tout moment avec Ctrl+K.</p>
      {#if opened}<button type="button" onclick={() => (onclose(), closeHidden())}>Refermer les conversations cachées</button>{/if}
    </div>
  </div>
</div>
{/if}

<style>
  .layer {
    position: fixed;
    inset: 0;
    z-index: 200;
    display: flex;
    justify-content: center;
    padding-top: 15vh;
  }
  .overlay {
    position: absolute;
    inset: 0;
    background: var(--bg-overlay);
  }
  .box {
    position: relative;
    width: 570px;
    max-height: 60vh;
    display: flex;
    flex-direction: column;
    padding: 24px 16px 16px;
    background: var(--bg-modal);
    border: 1px solid var(--line-menu);
    border-radius: var(--r-12);
    box-shadow: var(--shadow-high);
    align-self: flex-start;
  }
  input {
    height: 56px;
    padding: 0 16px;
    border-radius: var(--r-8);
    border: 0;
    background: var(--bg-input-alt);
    font-size: calc(20px * var(--font-scale));
    outline: none;
    border: 1px solid var(--line-field);
  }
  input::placeholder {
    color: var(--text-placeholder);
  }
  .list {
    margin-top: 16px;
    min-height: 0;
  }
  .row {
    display: flex;
    align-items: center;
    gap: 10px;
    width: 100%;
    height: 36px;
    padding: 0 8px;
    border-radius: var(--r-4);
    color: var(--interactive-normal);
    text-align: left;
  }
  .row.active {
    background: var(--bg-menu-hover);
    color: var(--text-strong);
  }
  .l {
    font-size: var(--fs-16);
    font-weight: 500;
    color: var(--text-normal);
  }
  .s {
    flex: 1;
    text-align: right;
    font-size: var(--fs-12);
    color: var(--text-muted);
  }
  .si {
    width: 20px;
    height: 20px;
    border-radius: 6px;
    background: var(--bg-icon);
    font-size: 8px;
    display: flex;
    align-items: center;
    justify-content: center;
  }
  .hid {
    color: var(--text-faint);
  }
  .tip button {
    color: var(--link);
    font-weight: 500;
    border-radius: var(--r-4);
  }
  .tip button:hover {
    text-decoration: underline;
  }
  .tip {
    display: flex;
    justify-content: space-between;
    gap: 16px;
    margin-top: 12px;
    font-size: var(--fs-12);
    color: var(--text-muted);
  }
</style>
