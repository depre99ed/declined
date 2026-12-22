<!-- Vignette d'une décoration : la montre telle qu'elle sera portée, sur mon avatar et mon nom. -->
<script lang="ts">
  import { avatarOf } from "../util/avatar";
  import type { DecorationKind } from "../api/types";
  import { core } from "../state/core.svelte";
  import { colorFor } from "../util/avatar";
  import Avatar from "../components/ui/Avatar.svelte";
  import DecorImage from "./DecorImage.svelte";
  import EffectLayer from "./EffectLayer.svelte";
  import Nameplate from "./Nameplate.svelte";
  import StyledName from "./StyledName.svelte";
  import type { Resolved } from "./style.svelte";

  let { kind, decor, size = "md", play = "always" }: { kind: DecorationKind; decor: Resolved | null; size?: "sm" | "md"; play?: "hover" | "always" | "never" } = $props();
  const me = $derived(core.me!);
  const value = $derived(decor?.type === "builtin" ? "builtin:" + decor.item.id : undefined);
  const px = $derived(size === "sm" ? 56 : 92);
</script>

<span class="pv {kind} {size}">
  {#if kind === "avatar_frame"}
    <Avatar src={avatarOf(me)} size={px} frame={decor} {play} alt="" />
  {:else if kind === "name_style"}
    <span class="nm"><StyledName name={me.displayName} decor={{ nameStyle: value, custom: {} }} {play} /></span>
  {:else if kind === "nameplate"}
    <span class="row">
      <Nameplate resolved={decor} {play} />
      <span class="who"><Avatar src={avatarOf(me)} size={32} status="online" alt="" /><span class="ellipsis">{me.displayName}</span></span>
    </span>
  {:else if kind === "banner"}
    <span class="ban" style:background={me.bannerColor ?? colorFor(me.username)}>{#if decor}<DecorImage {decor} width={size === "sm" ? 160 : 320} {play} fit="cover" />{/if}</span>
  {:else}
    <span class="card">
      <span class="cb" style:background={me.bannerColor ?? colorFor(me.username)}></span>
      {#if decor}<EffectLayer {decor} {play} />{/if}
      <span class="ca"><Avatar src={avatarOf(me)} size={size === "sm" ? 24 : 40} alt="" /></span>
    </span>
  {/if}
</span>

<style>
  .pv {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 100%;
    height: 100%;
    min-width: 0;
  }
  .nm {
    max-width: 100%;
    font-size: 24px;
    font-weight: 600;
    line-height: 1.4;
    color: var(--text-strong);
    white-space: nowrap;
  }
  .sm .nm {
    font-size: 20px;
  }
  .row {
    position: relative;
    isolation: isolate;
    display: flex;
    align-items: center;
    width: 100%;
    max-width: 248px;
    height: 42px;
    border-radius: var(--r-8);
    background: var(--bg-selected);
  }
  .who {
    position: relative;
    display: flex;
    align-items: center;
    gap: 12px;
    min-width: 0;
    padding: 0 8px;
    font-size: 16px;
    font-weight: 500;
    color: var(--text-normal);
  }
  .ban {
    position: relative;
    display: block;
    width: 100%;
    height: 100%;
    overflow: hidden;
    border-radius: inherit;
  }
  .card {
    position: relative;
    display: block;
    height: 100%;
    aspect-ratio: 300 / 460;
    border-radius: var(--r-8);
    overflow: hidden;
    background: var(--bg-elevated);
  }
  .cb {
    position: absolute;
    inset: 0 0 auto;
    height: 22%;
  }
  .ca {
    position: absolute;
    left: 7%;
    top: calc(22% - 16px);
    border-radius: 50%;
    border: 3px solid var(--bg-elevated);
  }
</style>
