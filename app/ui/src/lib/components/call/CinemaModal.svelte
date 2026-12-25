<!-- Choisir le film : une vidéo du PC (essayée ici avant l'envoi) ou une vidéo déjà dans la conversation. -->
<script lang="ts">
  import { vp } from "../../state/viewport.svelte";
  import { onMount } from "svelte";
  import type * as T from "../../api/types";
  import { core, errorText } from "../../state/core.svelte";
  import { ui } from "../../state/ui.svelte";
  import { call } from "../../call/call.svelte";
  import { knownFormat, playable, UNREADABLE } from "../../call/cinema.svelte";
  import { fileSize } from "../../util/format";
  import { Clapperboard } from "../../icons";
  import Modal from "../ui/Modal.svelte";
  import Button from "../ui/Button.svelte";
  import Spinner from "../ui/Spinner.svelte";
  import Notice from "../ui/Notice.svelte";

  let { onclose }: { onclose: () => void } = $props();
  const channel = call.channelId!;
  let found = $state<{ message: T.Id; file: T.Attachment }[] | null>(null);
  let busy = $state("");
  let error = $state("");

  onMount(async () => {
    try {
      const page = await core.backend.listMessages({ channelId: channel, limit: 100 });
      found = page.messages
        .flatMap((m) => m.attachments.filter((a) => a.mime.startsWith("video/")).map((file) => ({ message: m.id, file })))
        .reverse();
    } catch {
      found = [];
    }
  });

  async function start(messageId: T.Id, attachmentId: T.Id) {
    await core.backend.filmOpen({ messageId, attachmentId });
    onclose();
  }

  async function fromPc() {
    error = "";
    try {
      const [path] = await core.backend.pickFiles({ multiple: false });
      if (!path) return;
      busy = "Essai de lecture…";
      const url = await core.backend.previewVideo({ path });
      if (!url || !(await playable(url))) {
        error = UNREADABLE;
        return;
      }
      busy = "Envoi dans la conversation…";
      const m = await core.send(channel, "", { filePaths: [path] });
      const file = m?.attachments[0];
      if (!m || !file) return; // l'envoi a déjà dit pourquoi
      await start(m.id, file.id);
    } catch (e) {
      error = errorText(e);
    } finally {
      busy = "";
    }
  }

  async function existing(message: T.Id, file: T.Attachment) {
    error = "";
    busy = "Essai de lecture…";
    try {
      // Pas encore téléchargée chez moi : rien à essayer, le cœur refuse ce qui n'est pas une vidéo.
      if (!knownFormat(file.mime) || (file.state === "available" && !(file.preview && (await playable(file.preview.url))))) {
        error = UNREADABLE;
        return;
      }
      await start(message, file.id);
    } catch (e) {
      ui.toast("error", errorText(e));
    } finally {
      busy = "";
    }
  }
</script>

<Modal title="Cinéma" subtitle="Tout le monde dans l'appel lit la même vidéo, au même moment." size="md" {onclose}>
  <div class="content">
    <div><Button onclick={fromPc} disabled={!!busy}>{vp.mobile ? "Choisir une vidéo sur mon téléphone" : "Choisir une vidéo sur mon PC"}</Button></div>
    {#if error}<Notice tone="warning">{error}</Notice>{/if}
    {#if busy}<p class="busy" role="status"><Spinner /> {busy}</p>{/if}
    <h3>Déjà dans la conversation</h3>
    {#if found === null}
      <Spinner />
    {:else if !found.length}
      <p class="none">Aucune vidéo pour l'instant.</p>
    {:else}
      <ul>
        {#each found as v (v.message + v.file.id)}
          <li>
            <button type="button" disabled={!!busy} onclick={() => existing(v.message, v.file)}>
              <Clapperboard size={20} />
              <span class="ellipsis">{v.file.name}</span>
              <span class="size tabular">{fileSize(v.file.size)}</span>
            </button>
          </li>
        {/each}
      </ul>
    {/if}
  </div>
</Modal>

<style>
  .content {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  h3 {
    margin-top: 8px;
    font-size: var(--fs-14);
    font-weight: 500;
    color: var(--text-muted);
  }
  .busy,
  .none {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: var(--fs-14);
    color: var(--interactive-normal);
  }
  ul {
    margin: 0;
    padding: 0;
    list-style: none;
    max-height: 280px;
    overflow: auto;
  }
  li button {
    width: 100%;
    display: flex;
    align-items: center;
    gap: 10px;
    height: 40px;
    padding: 0 8px;
    border-radius: var(--r-8);
    color: var(--text-normal);
    text-align: left;
  }
  li button:hover:not(:disabled) {
    background: var(--bg-hover);
  }
  .size {
    margin-left: auto;
    flex: none;
    font-size: var(--fs-12);
    color: var(--text-muted);
  }
</style>
