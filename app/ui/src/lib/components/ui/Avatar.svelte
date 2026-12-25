<!--
  Avatar rond avec découpe transparente pour la pastille de statut (masque SVG, comme Discord) :
  fonctionne sur n'importe quel fond, sans anneau de couleur.
-->
<script lang="ts">
  import type { ProfileStyle, Status } from "../../api/types";
  import DecorImage from "../../decor/DecorImage.svelte";
  import { worn, type Resolved } from "../../decor/style.svelte";
  import StatusShape from "./StatusShape.svelte";
  import { isAnimated, still } from "../../actions/still";
  import { hoverHost, motion } from "../../decor/motion.svelte";

  let {
    src,
    size = 32,
    status = null,
    alt = "",
    speaking = false,
    typing = false,
    decor = null,
    frame,
    play = "hover",
  }: {
    src?: string | null;
    size?: number;
    status?: Status | null;
    alt?: string;
    speaking?: boolean;
    typing?: boolean;
    /** Décorations de la personne : son cadre est posé autour de l'avatar (jamais sous 24 px, illisible). */
    decor?: ProfileStyle | null;
    /** Cadre imposé (aperçus de la Boutique). */
    frame?: Resolved | null;
    play?: "hover" | "always" | "never";
  } = $props();
  const cadre = $derived(size < 24 ? null : frame !== undefined ? frame : worn(decor, "avatar_frame"));

  const uid = $props.id();
  // Un avatar animé est figé dans les listes, bouge au survol (ou sur la carte de profil), jamais si les
  // animations sont réduites.
  let root = $state<HTMLSpanElement>();
  let hovered = $state(false);
  const moving = $derived(isAnimated(src));
  const frozen = $derived(moving && !(motion.allowed && (play === "always" || hovered)));
  $effect(() => {
    if (!root || !moving) return;
    const host = hoverHost(root);
    const on = () => (hovered = true);
    const off = () => (hovered = false);
    host.addEventListener("mouseenter", on);
    host.addEventListener("mouseleave", off);
    return () => {
      host.removeEventListener("mouseenter", on);
      host.removeEventListener("mouseleave", off);
    };
  });
  const TABLE: Record<number, [number, number]> = { 16: [6, 2], 20: [7, 2], 24: [8, 2.5], 32: [10, 3], 40: [12, 3], 56: [15, 4], 60: [13, 4], 80: [16, 6], 92: [20, 6], 120: [24, 8] };
  const geo = $derived(TABLE[size] ?? [Math.round(size * 0.3), Math.max(2, Math.round(size * 0.08))]);
  const dot = $derived(geo[0]);
  const ring = $derived(geo[1]);
  const inset = $derived(size >= 80 ? Math.round(size * 0.05) : 0);
  const pos = $derived(size - dot - inset);
  const showStatus = $derived(!!status);
  const typingW = $derived(dot * 2.4);
</script>

{#snippet pastille()}
  {#if showStatus && status}
    {#if typing}
      <rect x={size - typingW - inset} y={pos} width={typingW} height={dot} rx={dot / 2} fill="var(--status-online)" />
      {#each [0, 1, 2] as i}
        <circle class="tdot" style="animation-delay:{i * 150}ms" cx={size - typingW - inset + typingW * (0.27 + i * 0.23)} cy={pos + dot / 2} r={dot * 0.13} fill="white" />
      {/each}
    {:else}
      <StatusShape {status} x={pos} y={pos} d={dot} />
    {/if}
  {/if}
{/snippet}

{#snippet rond(withStatus: boolean)}
  <svg class="avatar" class:speaking={speaking && withStatus} width={size} height={size} viewBox="0 0 {size} {size}" role="img" aria-label={alt}>
    <mask id="av-{uid}" maskContentUnits="userSpaceOnUse">
      <circle cx={size / 2} cy={size / 2} r={size / 2} fill="white" />
      {#if showStatus}
        {#if typing}
          <rect x={size - typingW - inset - ring} y={pos - ring} width={typingW + ring * 2} height={dot + ring * 2} rx={(dot + ring * 2) / 2} fill="black" />
        {:else}
          <circle cx={pos + dot / 2} cy={pos + dot / 2} r={dot / 2 + ring} fill="black" />
        {/if}
      {/if}
    </mask>
    <g mask="url(#av-{uid})">
      <rect width={size} height={size} fill="var(--bg-icon)" />
      {#if src && frozen}
        <foreignObject width={size} height={size}><canvas use:still={src} width={size * 2} height={size * 2} style="display:block;width:{size}px;height:{size}px"></canvas></foreignObject>
      {:else if src}
        <image href={src} width={size} height={size} preserveAspectRatio="xMidYMid slice" />
      {/if}
    </g>
    {#if withStatus}{@render pastille()}{/if}
  </svg>
{/snippet}

{#if moving}
  <span class="anim" bind:this={root} style:width="{size}px" style:height="{size}px">{@render whole()}</span>
{:else}
  {@render whole()}
{/if}

{#snippet whole()}
{#if cadre}
  <!-- Le cadre déborde de l'avatar (4/3) sans prendre de place ; pastille et anneau de parole passent devant. -->
  <span class="deco" style:width="{size}px" style:height="{size}px" style:--cut={showStatus && !typing ? `radial-gradient(circle ${dot / 2 + ring}px at ${size / 6 + pos + dot / 2}px ${size / 6 + pos + dot / 2}px, transparent 97%, #000)` : "none"}>
    {@render rond(false)}
    <span class="halo"><DecorImage decor={cadre} width={(size * 4) / 3} {play} fit="contain" /></span>
    <svg class="dessus" width={size} height={size} viewBox="0 0 {size} {size}" aria-hidden="true">
      {#if speaking}<circle cx={size / 2} cy={size / 2} r={size / 2 + 0.5} fill="none" stroke="var(--status-online)" stroke-width="2.5" />{/if}
      {@render pastille()}
    </svg>
  </span>
{:else}
  {@render rond(true)}
{/if}
{/snippet}

<style>
  .anim {
    display: block;
    flex: none;
  }
  .avatar {
    flex: none;
    overflow: visible;
    border-radius: 50%;
  }
  .deco {
    position: relative;
    display: block;
    flex: none;
  }
  .halo {
    position: absolute;
    inset: calc(-100% / 6);
    pointer-events: none;
    -webkit-mask-image: var(--cut);
    mask-image: var(--cut);
  }
  .dessus {
    position: absolute;
    inset: 0;
    overflow: visible;
    pointer-events: none;
  }
  .avatar.speaking {
    box-shadow:
      0 0 0 2px var(--status-online),
      inset 0 0 0 2px var(--bg-chat);
  }
  .tdot {
    animation: blink 1.2s infinite;
  }
  @keyframes blink {
    0%,
    100% {
      opacity: 0.4;
    }
    50% {
      opacity: 1;
    }
  }
</style>
