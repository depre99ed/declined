<!-- Vitrine : une collection entière portée d'un coup (bannière, cadre, plaque, pseudo, effet), et le choix de la collection. -->
<script lang="ts">
  import { avatarOf } from "../../util/avatar";
  import type { ProfileStyle } from "../../api/types";
  import { core } from "../../state/core.svelte";
  import { ChevronLeft, ChevronRight } from "../../icons";
  import { COLLECTIONS } from "../../decor/catalog";
  import DecorImage from "../../decor/DecorImage.svelte";
  import Nameplate from "../../decor/Nameplate.svelte";
  import StyledName from "../../decor/StyledName.svelte";
  import { motion } from "../../decor/motion.svelte";
  import { resolve, setOf } from "../../decor/style.svelte";
  import type { Collection, CollectionId } from "../../decor/types";
  import Avatar from "../ui/Avatar.svelte";
  import Button from "../ui/Button.svelte";
  import ProfileCard from "./ProfileCard.svelte";
  import SetButton from "./SetButton.svelte";

  let { id = $bindable(), onsee }: { id: CollectionId; onsee: (id: CollectionId) => void } = $props();
  const me = $derived(core.me!);
  const c = $derived(COLLECTIONS.find((x) => x.id === id)!);
  const style = $derived<ProfileStyle>({ ...me.style, ...setOf(c), nameLook: undefined }) /* le style de l'ensemble, pas le mien */;
  const banner = (of: Collection) => resolve("builtin:" + of.hero.banner, "banner")!;
  /** Ma carte tient dans la scène, quelle que soit sa hauteur. */
  let stageH = $state(0);
  const zoom = $derived(stageH ? Math.min(1, (stageH - 32) / 440) : 0);

  let strip = $state<HTMLDivElement>();
  let edge = $state({ left: false, right: false });
  function measure() {
    if (strip) edge = { left: strip.scrollLeft > 8, right: strip.scrollLeft + strip.clientWidth < strip.scrollWidth - 8 };
  }
  $effect(() => {
    if (!strip) return;
    const ro = new ResizeObserver(measure);
    ro.observe(strip);
    return () => ro.disconnect();
  });
  const slide = (d: 1 | -1) => strip?.scrollBy({ left: d * strip.clientWidth * 0.8, behavior: motion.reduced ? "auto" : "smooth" });
  function key(e: KeyboardEvent, i: number) {
    const end = COLLECTIONS.length - 1;
    const n = e.key === "ArrowRight" ? (i === end ? 0 : i + 1) : e.key === "ArrowLeft" ? (i ? i - 1 : end) : e.key === "Home" ? 0 : e.key === "End" ? end : -1;
    if (n < 0) return;
    e.preventDefault();
    id = COLLECTIONS[n].id;
    (strip?.children[n] as HTMLElement | undefined)?.focus();
  }
</script>

<section class="show" aria-label="Vitrine">
  <div role="tabpanel" id="vitrine" aria-labelledby="vit-{c.id}">
    <div class="stage" bind:clientHeight={stageH}>
      {#key c.id}
        <div class="scene">
          <DecorImage decor={banner(c)} width={1200} play="always" fit="cover" />
          {#if zoom}
            <div class="me"><div style:zoom><ProfileCard {style} /></div></div>
            <!-- Ma ligne, comme dans la liste des membres. -->
            <div class="row" style:left="{Math.round(302 * zoom) + 32}px" aria-hidden="true">
              <Nameplate decor={style} play="always" />
              <Avatar src={avatarOf(me)} decor={style} play="always" size={32} status={core.status(me.userId)} alt="" />
              <span class="nm ellipsis"><StyledName name={me.displayName} decor={style} play="always" /></span>
            </div>
          {/if}
        </div>
      {/key}
    </div>
    <div class="info">
      <div class="txt">
        <h2>{c.name}</h2>
        <p>{c.about}{#if c.notice}<span class="notice">{c.notice}</span>{/if}</p>
      </div>
      <div class="acts">
        <Button size="sm" variant="secondary" onclick={() => onsee(c.id)}>Voir la collection</Button>
        <SetButton collection={c} primary />
      </div>
    </div>
  </div>

  <div class="pick">
    <div class="strip" role="tablist" aria-label="Collections" bind:this={strip} onscroll={measure}>
      {#each COLLECTIONS as x, i (x.id)}
        <button type="button" role="tab" id="vit-{x.id}" aria-controls="vitrine" aria-selected={x.id === id} tabindex={x.id === id ? 0 : -1} class:on={x.id === id} onclick={() => (id = x.id)} onkeydown={(e) => key(e, i)}>
          <span class="th"><DecorImage decor={banner(x)} width={160} play="hover" fit="cover" /></span>
          <span class="tn ellipsis">{x.name}</span>
        </button>
      {/each}
    </div>
    <!-- À la souris seulement : au clavier, les flèches font déjà défiler. -->
    {#if edge.left}<button type="button" class="go l" tabindex="-1" aria-hidden="true" onclick={() => slide(-1)}><ChevronLeft size={18} /></button>{/if}
    {#if edge.right}<button type="button" class="go r" tabindex="-1" aria-hidden="true" onclick={() => slide(1)}><ChevronRight size={18} /></button>{/if}
  </div>
</section>

<style>
  /* Au doigt, la bande se fait glisser. */
  :global([data-mobile]) .go {
    display: none;
  }
  .stage {
    position: relative;
    /* Une bannière est en 2:1 : montrée entière dès que la fenêtre le permet. */
    height: clamp(280px, min(50cqi, 100vh - 290px), 616px);
    border-radius: var(--r-12);
    overflow: hidden;
    background: var(--bg-panel);
  }
  .scene {
    position: absolute;
    inset: 0;
    animation: show var(--t-slow) var(--ease);
  }
  .me {
    position: absolute;
    left: 16px;
    top: 16px;
    border-radius: var(--r-8);
    box-shadow: var(--shadow-high);
  }
  .row {
    position: absolute;
    bottom: 16px;
    isolation: isolate;
    display: flex;
    align-items: center;
    gap: 12px;
    width: 248px;
    height: 42px;
    padding: 0 8px;
    border-radius: var(--r-8);
    background: var(--bg-elevated);
    box-shadow: var(--shadow-high);
    pointer-events: none;
  }
  .nm {
    min-width: 0;
    font-weight: 500;
    line-height: calc(22px * var(--font-scale));
    color: var(--text-strong);
  }
  .info {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 12px 24px;
    margin-top: 16px;
  }
  .txt {
    flex: 1 1 320px;
    min-width: 0;
  }
  h2 {
    font-size: var(--fs-24);
    font-weight: 600;
    line-height: calc(28px * var(--font-scale));
    letter-spacing: -0.01em;
    color: var(--text-strong);
  }
  p {
    margin-top: 4px;
    font-size: var(--fs-14);
    line-height: calc(20px * var(--font-scale));
    color: var(--text-muted);
  }
  .notice {
    color: var(--text-normal);
  }
  .notice::before {
    content: " · ";
    color: var(--text-muted);
  }
  .acts {
    display: flex;
    gap: 8px;
  }
  .pick {
    position: relative;
    margin-top: 24px;
  }
  .strip {
    display: flex;
    gap: 12px;
    margin: -4px;
    padding: 4px;
    overflow-x: auto;
    scrollbar-width: none;
  }
  .strip button {
    flex: 1 0 108px;
    min-width: 0;
    border-radius: var(--r-8);
    scroll-margin: 0 48px;
  }
  .th {
    position: relative;
    display: block;
    aspect-ratio: 2.2;
    border-radius: var(--r-8);
    overflow: hidden;
    background: var(--bg-panel);
  }
  .on .th {
    box-shadow: 0 0 0 2px var(--accent);
  }
  .tn {
    display: block;
    margin-top: 6px;
    font-size: var(--fs-12);
    font-weight: 500;
    line-height: calc(16px * var(--font-scale));
    color: var(--interactive-normal);
  }
  .strip button:hover .tn {
    color: var(--interactive-hover);
  }
  .strip .on .tn {
    color: var(--interactive-active);
  }
  .go {
    position: absolute;
    top: 14px;
    width: 32px;
    height: 32px;
    display: flex;
    align-items: center;
    justify-content: center;
    border-radius: 50%;
    border: 1px solid var(--line-menu);
    background: var(--bg-elevated);
    color: var(--text-normal);
    box-shadow: var(--shadow-pop);
  }
  .go:hover {
    background: var(--bg-menu-hover);
  }
  .l {
    left: 8px;
  }
  .r {
    right: 8px;
  }
  @keyframes show {
    from {
      opacity: 0;
    }
  }
</style>
