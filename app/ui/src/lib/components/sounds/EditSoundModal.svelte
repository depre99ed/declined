<!-- Renommer un de mes sons, changer son emoji ou son volume. -->
<script lang="ts">
  import type { MySound } from "../../api/types";
  import { core, errorText } from "../../state/core.svelte";
  import { ui } from "../../state/ui.svelte";
  import { mySounds } from "../../state/mySounds.svelte";
  import { SmilePlus, X } from "../../icons";
  import Button from "../ui/Button.svelte";
  import Modal from "../ui/Modal.svelte";
  import Popout from "../ui/Popout.svelte";
  import Slider from "../ui/Slider.svelte";
  import TextInput from "../ui/TextInput.svelte";
  import EmojiPicker from "../chat/EmojiPicker.svelte";

  let { sound, onclose }: { sound: MySound; onclose: () => void } = $props();
  // svelte-ignore state_referenced_locally
  let name = $state(sound.name);
  // svelte-ignore state_referenced_locally
  let emoji = $state<string | null>(sound.emoji ?? null);
  // svelte-ignore state_referenced_locally
  let volume = $state(sound.volume);
  let picking = $state(false);
  let busy = $state(false);
  let anchor = $state<HTMLButtonElement>();

  async function save(e: SubmitEvent) {
    e.preventDefault();
    if (!name.trim() || busy) return;
    busy = true;
    try {
      await core.backend.updateMySound({ id: sound.id, name: name.trim(), emoji, volume });
      await mySounds.load();
      onclose();
    } catch (err) {
      ui.toast("error", errorText(err));
    } finally {
      busy = false;
    }
  }
</script>

<Modal title="Modifier le son" size="cc" {onclose}>
  <form id="edit-sound" onsubmit={save}>
    <div class="two">
      <div class="grow"><TextInput label="Nom du son" bind:value={name} maxlength={32} data-autofocus /></div>
      <div class="f">
        <span class="label">Emoji</span>
        <div class="em">
          <button type="button" class="pick" bind:this={anchor} aria-label={emoji ? `Emoji choisi : ${emoji}. Changer` : "Choisir un emoji"} aria-expanded={picking} onclick={() => (picking = !picking)}>{#if emoji}<span class="emoji">{emoji}</span>{:else}<SmilePlus size={20} />{/if}</button>
          {#if emoji}<button type="button" class="x" aria-label="Retirer l'emoji" onclick={() => (emoji = null)}><X size={16} /></button>{/if}
        </div>
      </div>
    </div>
    <div class="f">
      <span class="label">Volume</span>
      <Slider label="Volume du son" bind:value={volume} max={100} step={1} format={(v) => `${v} %`} />
    </div>
  </form>
  {#snippet footer()}
    <Button variant="secondary" onclick={onclose}>Annuler</Button>
    <Button type="submit" form="edit-sound" loading={busy} disabled={!name.trim()}>Enregistrer</Button>
  {/snippet}
</Modal>

{#if picking}
  <Popout {anchor} side="right" align="center" label="Choisir un emoji" onclose={() => (picking = false)}>
    <EmojiPicker
      onpick={(e) => {
        if (!e.unicode) return ui.toast("info", "Choisis un emoji standard pour un son.");
        emoji = e.unicode;
        picking = false;
      }}
    />
  </Popout>
{/if}

<style>
  form,
  .f {
    display: flex;
    flex-direction: column;
    gap: 24px;
  }
  .f {
    gap: 8px;
  }
  .two {
    display: flex;
    gap: 16px;
  }
  .grow {
    flex: 1;
    min-width: 0;
  }
  .label {
    font-size: var(--fs-14);
    font-weight: 500;
    color: var(--text-normal);
  }
  .em {
    display: flex;
    align-items: center;
    gap: 4px;
  }
  .pick {
    width: 44px;
    height: 44px;
    display: flex;
    align-items: center;
    justify-content: center;
    border-radius: var(--r-8);
    border: 1px solid var(--line-field);
    color: var(--interactive-normal);
  }
  .pick:hover {
    color: var(--interactive-hover);
    background: var(--bg-nav-hover);
  }
  .emoji {
    font-size: 22px;
    line-height: 1;
  }
  .x {
    display: flex;
    color: var(--interactive-normal);
    border-radius: 50%;
  }
  .x:hover {
    color: var(--interactive-hover);
  }
</style>
