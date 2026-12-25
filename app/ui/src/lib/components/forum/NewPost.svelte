<!-- Publier un sujet : un titre, un premier message (texte, pièces jointes), jusqu'à cinq étiquettes. -->
<script lang="ts">
  import { onMount } from "svelte";
  import type { Channel } from "../../api/types";
  import { core, errorText } from "../../state/core.svelte";
  import { ui } from "../../state/ui.svelte";
  import { describePath, releaseFile, type LocalFile } from "../../util/files";
  import { droppedFiles } from "../../util/drop";
  import { isTauri } from "../../api";
  import { Paperclip, X } from "../../icons";
  import Button from "../ui/Button.svelte";

  let { channel, onclose, onposted }: { channel: Channel; onclose: () => void; onposted: (threadId: string) => void } = $props();
  const MAX = 4000;
  let title = $state("");
  let content = $state("");
  let files = $state.raw<LocalFile[]>([]);
  let tags = $state<number[]>([]);
  let busy = $state(false);
  let error = $state("");
  let input = $state<HTMLInputElement>();
  onMount(() => input?.focus());

  const canAttach = $derived(core.canIn(channel.id, "ATTACH_FILES"));
  const ready = $derived(!!title.trim() && (!!content.trim() || files.length > 0) && content.length <= MAX);

  function add(list: LocalFile[]) {
    files = [...files, ...list.filter((f) => !files.some((x) => x.path === f.path))].slice(0, 10);
  }
  async function pick() {
    try {
      add((await core.backend.pickFiles({ multiple: true })).map(describePath));
    } catch (e) {
      ui.toast("error", errorText(e));
    }
  }
  async function drop(e: DragEvent) {
    if (!e.dataTransfer?.files.length || !canAttach) return;
    e.preventDefault();
    try {
      add(await droppedFiles(Array.from(e.dataTransfer.files)));
    } catch (err) {
      ui.toast("error", errorText(err));
    }
  }
  function toggle(id: number) {
    if (tags.includes(id)) tags = tags.filter((t) => t !== id);
    else if (tags.length < 5) tags = [...tags, id];
  }

  async function post(e: SubmitEvent) {
    e.preventDefault();
    if (!ready || busy) return;
    busy = true;
    error = "";
    try {
      const id = await core.backend.createForumPost({ channelId: channel.id, title: title.trim(), content, filePaths: files.map((f) => f.path), tags: tags.filter((t) => channel.forumTags.some((x) => x.id === t)) });
      if (isTauri) files.forEach((f) => releaseFile(f.path));
      onposted(id);
    } catch (err) {
      error = errorText(err);
    } finally {
      busy = false;
    }
  }
</script>

<form class="new" aria-label="Nouveau sujet" onsubmit={post} ondrop={drop} ondragover={(e) => e.preventDefault()} onkeydown={(e) => e.key === "Escape" && !title && !content && onclose()}>
  <input class="title" bind:this={input} bind:value={title} maxlength="100" placeholder="Titre" aria-label="Titre du sujet" />
  <textarea class="scroll-thin" bind:value={content} rows="4" placeholder="Écris le premier message…" aria-label="Premier message"></textarea>
  {#if content.length > MAX}<p class="err" role="alert">{MAX.toLocaleString("fr-FR")} caractères au plus.</p>{/if}
  {#if files.length}
    <ul>
      {#each files as f (f.path)}
        <li><span class="ellipsis">{f.name}</span><button type="button" aria-label="Retirer {f.name}" onclick={() => ((files = files.filter((x) => x !== f)), releaseFile(f.path))}><X size={14} /></button></li>
      {/each}
    </ul>
  {/if}
  {#if channel.forumTags.length}
    <div class="tags" role="group" aria-label="Étiquettes, cinq au plus">
      {#each channel.forumTags as t (t.id)}
        <button type="button" class="chip" class:on={tags.includes(t.id)} aria-pressed={tags.includes(t.id)} onclick={() => toggle(t.id)}>{t.name}</button>
      {/each}
    </div>
  {/if}
  {#if error}<p class="err" role="alert">{error}</p>{/if}
  <div class="actions">
    {#if canAttach}<button type="button" class="attach" onclick={pick}><Paperclip size={18} />Joindre un fichier</button>{/if}
    <span class="grow"></span>
    <Button size="sm" variant="secondary" onclick={onclose}>Annuler</Button>
    <Button size="sm" type="submit" disabled={!ready} loading={busy}>Publier</Button>
  </div>
</form>

<style>
  :global([data-mobile]) .actions {
    flex-wrap: wrap;
  }
  :global([data-mobile]) .actions > :global(.btn) {
    flex: 1;
    height: 44px;
  }
  :global([data-mobile]) .attach {
    flex: 1 0 100%;
    min-height: 44px;
  }
  .new {
    display: flex;
    flex-direction: column;
    gap: 8px;
    margin-top: 8px;
    padding: 12px 16px;
    border-radius: var(--r-8);
    border: 1px solid var(--line-input);
    background: var(--bg-input);
  }
  input,
  textarea {
    width: 100%;
    border: 0;
    outline: none;
    background: none;
    color: var(--text-normal);
    font-size: var(--fs-16);
  }
  .title {
    height: 32px;
    font-weight: 600;
    color: var(--text-strong);
  }
  textarea {
    resize: vertical;
    min-height: 80px;
    line-height: calc(22px * var(--font-scale));
  }
  input::placeholder,
  textarea::placeholder {
    color: var(--text-placeholder);
  }
  input:focus-visible,
  textarea:focus-visible {
    box-shadow: 0 1px 0 var(--accent);
  }
  ul,
  .tags {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
  }
  li {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    max-width: 240px;
    height: 28px;
    padding: 0 8px;
    border-radius: var(--r-4);
    background: var(--bg-card);
    font-size: var(--fs-12);
  }
  li button {
    display: flex;
    color: var(--interactive-normal);
  }
  .chip {
    height: 28px;
    padding: 0 12px;
    border-radius: 14px;
    border: 1px solid var(--line-input);
    font-size: var(--fs-14);
    color: var(--interactive-normal);
  }
  .chip.on {
    border-color: var(--accent);
    color: var(--text-strong);
  }
  .actions {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .grow {
    flex: 1;
  }
  .attach {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: var(--fs-14);
    color: var(--interactive-normal);
  }
  .attach:hover {
    color: var(--interactive-hover);
  }
  .err {
    font-size: var(--fs-14);
    color: var(--danger-text);
  }
</style>
