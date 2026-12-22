<!--
  Pseudo avec son style (« Styles de pseudo »). Sans style : un simple <span>, couleur de rôle comprise.
  Le nom reste du vrai texte. À n'utiliser que pour des noms, jamais pour le texte d'un message.
-->
<script lang="ts">
  import "./names.css";
  import type { ProfileStyle } from "../api/types";
  import { hoverHost, motion, onScreen } from "./motion.svelte";
  import { worn } from "./style.svelte";

  let { name, decor, color, play = "hover" }: { name: string; decor?: ProfileStyle | null; color?: string | null; play?: "hover" | "always" | "never" } = $props();

  const r = $derived(worn(decor, "name_style"));
  const id = $derived(r?.type === "builtin" ? r.item.id : null);
  // Styles dont le remplissage est un motif découpé par le texte.
  const CLIP = new Set(["sang", "argent", "lavis", "plancton", "corail", "mousse", "ecorce", "laiton", "givre"]);
  const MOVES = new Set(["argent", "laiton", "phosphore", "decalage", "plancton", "arc"]);
  let el = $state<HTMLSpanElement>();
  let hovered = $state(false);
  let visible = $state(false);
  const on = $derived(!!id && MOVES.has(id) && motion.allowed && visible && (play === "always" || (play === "hover" && hovered)));

  $effect(() => {
    if (!el || !id || !MOVES.has(id) || play === "never") return;
    const un = onScreen(el, (v) => (visible = v));
    const host = hoverHost(el);
    const enter = () => (hovered = true);
    const leave = () => (hovered = false);
    host.addEventListener("mouseenter", enter);
    host.addEventListener("mouseleave", leave);
    return () => {
      un();
      host.removeEventListener("mouseenter", enter);
      host.removeEventListener("mouseleave", leave);
    };
  });
</script>

{#if id}<span bind:this={el} class="sn sn-{id}" class:clip={CLIP.has(id)} class:sn-play={on}>{name}</span>{:else}<span class="plain" style:color={color ?? undefined}>{name}</span>{/if}

<style>
  .plain {
    overflow: hidden;
    text-overflow: ellipsis;
  }
</style>
