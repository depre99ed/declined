<!-- Émojis personnalisés (capture 28) : ajout, renommage en place, suppression. -->
<script lang="ts">
  import { droppedFiles } from "../../../util/drop";
  import type { CustomEmoji, Server } from "../../../api/types";
  import { core, errorText } from "../../../state/core.svelte";
  import { ui } from "../../../state/ui.svelte";
  import { describePath } from "../../../util/files";
  import { tooltip } from "../../../actions/tooltip";
  import { Trash2 } from "../../../icons";
  import Button from "../../ui/Button.svelte";
  import Avatar from "../../ui/Avatar.svelte";
  import ConfirmModal from "../../ui/ConfirmModal.svelte";
  import PageHead from "./PageHead.svelte";

  let { server }: { server: Server } = $props();
  const MAX = 50;
  let busy = $state(false);
  let over = $state(false);
  const left = $derived(MAX - server.emojis.length);

  const toName = (file: string) => {
    const n = file.replace(/\.[^.]+$/, "").normalize("NFD").replace(/[\u0300-\u036f]/g, "").replace(/[^A-Za-z0-9_]+/g, "_").replace(/^_+|_+$/g, "").slice(0, 32);
    return n.length >= 2 ? n : "emoji";
  };
  const free = (base: string, taken: Set<string>) => {
    let n = base;
    for (let i = 2; taken.has(n.toLowerCase()); i++) n = `${base.slice(0, 29)}_${i}`;
    taken.add(n.toLowerCase());
    return n;
  };

  async function add(files: { path: string; name: string }[]) {
    if (!files.length) return;
    busy = true;
    const taken = new Set(server.emojis.map((e) => e.name.toLowerCase()));
    if (files.length > left) ui.toast("warning", `Le serveur est limité à ${MAX} émojis.`);
    try {
      for (const f of files.slice(0, left)) await core.backend.uploadEmoji({ serverId: server.id, name: free(toName(f.name), taken), path: f.path });
    } catch (e) {
      ui.toast("error", errorText(e));
    } finally {
      busy = false;
    }
  }
  async function pick() {
    const paths = await core.backend.pickFiles({ multiple: true, images: true });
    await add(paths.map((p) => ({ path: p, name: describePath(p).name })));
  }
  async function drop(e: DragEvent) {
    e.preventDefault();
    over = false;
    const list = await droppedFiles(Array.from(e.dataTransfer?.files ?? []));
    await add(list.filter((f) => f.mime.startsWith("image/")).map((f) => ({ path: f.path, name: f.name })));
  }
  async function rename(e: CustomEmoji, input: HTMLInputElement) {
    const n = input.value.trim();
    if (n === e.name) return;
    if (!/^[A-Za-z0-9_]{2,32}$/.test(n)) {
      ui.toast("warning", "Un nom d'émoji fait 2 à 32 caractères : lettres sans accent, chiffres ou tiret bas.");
      input.value = e.name;
      return;
    }
    try {
      await core.backend.renameEmoji({ serverId: server.id, emojiId: e.id, name: n });
    } catch (err) {
      input.value = e.name;
      ui.toast("error", errorText(err));
    }
  }
  const remove = (e: CustomEmoji) =>
    ui.openModal(ConfirmModal, {
      title: `Supprimer :${e.name}:`,
      text: "Les anciens messages qui l'utilisent afficheront son nom à la place.",
      confirm: "Supprimer",
      danger: true,
      onconfirm: () => core.backend.deleteEmoji({ serverId: server.id, emojiId: e.id }),
    });
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
  class={["zone", { over }]}
  ondragover={(e) => {
    e.preventDefault();
    over = true;
  }}
  ondragleave={() => (over = false)}
  ondrop={drop}
>
  <PageHead title="Émojis" text="Jusqu'à {MAX} émojis, fixes ou animés, utilisables par tous les membres du serveur." />
  <Button size="lg" onclick={pick} loading={busy} disabled={left <= 0}>Ajouter des émojis</Button>
  <p class="tip">Tu peux aussi déposer plusieurs images sur cette page : chaque émoji prend le nom de son fichier.</p>
  <div class="sep"></div>
  {#if server.emojis.length}
    <div class="cap">Émojis · {left} emplacement{left > 1 ? "s" : ""} libre{left > 1 ? "s" : ""}</div>
    <div role="table" aria-label="Émojis du serveur">
      <div class="tr th" role="row"><span role="columnheader">Image</span><span role="columnheader">Nom</span><span role="columnheader">Ajouté par</span><span></span></div>
      {#each server.emojis as e (e.id)}
        <div class="tr" role="row">
          <img src={e.image.url} alt="" />
          <span class="name"><span aria-hidden="true">:</span><input value={e.name} aria-label="Nom de l'émoji {e.name}" maxlength="32" spellcheck="false" onblur={(ev) => rename(e, ev.currentTarget)} onkeydown={(ev) => ev.key === "Enter" && ev.currentTarget.blur()} /><span aria-hidden="true">:</span></span>
          <span class="by"><Avatar src={core.avatarUrl(e.createdBy)} size={24} alt="" /><span class="ellipsis">{core.displayName(e.createdBy, server.id)}</span></span>
          <button type="button" class="del" aria-label="Supprimer l'émoji {e.name}" use:tooltip={"Supprimer"} onclick={() => remove(e)}><Trash2 size={18} /></button>
        </div>
      {/each}
    </div>
  {:else}
    <div class="none">
      <h2>Aucun émoji</h2>
      <p>Ajoute une image pour commencer.</p>
    </div>
  {/if}
</div>

<style>
  .zone {
    outline: 2px dashed transparent;
    outline-offset: 12px;
    border-radius: var(--r-8);
  }
  .zone.over {
    outline-color: var(--accent);
  }
  .zone :global(.head) {
    margin-bottom: 24px;
  }
  .tip {
    margin-top: 24px;
    font-size: var(--fs-14);
    line-height: calc(18px * var(--font-scale));
    color: var(--interactive-normal);
  }
  .sep {
    height: 1px;
    margin: 24px 0 32px;
    background: var(--line);
  }
  .cap {
    margin-bottom: 8px;
    font-size: var(--fs-16);
    font-weight: 500;
  }
  .tr {
    display: grid;
    grid-template-columns: 72px 1fr 200px 40px;
    align-items: center;
    min-height: 56px;
    border-bottom: 1px solid var(--line);
  }
  .th {
    min-height: 40px;
    font-size: var(--fs-14);
    font-weight: 500;
    color: var(--interactive-normal);
  }
  img {
    width: 32px;
    height: 32px;
    object-fit: contain;
  }
  .name {
    display: flex;
    align-items: center;
    color: var(--text-faint);
  }
  .name input {
    field-sizing: content;
    min-width: 32px;
    max-width: 240px;
    height: 32px;
    padding: 0 6px;
    border: 1px solid transparent;
    border-radius: var(--r-4);
    background: none;
    font-size: var(--fs-16);
    color: var(--text-normal);
  }
  .name input:hover {
    border-color: var(--line-input);
  }
  .name input:focus-visible {
    outline: none;
    border-color: var(--accent);
  }
  .by {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
    padding-right: 16px;
    font-size: var(--fs-14);
  }
  .del {
    width: 32px;
    height: 32px;
    display: flex;
    align-items: center;
    justify-content: center;
    border-radius: var(--r-8);
    color: var(--interactive-normal);
  }
  .del:hover {
    color: var(--danger-text);
    background: var(--bg-nav-hover);
  }
  .none {
    padding-top: 32px;
    color: var(--text-muted);
  }
  .none h2 {
    font-size: var(--fs-20);
    font-weight: 500;
  }
  .none p {
    margin-top: 4px;
    font-size: var(--fs-16);
  }
</style>
