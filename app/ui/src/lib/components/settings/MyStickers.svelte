<!-- « Mes autocollants » : ajouter, renommer, supprimer. -->
<script lang="ts">
  import { words } from "../../util/words";
  import { onMount } from "svelte";
  import type { MySticker } from "../../api/types";
  import { core, errorText } from "../../state/core.svelte";
  import { ui } from "../../state/ui.svelte";
  import { MAX_MY_STICKERS, myStickers } from "../../state/myStickers.svelte";
  import { tooltip } from "../../actions/tooltip";
  import { Trash2 } from "../../icons";
  import Button from "../ui/Button.svelte";
  import ConfirmModal from "../ui/ConfirmModal.svelte";
  import Spinner from "../ui/Spinner.svelte";
  import StickerImage from "../stickers/StickerImage.svelte";
  import { addMySticker } from "../stickers/pick";

  let error = $state("");
  onMount(() => void myStickers.load().catch((e) => (error = errorText(e))));

  async function rename(s: MySticker, input: HTMLInputElement) {
    const name = input.value.trim();
    if (name === s.name) return;
    if (!name) return void (input.value = s.name);
    try {
      await core.backend.renameMySticker({ id: s.id, name });
      await myStickers.load();
    } catch (e) {
      input.value = s.name;
      ui.toast("error", errorText(e));
    }
  }
  const remove = (s: MySticker) =>
    ui.openModal(ConfirmModal, {
      title: `Supprimer « ${s.name} »`,
      text: `Cet autocollant est effacé de ${words.here}. Ceux déjà envoyés restent dans les conversations.`,
      confirm: "Supprimer",
      danger: true,
      onconfirm: () => myStickers.remove(s.id),
    });
</script>

<div class="head">
  <Button variant="secondary" onclick={addMySticker} disabled={myStickers.list.length >= MAX_MY_STICKERS}>Ajouter un autocollant</Button>
  <span class="count tabular">{myStickers.list.length} / {MAX_MY_STICKERS}</span>
</div>
{#if error}
  <p class="none" role="alert">{error}</p>
{:else if !myStickers.loaded}
  <div class="wait"><Spinner /></div>
{:else if myStickers.list.length}
  <ul>
    {#each myStickers.list as s (s.id)}
      <li>
        <StickerImage src={s.url} size={96} alt={s.name} />
        <input value={s.name} maxlength="32" aria-label="Nom de l'autocollant {s.name}" spellcheck="false" onblur={(e) => rename(s, e.currentTarget)} onkeydown={(e) => e.key === "Enter" && e.currentTarget.blur()} />
        <button type="button" class="del" aria-label="Supprimer {s.name}" use:tooltip={"Supprimer"} onclick={() => remove(s)}><Trash2 size={16} /></button>
      </li>
    {/each}
  </ul>
{:else}
  <p class="none">Aucun autocollant pour l'instant. Ajoute une photo ou une image (JPEG, PNG, WebP, GIF, APNG) : tu pourras l'envoyer dans n'importe quelle conversation.</p>
{/if}

<style>
  .head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
  }
  .count {
    font-size: var(--fs-14);
    color: var(--text-muted);
  }
  ul {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(128px, 1fr));
    gap: 16px;
    margin-top: 16px;
  }
  li {
    position: relative;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
    padding: 8px;
    border-radius: var(--r-8);
    background: var(--bg-card);
  }
  input {
    width: 100%;
    height: 28px;
    padding: 0 6px;
    text-align: center;
    border: 1px solid transparent;
    border-radius: var(--r-4);
    background: none;
    font-size: var(--fs-14);
    color: var(--text-normal);
  }
  input:hover {
    border-color: var(--line-input);
  }
  input:focus-visible {
    outline: none;
    border-color: var(--accent);
  }
  .del {
    position: absolute;
    top: 4px;
    right: 4px;
    width: 28px;
    height: 28px;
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
  .wait {
    display: flex;
    justify-content: center;
    padding: 32px;
  }
  .none {
    margin-top: 16px;
    font-size: var(--fs-14);
    line-height: calc(20px * var(--font-scale));
    color: var(--text-muted);
  }
</style>
