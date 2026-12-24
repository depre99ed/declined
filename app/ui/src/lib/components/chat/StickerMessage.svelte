<!-- Un autocollant dans la conversation : sans cadre, 160 px, sans bouton de téléchargement.
     Clic : son nom et « Ajouter à mes autocollants ». -->
<script lang="ts">
  import type { Attachment } from "../../api/types";
  import { core, errorText } from "../../state/core.svelte";
  import { myStickers } from "../../state/myStickers.svelte";
  import { ui } from "../../state/ui.svelte";
  import { Clock, Download } from "../../icons";
  import Button from "../ui/Button.svelte";
  import Popout from "../ui/Popout.svelte";
  import Spinner from "../ui/Spinner.svelte";
  import StickerImage from "../stickers/StickerImage.svelte";

  let { attachment: a, name, createdAt, persona = false }: { attachment: Attachment; name: string; createdAt: number; persona?: boolean } = $props();
  let open = $state(false);
  let busy = $state(false);
  let anchor = $state<HTMLButtonElement>();
  const ready = $derived(a.state === "available" && !!a.preview);
  const loading = $derived(a.state === "downloading" || a.state === "uploading");

  async function click() {
    if (ready) return void (open = !open);
    try {
      await core.backend.downloadAttachment({ attachmentId: a.id });
    } catch (e) {
      ui.toast("error", errorText(e));
    }
  }

  async function keep() {
    busy = true;
    try {
      await core.backend.keepSticker({ attachmentId: a.id, name });
      await myStickers.load();
      ui.toast("success", "Ajouté à tes autocollants.");
      open = false;
    } catch (e) {
      ui.toast("error", errorText(e));
    } finally {
      busy = false;
    }
  }
</script>

<button type="button" class="sticker" bind:this={anchor} aria-label={ready ? `Autocollant ${name}` : `Autocollant ${name} : le télécharger`} aria-expanded={ready ? open : undefined} onclick={click}>
  {#if ready}
    <StickerImage src={a.preview!.url} size={160} arrived={Date.now() - createdAt < 10_000} />
  {:else}
    <span class="wait">
      {#if loading}<Spinner />{:else if a.state === "failed"}<Download size={24} />{:else}<Clock size={24} />{/if}
      <span class="ellipsis">{name}</span>
    </span>
  {/if}
</button>

{#if open}
  <Popout {anchor} side="right" align="end" label="Autocollant {name}" onclose={() => (open = false)}>
    <div class="card">
      <strong>{name}</strong>
      {#if !persona}<Button size="sm" variant="secondary" loading={busy} onclick={keep}>Ajouter à mes autocollants</Button>{/if}
    </div>
  </Popout>
{/if}

<style>
  .sticker {
    display: block;
    width: 160px;
    height: 160px;
    margin-top: 4px;
    border-radius: var(--r-8);
  }
  .wait {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 8px;
    width: 160px;
    height: 160px;
    padding: 0 8px;
    border-radius: var(--r-8);
    background: var(--bg-card);
    color: var(--text-muted);
    font-size: var(--fs-12);
  }
  .wait .ellipsis {
    max-width: 100%;
  }
  .card {
    display: flex;
    flex-direction: column;
    gap: 12px;
    min-width: 220px;
    padding: 16px;
    border-radius: var(--r-8);
    background: var(--bg-elevated);
    border: 1px solid var(--line-menu);
    box-shadow: var(--shadow-high);
    color: var(--text-strong);
    overflow-wrap: anywhere;
  }
</style>
