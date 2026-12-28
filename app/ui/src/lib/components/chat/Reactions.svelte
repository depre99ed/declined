<script lang="ts">
  import { haptic } from "../../util/haptics";
  import type { Message, Reaction } from "../../api/types";
  import { core } from "../../state/core.svelte";
  import { tooltip } from "../../actions/tooltip";
  import { SmilePlus } from "../../icons";
  import EmojiGlyph from "./EmojiGlyph.svelte";
  import { bursts, reactionKey } from "../../state/bursts.svelte";

  let { message, onadd, canReact = true }: { message: Message; onadd: (anchor: HTMLElement) => void; canReact?: boolean } = $props();

  const mine = $derived(bursts.list.filter((b) => b.message === message.id));
  /** Huit directions, un peu vers le haut. */
  const RAYS = Array.from({ length: 8 }, (_, i) => {
    const a = (i / 8) * 2 * Math.PI + 0.3;
    return { x: Math.round(Math.cos(a) * 44), y: Math.round(Math.sin(a) * 34 - 14) };
  });

  function who(r: Reaction) {
    const names = r.userIds.map((id) => (core.isMe(id) ? "toi" : core.displayName(id)));
    const others = r.count - names.length;
    const list = others > 0 ? [...names, `${others} autre${others > 1 ? "s" : ""}`] : names;
    const label = r.emoji.unicode ?? `:${r.emoji.name}:`;
    if (!list.length) return label;
    const text = list.length > 1 ? `${list.slice(0, -1).join(", ")} et ${list[list.length - 1]}` : list[0];
    return `${label}, ${r.superIds.length ? "super réaction" : "réaction"} de ${text}`;
  }
</script>

<div class="reactions">
  {#each message.reactions as r (r.emoji.customId ?? r.emoji.unicode)}
    <button
      type="button"
      class="r"
      class:me={r.me}
      class:big={r.superIds.length > 0}
      aria-pressed={r.me}
      aria-label="{r.emoji.unicode ?? r.emoji.name}, {r.count} réaction{r.count > 1 ? 's' : ''}"
      use:tooltip={who(r)}
      disabled={!canReact && !r.me}
      onclick={() => (haptic("reaction"), core.toggleReaction(message, r.emoji))}
    >
      <EmojiGlyph emoji={r.emoji} size={r.superIds.length ? 24 : 18} />
      {#each mine.filter((b) => b.key === reactionKey(r)) as b (b.id)}
        <span class="burst" aria-hidden="true">
          {#each RAYS as p, i (i)}<span style:--x="{p.x}px" style:--y="{p.y}px"><EmojiGlyph emoji={r.emoji} size={18} /></span>{/each}
        </span>
      {/each}
      <span class="n tabular">{r.count}</span>
    </button>
  {/each}
  {#if canReact}
    <button type="button" class="r add" aria-label="Ajouter une réaction" use:tooltip={"Ajouter une réaction"} onclick={(e) => onadd(e.currentTarget)}><SmilePlus size={18} /></button>
  {/if}
</div>

<style>
  :global([data-mobile]) .reactions {
    gap: 6px;
    padding: 6px 0 2px;
  }
  :global([data-mobile]) .r {
    height: 34px;
    padding: 0 10px;
    border-radius: 10px;
  }
  .reactions {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
    padding-top: 4px;
  }
  .r {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 26px;
    padding: 0 8px;
    border-radius: var(--r-8);
    border: 1px solid transparent;
    background: var(--bg-reaction);
    transition:
      background-color var(--t-fast) var(--ease),
      border-color var(--t-fast) var(--ease);
  }
  .big {
    position: relative;
    height: 32px;
  }
  .burst {
    position: absolute;
    left: 11px;
    top: 50%;
    z-index: 2;
    pointer-events: none;
  }
  .burst > span {
    position: absolute;
    margin: -9px 0 0 0;
    animation: fly 800ms cubic-bezier(0.15, 0.7, 0.3, 1) both;
  }
  @keyframes fly {
    from {
      transform: scale(0.4);
      opacity: 1;
    }
    60% {
      opacity: 1;
    }
    to {
      transform: translate(var(--x), var(--y)) scale(1.1);
      opacity: 0;
    }
  }
  .r:hover {
    border-color: var(--line-input);
  }
  .r.me {
    background: var(--bg-reaction-me);
    border-color: var(--accent);
  }
  .n {
    font-size: var(--fs-14);
    font-weight: 600;
    color: var(--interactive-normal);
  }
  .me .n {
    color: var(--accent-text);
  }
  .add {
    color: var(--interactive-normal);
    padding: 0 6px;
  }
  .add:hover {
    color: var(--interactive-hover);
  }
</style>
