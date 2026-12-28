<!-- Barre d'actions flottante en haut à droite d'un message survolé (capture 15). Maj : actions rapides. -->
<script lang="ts">
  import { haptic } from "../../util/haptics";
  import type { Message } from "../../api/types";
  import { core } from "../../state/core.svelte";
  import { ui } from "../../state/ui.svelte";
  import { tooltip } from "../../actions/tooltip";
  import { SmilePlus, Pencil, Reply, MessagesSquare, Ellipsis, Trash2, Pin, IdCard } from "../../icons";
  import { copyText } from "../../util/clipboard";
  import EmojiGlyph from "./EmojiGlyph.svelte";
  import { getChat } from "./chatContext.svelte";
  import { quickReactions, messageMenu, canThread, startThread, deleteMessage, canManage, togglePin, canPin, editable } from "./messageActions";

  let { message: m, onreact }: { message: Message; onreact: (anchor: HTMLElement, burst?: boolean) => void } = $props();
  const ctx = getChat();
  const mine = $derived(core.isMe(m.authorId));
  const canReact = $derived(ctx.can("ADD_REACTIONS"));
  const quick = $derived(quickReactions(3));
  let shift = $state(false);

  function more(e: MouseEvent) {
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    ctx.pinnedHover = m.id;
    ui.contextMenu = { x: r.left - 200, y: r.bottom + 4, items: messageMenu(m, ctx, (burst) => onreact(e.currentTarget as HTMLElement, burst)), label: "Plus" };
  }
</script>

<svelte:window onkeydown={(e) => (shift = e.shiftKey)} onkeyup={(e) => (shift = e.shiftKey)} />

<div class="bar" role="toolbar" aria-label="Actions du message">
  {#if canReact}
    {#each quick as q (q.unicode)}
      <button type="button" class="b" aria-label="Réagir avec {q.unicode ?? `:${q.name}:`}" use:tooltip={`Réagir avec ${q.unicode ?? `:${q.name}:`}`} onclick={() => (haptic("reaction"), core.toggleReaction(m, q))}><EmojiGlyph emoji={q} size={20} /></button>
    {/each}
    <span class="sep"></span>
    <button
      type="button"
      class="b"
      aria-label="Ajouter une réaction"
      use:tooltip={"Ajouter une réaction"}
      onclick={(e) => {
        ctx.pinnedHover = m.id;
        onreact(e.currentTarget);
      }}><SmilePlus size={20} /></button
    >
  {/if}
  {#if shift && !m.once && canPin(ctx)}
    <button type="button" class="b" aria-label={m.pinned ? "Désépingler" : "Épingler"} use:tooltip={m.pinned ? "Désépingler" : "Épingler"} onclick={() => togglePin(m)}><Pin size={20} /></button>
  {/if}
  {#if mine && editable(m)}
    <button type="button" class="b" aria-label="Modifier" use:tooltip={"Modifier"} onclick={() => (ctx.editing = m.id)}><Pencil size={20} /></button>
  {/if}
  {#if !m.once && !ctx.starter && ctx.can("SEND_MESSAGES")}<button
    type="button"
    class="b"
    aria-label="Répondre"
    use:tooltip={"Répondre"}
    onclick={() => {
      ctx.replyTo = m;
      ctx.composer?.focus();
    }}><Reply size={20} /></button
  >{/if}
  {#if canThread(m, ctx)}
    <button type="button" class="b" aria-label="Créer un fil" use:tooltip={"Créer un fil"} onclick={() => startThread(m, ctx)}><MessagesSquare size={20} /></button>
  {/if}
  {#if shift && canManage(m, ctx)}
    <button type="button" class="b danger" aria-label="Supprimer" use:tooltip={"Supprimer"} onclick={() => deleteMessage(m, true)}><Trash2 size={20} /></button>
  {/if}
  {#if shift}
    <button type="button" class="b" aria-label="Copier l'identifiant" use:tooltip={"Copier l'identifiant"} onclick={() => copyText(m.id)}><IdCard size={20} /></button>
  {:else}
    <button type="button" class="b" aria-label="Plus" use:tooltip={"Plus"} data-menu-trigger onclick={more}><Ellipsis size={20} /></button>
  {/if}
</div>

<style>
  .bar {
    position: absolute;
    top: -16px;
    right: 14px;
    z-index: 2;
    display: flex;
    align-items: center;
    height: 34px;
    padding: 0 2px;
    border-radius: var(--r-8);
    background: var(--bg-elevated);
    border: 1px solid var(--line-menu);
    box-shadow: var(--shadow-pop);
  }
  .b {
    width: 32px;
    height: 30px;
    display: flex;
    align-items: center;
    justify-content: center;
    border-radius: 6px;
    color: var(--interactive-normal);
  }
  .b:hover {
    background: var(--bg-menu-hover);
    color: var(--interactive-hover);
  }
  .b.danger {
    color: var(--danger);
  }
  .sep {
    width: 1px;
    height: 20px;
    margin: 0 4px;
    background: var(--line-menu);
  }
</style>
