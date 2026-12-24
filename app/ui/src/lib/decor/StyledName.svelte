<!--
  Pseudo avec son style (« Styles de pseudo »). Sans style : un simple <span>, couleur de rôle comprise.
  Le nom reste du vrai texte. À n'utiliser que pour des noms, jamais pour le texte d'un message.
-->
<script lang="ts">
  import "./names.css";
  import type { ProfileStyle } from "../api/types";
  import { hoverHost, motion, onScreen } from "./motion.svelte";
  import { worn } from "./style.svelte";
  import { lookCss, readable } from "./looks";

  let { name, decor, color, color2, play = "hover" }: { name: string; decor?: ProfileStyle | null; color?: string | null; /** Rôle en dégradé. */ color2?: string | null; play?: "hover" | "always" | "never" } = $props();
  const look = $derived(lookCss(decor?.nameLook));
  const hex = (c?: string | null) => !!c && /^#[0-9a-f]{6}$/i.test(c);
  const roles = $derived(hex(color) && hex(color2) ? `linear-gradient(90deg,${readable(color!)},${readable(color2!)})` : null);

  const r = $derived(worn(decor, "name_style"));
  const id = $derived(r?.type === "builtin" ? r.item.id : null);
  // Styles dont le remplissage est un motif découpé par le texte.
  const CLIP = new Set(["ongles", "taille-douce", "tison", "epitaphe", "troncs", "acier"]);
  const MOVES = new Set(["tison", "feu-follet", "temoin", "troncs", "acier"]);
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

{#if look}<span class="sn look" class:clip={look.clip} style={look.style}>{name}</span>{:else if id}<span bind:this={el} class="sn sn-{id}" class:clip={CLIP.has(id)} class:sn-play={on}>{name}</span>{:else if roles}<span class="sn clip" style:background-image={roles}>{name}</span>{:else}<span class="plain" style:color={color ?? undefined}>{name}</span>{/if}

<style>
  /* Place pour le contour et la lueur, coupés sinon avec le débordement. Pas de marge négative : le nom
     serait abrégé (« … ») même avec toute la place. */
  .look {
    padding: 0 0.12em;
    line-height: 1.35;
  }
  .plain {
    overflow: hidden;
    text-overflow: ellipsis;
  }
</style>
