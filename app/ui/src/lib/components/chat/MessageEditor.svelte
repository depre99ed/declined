<!-- Modification en place : Échap annuler • Entrée enregistrer (vide → proposition de suppression). -->
<script lang="ts">
  import { onDestroy } from "svelte";
  import type { Message } from "../../api/types";
  import { core, errorText } from "../../state/core.svelte";
  import { ui } from "../../state/ui.svelte";
  import { autosize } from "../../actions/autosize";
  import { getChat } from "./chatContext.svelte";
  import { deleteMessage } from "./messageActions";
  import { encode, decode, type TokenMap } from "../../util/composeText";

  let { message }: { message: Message } = $props();
  const ctx = getChat();
  const map: TokenMap = new Map();
  let text = $state(decode(message.content, { user: (id) => core.displayName(id, ctx.serverId), channel: (id) => core.channel(id)?.name ?? id }, map));
  let ta = $state<HTMLTextAreaElement>();

  $effect(() => {
    if (!ta) return;
    ta.focus();
    ta.setSelectionRange(ta.value.length, ta.value.length);
  });
  // Message supprimé pendant sa modification : le clavier revient à la zone de saisie.
  onDestroy(() => {
    if (ctx.editing === message.id) cancel();
  });

  const MAX = 4000;
  const size = $derived([...encode(text.trim(), map)].length);

  function cancel() {
    ctx.editing = null;
    ctx.composer?.focus();
  }

  async function save() {
    const content = encode(text.trim(), map);
    if (!content && !message.attachments.length) {
      ctx.editing = null;
      deleteMessage(message);
      return;
    }
    if (content === message.content) return cancel();
    if (size > MAX) return void ui.toast("warning", `Ton message dépasse ${MAX.toLocaleString("fr-FR")} caractères : raccourcis-le.`);
    try {
      await core.backend.editMessage({ channelId: message.channelId, messageId: message.id, content });
      cancel();
    } catch (e) {
      ui.toast("error", errorText(e));
    }
  }

  function key(e: KeyboardEvent) {
    if (e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      cancel();
    } else if (e.key === "Enter" && !e.shiftKey) {
      e.preventDefault();
      save();
    }
  }
</script>

<div class="editor">
  <div class="box">
    <textarea class="scroll" bind:this={ta} bind:value={text} use:autosize={{ max: 0.4, value: text }} rows="1" aria-label="Modifier le message" onkeydown={key}></textarea>
  </div>
  <p class="help">Échap pour <button type="button" onclick={cancel}>annuler</button> • Entrée pour <button type="button" onclick={save}>enregistrer</button>{#if size > MAX - 200} • <span class="tabular" class:over={size > MAX}>{size.toLocaleString("fr-FR")} caractères sur {MAX.toLocaleString("fr-FR")}</span>{/if}</p>
</div>

<style>
  .editor {
    padding: 4px 0;
  }
  .box {
    border-radius: var(--r-8);
    background: var(--bg-input);
    border: 1px solid var(--line-input);
    padding: 11px 16px;
  }
  textarea {
    display: block;
    width: 100%;
    resize: none;
    border: 0;
    outline: none;
    background: transparent;
    font-size: var(--fs-16);
    line-height: calc(22px * var(--font-scale));
    color: var(--text-normal);
    max-height: 40vh;
  }
  .help {
    margin-top: 4px;
    font-size: var(--fs-12);
    color: var(--text-normal);
  }
  .over {
    color: var(--danger-text);
  }
  .help button {
    color: var(--link);
  }
  .help button:hover {
    text-decoration: underline;
  }
</style>
