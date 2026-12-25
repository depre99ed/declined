<!-- Une collection : sa bannière en bandeau, puis des vignettes à la forme de chaque genre. -->
<script lang="ts">
  import { ITEMS } from "../../decor/catalog";
  import type { Collection, DecorItem } from "../../decor/types";
  import SetButton from "./SetButton.svelte";
  import ShopCard from "./ShopCard.svelte";

  let { collection: c, other = false, ontry }: { collection: Collection; /** Met l'autre bannière en bandeau : la principale est déjà dans la vitrine, juste au-dessus. */ other?: boolean; ontry: (i: DecorItem) => void } = $props();
  const mine = $derived(ITEMS.filter((i) => i.collection === c.id));
  const of = (k: DecorItem["kind"]) => mine.filter((i) => i.kind === k);
  const main = $derived((other && of("banner").find((i) => i.id !== c.hero.banner)) || mine.find((i) => i.id === c.hero.banner)!);
  const banners = $derived(of("banner").filter((i) => i !== main));
  const frames = $derived(of("avatar_frame"));
</script>

{#snippet card(i: DecorItem, width?: number)}
  <ShopCard kind={i.kind} decor={{ type: "builtin", item: i }} name={i.name} value={"builtin:" + i.id} {width} ontry={() => ontry(i)} />
{/snippet}

<section class="col" id="col-{c.id}" aria-labelledby="h-{c.id}">
  <header>
    <div class="txt">
      <h2 id="h-{c.id}" tabindex="-1">{c.name}</h2>
      <p>{c.about}{#if c.notice}<span class="notice">{c.notice}</span>{/if}</p>
    </div>
    <SetButton collection={c} />
  </header>
  <div class="band">{@render card(main, 1200)}</div>
  <div class="banners" class:pair={banners.length > 1}>{#each banners as i (i.id)}{@render card(i, banners.length > 1 ? 620 : 1200)}{/each}</div>
  <div class="bento" class:four={frames.length > 3}>
    <div class="frames">{#each frames as i (i.id)}{@render card(i)}{/each}</div>
    <div class="side">{#each of("profile_effect") as i (i.id)}{@render card(i)}{/each}</div>
    <div class="plates">{#each of("nameplate") as i (i.id)}{@render card(i)}{/each}</div>
    <div class="names">{#each of("name_style") as i (i.id)}{@render card(i)}{/each}</div>
  </div>
</section>

<style>
  :global([data-mobile]) header {
    flex-direction: column;
    align-items: stretch;
    gap: 12px;
  }
  :global([data-mobile]) header > :global(.btn) {
    height: 44px;
  }
  .col {
    margin-top: 56px;
  }
  header {
    display: flex;
    align-items: flex-end;
    justify-content: space-between;
    gap: 24px;
  }
  .txt {
    min-width: 0;
  }
  h2 {
    font-size: var(--fs-20);
    font-weight: 600;
    line-height: calc(24px * var(--font-scale));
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
  /* Les peintures d'abord : la première entière (2:1), les autres côte à côte. */
  .band {
    margin-top: 16px;
    --pv: 50cqi;
  }
  .banners {
    display: grid;
    gap: 8px 16px;
    margin-top: 8px;
    --pv: 34cqi;
  }
  .pair {
    grid-template-columns: repeat(2, minmax(0, 1fr));
    --pv: calc(25cqi - 4px);
  }
  .bento {
    display: grid;
    grid-template: "frames side" auto "plates side" auto "names side" 1fr / minmax(0, 1fr) minmax(280px, 30cqi);
    gap: 8px 16px;
    margin-top: 8px;
  }
  /* Quatre cadres : en carré, plus grands ; l'effet a leur hauteur. */
  .four {
    grid-template: "frames side" auto "plates plates" auto "names names" auto / minmax(0, 1fr) minmax(280px, 34cqi);
  }
  .frames,
  .plates,
  .names {
    display: grid;
    grid-auto-flow: column;
    grid-auto-columns: minmax(0, 1fr);
    gap: 8px 16px;
    min-width: 0;
  }
  .frames {
    grid-area: frames;
    --pv: clamp(168px, 20cqi, 248px);
  }
  .four .frames {
    grid-auto-flow: row;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    --pv: clamp(192px, 25cqi, 280px);
  }
  .plates {
    grid-area: plates;
    --pv: 64px;
  }
  .names {
    grid-area: names;
    --pv: 80px;
  }
  .side {
    grid-area: side;
    display: grid;
    min-width: 0;
    --pv: 360px;
  }
  @container shop (max-width: 720px) {
    .bento,
    .bento.four {
      grid-template: "frames" auto "side" auto "plates" auto "names" auto / minmax(0, 1fr);
    }
    .plates {
      grid-auto-flow: row;
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }
  }
</style>
