<!-- Haut de carte de profil commun (popout, panneau MP, menu « moi ») : bannière, avatar, statut perso. -->
<script lang="ts">
  import type { Snippet } from "svelte";
  import type { CustomStatus, ProfileStyle, Status } from "../../api/types";
  import { colorFor } from "../../util/avatar";
  import Avatar from "../ui/Avatar.svelte";
  import DecorImage from "../../decor/DecorImage.svelte";
  import { worn } from "../../decor/style.svelte";
  import EmojiGlyph from "../chat/EmojiGlyph.svelte";
  import { isAnimated, still } from "../../actions/still";
  import { motion } from "../../decor/motion.svelte";

  let {
    seed,
    avatar,
    banner,
    bannerColor,
    status,
    customStatus,
    decor,
    play = "always",
    bannerH = 105,
    avatarSize = 80,
    actions,
  }: {
    seed: string;
    avatar?: string;
    banner?: string;
    bannerColor?: string;
    status: Status;
    customStatus?: CustomStatus;
    decor?: ProfileStyle | null;
    /** Animation du cadre et de la bannière. */
    play?: "hover" | "always" | "never";
    bannerH?: number;
    avatarSize?: number;
    actions?: Snippet;
  } = $props();
  const color = $derived(bannerColor ?? colorFor(seed));
  // Une bannière de la Boutique passe avant l'image et la couleur choisies.
  const art = $derived(worn(decor, "banner"));
</script>

<div class="head" style:--bh="{bannerH}px" style:--as="{avatarSize}px">
  <div class="banner" style:background={color}>{#if art}<DecorImage decor={art} width={bannerH > 150 ? 600 : 340} {play} fit="cover" />{:else if banner}{#if isAnimated(banner) && (!motion.allowed || play === "never")}<canvas use:still={banner} width="680" height={bannerH * 2}></canvas>{:else}<img src={banner} alt="" />{/if}{/if}</div>
  {#if actions}<div class="actions">{@render actions()}</div>{/if}
  <div class="avatar">
    <Avatar src={avatar} {decor} {play} size={avatarSize} {status} alt="" />
  </div>
  {#if customStatus?.text}
    <div class="bubble" title={customStatus.text}>
      {#if customStatus.emoji}<EmojiGlyph emoji={customStatus.emoji} size={16} />{/if}
      <span>{customStatus.text}</span>
    </div>
  {/if}
</div>

<style>
  .head {
    position: relative;
    height: calc(var(--bh) + var(--as) * 0.54 + 17px);
  }
  .banner {
    position: relative;
    height: var(--bh);
    border-radius: var(--r-8) var(--r-8) 0 0;
  }
  .banner {
    overflow: hidden;
  }
  .banner img,
  .banner canvas {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  /* Au-dessus de l'effet de profil (z-index 0). */
  .actions,
  .avatar,
  .bubble {
    z-index: 1;
  }
  .actions {
    position: absolute;
    top: 12px;
    right: 12px;
    display: flex;
    gap: 8px;
  }
  .actions :global(button) {
    width: 32px;
    height: 32px;
    border-radius: 50%;
    background: rgba(0, 0, 0, 0.55);
    color: var(--white);
    display: flex;
    align-items: center;
    justify-content: center;
  }
  .actions :global(button:hover) {
    background: rgba(0, 0, 0, 0.75);
  }
  .avatar {
    position: absolute;
    left: 16px;
    top: calc(var(--bh) - var(--as) / 2);
    padding: 6px;
    margin: -6px;
    border-radius: 50%;
    background: var(--card-bg, var(--bg-elevated));
  }
  .bubble {
    position: absolute;
    left: calc(16px + var(--as) + 12px);
    top: calc(var(--bh) - 6px);
    right: 16px;
    display: flex;
    align-items: center;
    gap: 6px;
    max-width: max-content;
    padding: 8px 12px;
    border-radius: 16px;
    background: var(--bg-menu-hover);
    font-size: var(--fs-14);
    line-height: calc(18px * var(--font-scale));
    color: var(--text-normal);
  }
  /* Bulle de pensée : deux ronds qui montent vers l'avatar. */
  .bubble::before,
  .bubble::after {
    content: "";
    position: absolute;
    border-radius: 50%;
    background: inherit;
  }
  .bubble::before {
    width: 10px;
    height: 10px;
    left: -3px;
    top: -14px;
  }
  .bubble::after {
    width: 18px;
    height: 18px;
    left: 11px;
    top: -8px;
    z-index: -1;
  }
  .bubble span {
    overflow: hidden;
    text-overflow: ellipsis;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    -webkit-box-orient: vertical;
  }
</style>
