<!-- « Définir un statut personnalisé » : emoji + texte + effacement automatique. -->
<script lang="ts">
  import { core, errorText } from "../../state/core.svelte";
  import { ui } from "../../state/ui.svelte";
  import type { EmojiRef } from "../../api/types";
  import { Smile, X } from "../../icons";
  import Modal from "../ui/Modal.svelte";
  import Button from "../ui/Button.svelte";
  import Select from "../ui/Select.svelte";
  import Popout from "../ui/Popout.svelte";
  import EmojiPicker from "../chat/EmojiPicker.svelte";
  import EmojiGlyph from "../chat/EmojiGlyph.svelte";

  let { onclose }: { onclose: () => void } = $props();
  const cur = core.me?.customStatus;
  let text = $state(cur?.text ?? "");
  let emoji = $state<EmojiRef | undefined>(cur?.emoji);
  let clearAfter = $state<number | null>(240);
  let pickerOpen = $state(false);
  let emojiBtn = $state<HTMLButtonElement>();
  let busy = $state(false);

  function endOfDay() {
    const d = new Date();
    d.setHours(23, 59, 59, 999);
    return d.getTime();
  }

  async function save() {
    busy = true;
    try {
      const expiresAt = clearAfter === null ? undefined : clearAfter === -1 ? endOfDay() : Date.now() + clearAfter * 60_000;
      await core.backend.setCustomStatus({ customStatus: text.trim() || emoji ? { text: text.trim(), emoji, expiresAt } : null });
      onclose();
    } catch (e) {
      ui.toast("error", errorText(e));
    } finally {
      busy = false;
    }
  }
</script>

<Modal title="Définir un statut personnalisé" {onclose}>
  <div class="form">
    <label class="lab" for="cs-text">Quoi de neuf, {core.me?.displayName} ?</label>
    <div class="box">
      <button class="emo" type="button" bind:this={emojiBtn} aria-label="Choisir un emoji" onclick={() => (pickerOpen = !pickerOpen)}>
        {#if emoji}<EmojiGlyph {emoji} size={20} />{:else}<Smile size={20} />{/if}
      </button>
      <input id="cs-text" bind:value={text} maxlength="128" placeholder="La tempête approche" data-autofocus onkeydown={(e) => e.key === "Enter" && save()} />
      {#if text || emoji}
        <button class="clr" type="button" aria-label="Effacer" onclick={() => ((text = ""), (emoji = undefined))}><X size={16} /></button>
      {/if}
    </div>
    <span class="lab">Effacer après</span>
    <Select
      label="Effacer après"
      bind:value={clearAfter}
      options={[
        { value: -1, label: "Aujourd'hui" },
        { value: 240, label: "4 heures" },
        { value: 60, label: "1 heure" },
        { value: 30, label: "30 minutes" },
        { value: null, label: "Ne pas effacer" },
      ]}
    />
  </div>
  {#snippet footer()}
    <Button variant="secondary" onclick={onclose}>Annuler</Button>
    <Button loading={busy} onclick={save}>Enregistrer</Button>
  {/snippet}
</Modal>

{#if pickerOpen}
  <Popout anchor={emojiBtn} side="bottom" align="start" onclose={() => (pickerOpen = false)} label="Sélecteur d'emojis">
    <EmojiPicker
      onpick={(e) => {
        emoji = e;
        pickerOpen = false;
      }}
    />
  </Popout>
{/if}

<style>
  .form {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .lab {
    font-size: var(--fs-12);
    font-weight: 600;
    color: var(--text-muted);
    margin-top: 8px;
  }
  .box {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 40px;
    padding: 0 8px;
    border-radius: var(--r-8);
    border: 1px solid var(--line-field);
    background: var(--bg-input-alt);
  }
  .box:focus-within {
    border-color: var(--accent);
  }
  .emo,
  .clr {
    display: flex;
    color: var(--interactive-normal);
    border-radius: var(--r-4);
  }
  .emo:hover,
  .clr:hover {
    color: var(--interactive-hover);
  }
  input {
    flex: 1;
    min-width: 0;
    background: none;
    border: 0;
    outline: none;
    font-size: var(--fs-16);
  }
  input::placeholder {
    color: var(--text-placeholder);
  }
</style>
