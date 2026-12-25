<!-- « Supprimer le message » avec aperçu (Maj+clic supprime sans confirmation, comme Discord). -->
<script lang="ts">
  import { vp } from "../../state/viewport.svelte";
  import { styleOf } from "../../decor/style.svelte";
  import type { Message } from "../../api/types";
  import { core, errorText } from "../../state/core.svelte";
  import { ui } from "../../state/ui.svelte";
  import { messageTimestamp } from "../../util/format";
  import Modal from "../ui/Modal.svelte";
  import Button from "../ui/Button.svelte";
  import Avatar from "../ui/Avatar.svelte";
  import Markdown from "./Markdown.svelte";

  let { message, onclose }: { message: Message; onclose: () => void } = $props();
  let busy = $state(false);

  async function go() {
    busy = true;
    try {
      await core.backend.deleteMessage({ channelId: message.channelId, messageId: message.id });
      onclose();
    } catch (e) {
      ui.toast("error", errorText(e));
    } finally {
      busy = false;
    }
  }
</script>

<Modal title="Supprimer le message" subtitle="Es-tu sûr(e) de vouloir supprimer ce message ? Il sera effacé chez tout le monde." {onclose}>
  <div class="preview">
    <Avatar src={core.avatarUrl(message.authorId)} decor={styleOf(message.authorId)} size={40} />
    <div class="c">
      <div class="h"><strong>{core.displayName(message.authorId)}</strong> <span>{messageTimestamp(message.createdAt)}</span></div>
      <Markdown content={message.content || (message.attachments.length ? `${message.attachments.length} pièce(s) jointe(s)` : "")} />
    </div>
  </div>
  {#if !vp.mobile}<p class="tip"><strong>Astuce :</strong> maintiens Maj en cliquant sur « Supprimer le message » pour ignorer cette confirmation.</p>{/if}
  {#snippet footer()}
    <Button variant="secondary" onclick={onclose}>Annuler</Button>
    <Button variant="danger" loading={busy} onclick={go} data-autofocus>Supprimer</Button>
  {/snippet}
</Modal>

<style>
  .preview {
    display: flex;
    gap: 12px;
    padding: 12px;
    border-radius: var(--r-8);
    border: 1px solid var(--line-menu);
    box-shadow: var(--shadow-pop);
    max-height: 260px;
    overflow: hidden;
  }
  .c {
    min-width: 0;
  }
  .h {
    font-size: var(--fs-16);
    color: var(--text-strong);
  }
  .h strong {
    font-weight: 600;
  }
  .h span {
    font-size: var(--fs-12);
    color: var(--text-faint);
  }
  .tip {
    margin-top: 16px;
    font-size: var(--fs-12);
    color: var(--status-online);
  }
  .tip strong {
    font-weight: 700;
  }
</style>
