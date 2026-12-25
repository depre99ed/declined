<!--
  Menu sur téléphone : une feuille du bas, entrées de 56 px groupées en cartes, sous-menus dans la même feuille
  (le geste de retour remonte d'un cran).
-->
<script lang="ts">
  import type { MenuHead, MenuItem } from "../../state/ui.svelte";
  import { ArrowLeft, Check, ChevronRight, SmilePlus } from "../../icons";
  import EmojiGlyph from "../chat/EmojiGlyph.svelte";
  import StatusDot from "../ui/StatusDot.svelte";
  import Slider from "../ui/Slider.svelte";
  import Sheet from "./Sheet.svelte";

  let { items, label, head, onclose }: { items: MenuItem[]; label: string; head?: MenuHead | null; onclose: () => void } = $props();
  type Item = Extract<MenuItem, { label: string }>;
  const isItem = (m: MenuItem): m is Item => (m.kind ?? "item") === "item";

  /** Sous-menus ouverts, du plus large au plus précis. */
  let path = $state.raw<Item[]>([]);
  const shown = $derived(path.length ? (path[path.length - 1].submenu ?? []) : items);
  const title = $derived(head === null ? "" : (head?.title ?? label.replace(/^Menu (de |d'|du |des )/, "")));
  /** Une case cochée dans un menu qui reste ouvert change tout de suite d'aspect. */
  let flipped = $state<Record<string, boolean>>({});
  const checked = (it: Item, i: number) => it.checked !== (flipped[path.length + "/" + i] ?? false);

  type Block = { rows: { it: Item; i: number }[] } | { other: MenuItem; more?: Item };
  const blocks = $derived.by((): Block[] => {
    const out: Block[] = [];
    let rows: { it: Item; i: number }[] = [];
    const flush = () => {
      if (rows.length) out.push({ rows });
      rows = [];
    };
    let more: { other: MenuItem; more?: Item } | null = null;
    shown.forEach((it, i) => {
      if (isItem(it)) {
        if (it.id === "react-more" && more) more.more = it;
        else rows.push({ it, i });
      } else {
        flush();
        if (it.kind !== "separator") out.push((more = { other: it }));
      }
    });
    flush();
    return out;
  });

  function pick(it: Item, i: number, e: MouseEvent) {
    if (it.submenu) return void (path = [...path, it]);
    if (it.keepOpen && !it.radio) flipped[path.length + "/" + i] = !flipped[path.length + "/" + i];
    if (!it.keepOpen) onclose();
    it.onclick?.(e);
  }
  const back = () => (path.length ? (path = path.slice(0, -1)) : onclose());
</script>

<Sheet {label} z={300} {onclose} onback={back}>
  {#if path.length}
    <div class="sub">
      <button type="button" aria-label="Retour" onclick={back}><ArrowLeft size={24} /></button>
      <h2 class="ellipsis">{path[path.length - 1].label}</h2>
      <span></span>
    </div>
  {:else if head?.tiles}
    <div class="big">
      <span class="pic">{#if head.image}<img src={head.image} alt="" />{:else}{head.initials}{/if}</span>
      <h2>{title}</h2>
      <p>
        <span class="on">{head.online} en ligne</span>
        <span>{head.members} membre{(head.members ?? 0) > 1 ? "s" : ""}</span>
      </p>
      <div class="tiles">
        {#each head.tiles as t (t.label)}
          {@const Icon = t.icon}
          <button type="button" onclick={(e) => pick(t, -1, e)}><span class="tile">{#if Icon}<Icon size={24} />{/if}</span>{t.label}</button>
        {/each}
      </div>
    </div>
  {:else if title}
    <div class={["head", { solo: !head?.image && !head?.initials }]}>
      {#if head?.image || head?.initials}
        <span class={["pic", { round: head.round }]}>{#if head.image}<img src={head.image} alt="" />{:else}{head.initials}{/if}</span>
      {/if}
      <h2 class="ellipsis">{title}</h2>
    </div>
  {/if}
  <div class="list scroll" role="menu" aria-label={label}>
    {#each blocks as b, k (k)}
      {#if "rows" in b}
        <div class="m-group" role="presentation" style:--m-inset={b.rows.some(({ it }) => it.icon || it.status || it.color !== undefined) ? "56px" : "12px"}>
          {#each b.rows as { it, i } (i)}
            {@const Icon = it.icon}
            {@const led = b.rows.some(({ it }) => it.icon || it.status || it.color !== undefined)}
            <button
              type="button"
              class={["m-row", { danger: it.danger, plain: !led }]}
              role={it.checked !== undefined ? (it.radio ? "menuitemradio" : "menuitemcheckbox") : "menuitem"}
              aria-checked={it.checked !== undefined ? checked(it, i) : undefined}
              aria-haspopup={it.submenu ? "menu" : undefined}
              disabled={it.disabled}
              onclick={(e) => pick(it, i, e)}
            >
              {#if led}
                <span class="lead">
                  {#if Icon}<Icon size={24} />{:else if it.status}<StatusDot status={it.status} size={16} />{:else if it.color !== undefined}<span class="swatch" style:background={it.color ?? "var(--status-offline)"}></span>{/if}
                </span>
              {/if}
              <span class="txt">
                <span>{it.label}</span>
                {#if it.hint}<span class="hint">{it.hint}</span>{/if}
              </span>
              {#if it.submenu && it.checked === undefined}
                <span class="end"><ChevronRight size={24} /></span>
              {:else if it.checked !== undefined}
                {#if it.radio}
                  <span class={["radio", { on: it.checked }]}></span>
                {:else}
                  <span class={["check", { on: checked(it, i) }]}>{#if checked(it, i)}<Check size={16} strokeWidth={3} />{/if}</span>
                {/if}
              {/if}
            </button>
          {/each}
        </div>
      {:else if b.other.kind === "slider"}
        {@const s = b.other}
        <div class="m-group slide" data-no-drag>
          <span>{s.title}</span>
          <Slider label={s.title} value={s.value} min={s.min} max={s.max} format={s.format} oninput={s.oninput} />
        </div>
      {:else if b.other.kind === "reactions"}
        {@const r = b.other}
        <div class="reactions">
          {#each r.emojis as e, n (n)}
            <button
              type="button"
              aria-label="Réagir avec {e.unicode ?? `:${e.name}:`}"
              onclick={() => {
                onclose();
                r.onpick(e);
              }}><EmojiGlyph emoji={e} size={28} /></button
            >
          {/each}
          {#if b.more}
            {@const m = b.more}
            <button type="button" aria-label={m.label} onclick={(e) => (onclose(), m.onclick?.(e))}><SmilePlus size={24} /></button>
          {/if}
        </div>
      {/if}
    {/each}
  </div>
</Sheet>

<style>
  .head {
    flex: none;
    display: flex;
    align-items: center;
    gap: 12px;
    min-height: 48px;
    margin: 16px 16px 0;
  }
  .big {
    flex: none;
    padding: 8px 16px 8px;
  }
  .big .pic {
    width: 60px;
    height: 60px;
    border-radius: 16px;
  }
  .big h2 {
    margin-top: 24px;
    font-size: var(--fs-20);
    overflow-wrap: anywhere;
  }
  .big p {
    display: flex;
    gap: 16px;
    margin-top: 12px;
    font-size: var(--fs-14);
    line-height: calc(20px * var(--font-scale));
  }
  .big p span::before {
    content: "";
    display: inline-block;
    width: 8px;
    height: 8px;
    margin-right: 5px;
    border-radius: 50%;
    background: var(--interactive-normal);
  }
  .big p .on::before {
    background: var(--status-online);
  }
  .tiles {
    display: flex;
    justify-content: space-between;
    margin-top: 28px;
  }
  .tiles button {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
    min-width: 56px;
    font-size: var(--fs-12);
    line-height: calc(16px * var(--font-scale));
    color: var(--interactive-normal);
  }
  .tile {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 48px;
    height: 48px;
    border: 1px solid var(--m-tile-line);
    border-radius: 16px;
    background: var(--m-tile);
    color: var(--text-normal);
  }
  .tiles button:active .tile {
    background: var(--m-press);
  }
  .solo {
    justify-content: center;
    min-height: 40px;
    margin-top: 8px;
  }
  .pic {
    flex: none;
    display: flex;
    align-items: center;
    justify-content: center;
    width: 48px;
    height: 48px;
    border-radius: 16px;
    background: var(--m-tile);
    font-weight: 500;
    overflow: hidden;
  }
  .pic.round {
    border-radius: 50%;
  }
  .pic img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  h2 {
    min-width: 0;
    font-size: calc(18px * var(--font-scale));
    font-weight: 500;
    line-height: calc(24px * var(--font-scale));
    color: var(--text-normal);
  }
  .sub {
    flex: none;
    display: grid;
    grid-template-columns: 56px 1fr 56px;
    align-items: center;
    min-height: 56px;
    text-align: center;
  }
  .sub button {
    display: flex;
    align-items: center;
    justify-content: center;
    height: 48px;
    color: var(--interactive-normal);
  }
  .list {
    display: flex;
    flex-direction: column;
    gap: 24px;
    min-height: 0;
    padding: 16px 16px calc(16px + var(--safe-b));
  }
  .list > * {
    flex: none;
  }
  .m-row {
    gap: 16px;
  }
  .m-row.plain {
    padding: 8px 12px;
  }
  .lead {
    flex: none;
    display: flex;
    align-items: center;
    justify-content: center;
    width: 24px;
  }
  .swatch {
    width: 16px;
    height: 16px;
    border-radius: 50%;
  }
  .txt {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
    overflow-wrap: anywhere;
  }
  .hint {
    font-size: var(--fs-12);
    font-weight: 400;
    line-height: calc(16px * var(--font-scale));
    color: var(--interactive-normal);
  }
  .end {
    display: flex;
    color: var(--interactive-normal);
  }
  .danger {
    color: var(--danger-text);
  }
  .radio,
  .check {
    flex: none;
    display: flex;
    align-items: center;
    justify-content: center;
    width: 24px;
    height: 24px;
    border: 1px solid #65656a;
  }
  .radio {
    border-radius: 50%;
  }
  .check {
    border-radius: 4px;
  }
  .radio.on {
    border: 8px solid var(--accent);
    background: var(--white);
  }
  .check.on {
    border-color: var(--accent);
    background: var(--accent);
    color: var(--white);
  }
  .slide {
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 12px 16px 16px;
    font-size: var(--fs-14);
    color: var(--interactive-normal);
  }
  .reactions {
    display: flex;
    justify-content: space-between;
    gap: 8px;
  }
  .reactions button {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 48px;
    height: 48px;
    border-radius: 50%;
    background: var(--m-tile);
    color: var(--text-normal);
  }
  .reactions button:active {
    background: var(--m-press);
  }
</style>
