<!--
  Qui regarde MON partage d'écran : œil + nombre sur la vignette, liste au survol, au clic ou au clavier.
  Monté seulement s'il y a au moins un spectateur (voir CallTile).
-->
<script lang="ts">
  import { fade } from "svelte/transition";
  import { prefersReducedMotion } from "svelte/motion";
  import { core } from "../../state/core.svelte";
  import { call } from "../../call/call.svelte";
  import { Eye } from "../../icons";
  import Avatar from "../ui/Avatar.svelte";
  import Popout from "../ui/Popout.svelte";

  let { small = false }: { small?: boolean } = $props();

  // Pendant le fondu de sortie, on garde le dernier nombre : jamais « 0 ».
  let ids = $state.raw(call.viewers);
  $effect.pre(() => {
    if (call.viewers.length) ids = call.viewers;
  });
  const n = $derived(ids.length);
  const label = $derived(n > 1 ? `${n} personnes regardent ton partage` : "1 personne regarde ton partage");

  let anchor = $state<HTMLButtonElement>();
  let hover = $state(false);
  let pinned = $state(false);
  const open = $derived((hover || pinned) && call.viewers.length > 0);
  let timer: ReturnType<typeof setTimeout>;
  const enter = () => {
    clearTimeout(timer);
    hover = true;
  };
  // Le temps de passer de l'œil à la liste sans qu'elle se ferme.
  const leave = () => {
    clearTimeout(timer);
    timer = setTimeout(() => (hover = false), 150);
  };
  const close = () => {
    clearTimeout(timer);
    hover = pinned = false;
  };
  $effect(() => () => clearTimeout(timer));

  /** En plein écran, seul le contenu de l'élément agrandi est visible : la bulle y est déplacée. */
  function host(node: HTMLElement) {
    queueMicrotask(() => {
      const box = node.parentElement;
      if (box && document.fullscreenElement) document.fullscreenElement.appendChild(box);
    });
  }
</script>

<svelte:document onfullscreenchange={close} />

<button
  class="eye tabular"
  class:small
  type="button"
  bind:this={anchor}
  aria-label={label}
  aria-haspopup="dialog"
  aria-expanded={open}
  onmouseenter={enter}
  onmouseleave={leave}
  onclick={() => (pinned ? close() : (pinned = true))}
  transition:fade={{ duration: prefersReducedMotion.current ? 0 : 200 }}
>
  <Eye size={16} />{n}
</button>

{#if open}
  <Popout {anchor} side="top" align="end" {label} onclose={close}>
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div class="card" use:host onmouseenter={enter} onmouseleave={leave}>
      <h2>{n > 1 ? `${n} spectateurs` : "1 spectateur"}</h2>
      <ul>
        {#each ids as id (id)}
          <li><Avatar src={core.avatarUrl(id)} size={24} alt="" /><span class="ellipsis">{core.displayName(id, call.server?.id)}</span></li>
        {/each}
      </ul>
    </div>
  </Popout>
{/if}

<style>
  .eye {
    flex: none;
    height: 32px;
    display: flex;
    align-items: center;
    gap: 6px;
    margin-left: auto;
    padding: 0 8px;
    border-radius: var(--r-8);
    background: rgba(0, 0, 0, 0.6);
    color: var(--white);
    font-size: var(--fs-16);
    line-height: 20px;
    pointer-events: auto;
    transition: background-color var(--t-fast) var(--ease);
  }
  .eye:hover,
  .eye[aria-expanded="true"] {
    background: rgba(46, 46, 49, 0.95);
  }
  .eye.small {
    height: 24px;
    padding: 0 6px;
    gap: 4px;
    font-size: var(--fs-14);
  }
  .card {
    min-width: 160px;
    max-width: 240px;
    padding: 12px;
    border-radius: var(--r-8);
    border: 1px solid var(--line-menu);
    background: var(--bg-elevated);
    box-shadow: var(--shadow-pop);
  }
  h2 {
    font-size: var(--fs-12);
    font-weight: 600;
    line-height: 16px;
    color: var(--text-muted);
  }
  ul {
    margin: 8px 0 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 8px;
    max-height: 240px;
    overflow-y: auto;
    list-style: none;
  }
  li {
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: var(--fs-14);
    line-height: 18px;
    color: var(--text-normal);
  }
</style>
