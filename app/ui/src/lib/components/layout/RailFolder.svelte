<!--
  Dossier de la colonne des serveurs. Fermé : quatre petites icônes, non-lus et mentions additionnés.
  Ouvert : l'icône du dossier en haut, ses serveurs dessous, sur un fond teinté.
-->
<script lang="ts">
  import type { Snippet } from "svelte";
  import { slide } from "svelte/transition";
  import { prefersReducedMotion } from "svelte/motion";
  import type { Server, ServerFolder } from "../../api/types";
  import { nav } from "../../state/nav.svelte";
  import { vp } from "../../state/viewport.svelte";
  import { tooltip } from "../../actions/tooltip";
  import { initials } from "../../util/avatar";
  import { Folder } from "../../icons";
  import NumberBadge from "../ui/NumberBadge.svelte";

  let { folder, label, servers, ontoggle, oncontextmenu, children }: { folder: ServerFolder; label: string; servers: Server[]; ontoggle: () => void; oncontextmenu: (e: MouseEvent) => void; children: Snippet } = $props();
  let hover = $state(false);
  const mentions = $derived(servers.reduce((n, s) => n + s.mentionCount, 0));
  const unread = $derived(servers.some((s) => s.unread));
  const selected = $derived(servers.some((s) => s.id === nav.serverId));
  // Ouvert, chaque serveur montre sa propre marque.
  const pill = $derived(folder.open ? (hover && !vp.mobile ? 20 : 0) : selected ? 40 : hover && !vp.mobile ? 20 : unread ? 8 : 0);
</script>

<div class="folder" class:open={folder.open} role="listitem" style:--c={folder.color ?? "var(--interactive-normal)"}>
  <div class="head">
    <span class="pill" style:height="{pill}px" style:opacity={pill ? 1 : 0} aria-hidden="true"></span>
    <button
      type="button"
      class="icon"
      aria-expanded={folder.open}
      aria-label={`Dossier ${label}` + (folder.open ? "" : mentions ? `, ${mentions} mentions` : unread ? ", non lu" : "")}
      use:tooltip={{ text: label, side: "right" }}
      onmouseenter={() => (hover = true)}
      onmouseleave={() => (hover = false)}
      onclick={ontoggle}
      {oncontextmenu}
    >
      {#if folder.open}
        <Folder size={24} />
      {:else}
        <span class="minis">
          {#each servers.slice(0, 4) as s (s.id)}
            <span class="mini">{#if s.icon}<img src={s.icon.url} alt="" />{:else}{initials(s.name).slice(0, 2)}{/if}</span>
          {/each}
        </span>
      {/if}
    </button>
    {#if !folder.open && mentions > 0}<span class="badge"><NumberBadge count={mentions} ring /></span>{/if}
  </div>
  {#if folder.open}
    <div class="in" role="list" aria-label={label} transition:slide={{ duration: prefersReducedMotion.current ? 0 : 200 }}>{@render children()}</div>
  {/if}
</div>

<style>
  :global([data-mobile]) .folder {
    margin-bottom: 12px;
  }
  :global([data-mobile]) .open .head {
    margin-bottom: 8px;
  }
  :global([data-mobile]) .badge {
    right: 12px;
    bottom: 0;
  }
  .folder {
    position: relative;
    width: var(--rail-w);
    margin-bottom: 8px;
    isolation: isolate;
  }
  .folder.open::before {
    content: "";
    position: absolute;
    z-index: -1;
    inset: 0 calc((var(--rail-w) - 48px) / 2);
    border-radius: 16px;
    background: color-mix(in srgb, var(--c) 16%, transparent);
  }
  .head {
    position: relative;
    display: flex;
    justify-content: center;
  }
  .open .head {
    margin-bottom: 4px;
  }
  .in {
    display: flow-root;
  }
  .pill {
    position: absolute;
    left: 0;
    top: 50%;
    width: 4px;
    transform: translateY(-50%);
    border-radius: 0 4px 4px 0;
    background: var(--text-strong);
    transition:
      height var(--t-mid) var(--ease),
      opacity var(--t-mid) var(--ease);
  }
  .icon {
    width: 48px;
    height: 48px;
    display: flex;
    align-items: center;
    justify-content: center;
    border-radius: 16px;
    background: color-mix(in srgb, var(--c) 24%, transparent);
    color: var(--c);
    transition: background-color var(--t-fast) var(--ease);
  }
  .open .icon {
    background: transparent;
  }
  .icon:hover {
    background: color-mix(in srgb, var(--c) 36%, transparent);
  }
  .minis {
    display: grid;
    grid-template-columns: 16px 16px;
    grid-auto-rows: 16px;
    gap: 4px;
    width: 36px;
    height: 36px;
  }
  .mini {
    display: flex;
    align-items: center;
    justify-content: center;
    overflow: hidden;
    border-radius: 5px;
    background: var(--wash, none) var(--bg-app);
    color: var(--text-normal);
    font-size: 8px;
    font-weight: 600;
    line-height: 1;
  }
  .mini img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .badge {
    position: absolute;
    right: 9px;
    bottom: -3px;
    pointer-events: none;
  }
</style>
