<!--
  Contenu d'un message à lecture unique. Un clic à côté ou Échap ne ferment pas la fenêtre :
  le contenu disparaît pour de bon à la fermeture, elle doit donc être voulue.
-->
<script lang="ts">
  import { vp } from "../../state/viewport.svelte";
  import { untrack } from "svelte";
  import type { Attachment, Message } from "../../api/types";
  import { core, errorText } from "../../state/core.svelte";
  import Modal from "../ui/Modal.svelte";
  import Button from "../ui/Button.svelte";
  import Notice from "../ui/Notice.svelte";
  import Spinner from "../ui/Spinner.svelte";
  import EmptyState from "../ui/EmptyState.svelte";
  import Markdown from "../chat/Markdown.svelte";
  import Attachments from "../chat/Attachments.svelte";
  import VoiceMessage from "../chat/VoiceMessage.svelte";

  let { channelId, messageId, authorId, serverId = null, onclose }: { channelId: string; messageId: string; authorId: string; serverId?: string | null; onclose: () => void } = $props();
  let message = $state.raw<Message | null>(null);
  let error = $state<string | null>(null);

  const is = (a: Attachment, kind: string) => !!a.preview && a.mime.startsWith(kind + "/");
  const others = $derived(message?.attachments.filter((a) => !is(a, "image") && !is(a, "video") && !is(a, "audio")) ?? []);

  $effect(() =>
    untrack(() => {
      const at = { channelId, messageId };
      const opening = core.backend.openOnce(at).then(
        (m) => {
          message = m;
          return true;
        },
        (e) => {
          error = errorText(e);
          return false;
        },
      );
      // Fermée par le bouton, ou d'office au verrouillage : le cœur efface dans les deux cas.
      return () => void opening.then((ok) => (ok ? core.backend.closeOnce(at) : undefined)).catch(() => {});
    }),
  );
</script>

<Modal title="Message à lecture unique" subtitle="De {core.displayName(authorId, serverId)}" size="md" dismissable={!!error} {onclose}>
  {#if error}
    <EmptyState tone="error" title="Impossible d'ouvrir ce message" text={error} />
  {:else if !message}
    <div class="center"><Spinner /></div>
  {:else}
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div class="content" oncontextmenu={(e) => e.preventDefault()}>
      {#if message.content}<Markdown content={message.content} {serverId} />{/if}
      {#each message.attachments as a (a.id)}
        {#if is(a, "image")}
          <img src={a.preview!.url} alt={a.name} draggable="false" />
        {:else if is(a, "video")}
          <!-- svelte-ignore a11y_media_has_caption -->
          <video src={a.preview!.url} controls controlslist="nodownload" disablepictureinpicture></video>
        {:else if a.voice}
          <div class="vocal"><VoiceMessage attachment={a} /></div>
        {:else if is(a, "audio")}
          <audio src={a.preview!.url} controls controlslist="nodownload" aria-label="Message vocal"></audio>
        {/if}
      {/each}
      {#if others.length}<Attachments attachments={others} />{/if}
    </div>
    <Notice tone="warning">{vp.mobile ? "Il disparaît quand tu le fermes." : "Il disparaît quand tu fermes cette fenêtre."} Tu ne pourras pas le rouvrir.</Notice>
  {/if}
  {#snippet footer()}
    <Button size="lg" variant={error ? "secondary" : "primary"} disabled={!message && !error} onclick={onclose}>{error ? "Fermer" : "Fermer et effacer"}</Button>
  {/snippet}
</Modal>

<style>
  .center {
    display: flex;
    justify-content: center;
    padding: 48px 0;
  }
  .content {
    display: flex;
    flex-direction: column;
    gap: 12px;
    margin-bottom: 16px;
    font-size: var(--fs-16);
    overflow-wrap: anywhere;
  }
  img,
  video {
    max-width: 100%;
    max-height: min(420px, 50vh);
    margin: 0 auto;
    border-radius: var(--r-8);
    object-fit: contain;
  }
  .vocal {
    display: flex;
    justify-content: center;
  }
  audio {
    color-scheme: dark;
    width: 100%;
  }
</style>
