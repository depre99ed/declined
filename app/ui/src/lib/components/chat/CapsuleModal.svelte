<!-- Capsule temporelle : un texte et des fichiers qui ne partiront qu'à la date choisie. -->
<script lang="ts">
  import { onDestroy } from "svelte";
  import { core, errorText } from "../../state/core.svelte";
  import { ui } from "../../state/ui.svelte";
  import { describePath, releaseFile, type LocalFile } from "../../util/files";
  import { fileSize } from "../../util/format";
  import { tooltip } from "../../actions/tooltip";
  import { Paperclip, FileIcon, Trash2 } from "../../icons";
  import Modal from "../ui/Modal.svelte";
  import Button from "../ui/Button.svelte";
  import TextArea from "../ui/TextArea.svelte";

  let { channelId, onclose }: { channelId: string; onclose: () => void } = $props();
  const MAX_FILES = 10;
  const MIN_MS = 5 * 60_000;

  const pad = (n: number) => String(n).padStart(2, "0");
  /** Valeur d'un champ « datetime-local » : heure du PC, à la minute. */
  const local = (t: number) => {
    const d = new Date(t);
    return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}T${pad(d.getHours())}:${pad(d.getMinutes())}`;
  };
  const later = (ms: number) => Math.ceil((Date.now() + ms) / 60_000) * 60_000;
  const inFiveYears = () => {
    const d = new Date();
    d.setFullYear(d.getFullYear() + 5);
    return d.getTime();
  };

  let content = $state("");
  let files = $state.raw<LocalFile[]>([]);
  let date = $state(local(later(24 * 3_600_000)));
  let busy = $state(false);
  let sent = false;

  const opensAt = $derived(new Date(date).getTime());
  const tooSoon = $derived(!(opensAt >= core.now + MIN_MS - 30_000));
  const tooLate = $derived(opensAt > inFiveYears());
  const problem = $derived(!date ? "Choisis une date." : tooSoon ? "Choisis une date au moins 5 minutes plus tard." : tooLate ? "5 ans au plus." : "");
  const ready = $derived(!problem && (!!content.trim() || files.length > 0));

  async function pick() {
    const paths = await core.backend.pickFiles({ multiple: true });
    if (!paths.length) return;
    const added = paths.map(describePath);
    if (files.length + added.length > MAX_FILES) ui.toast("warning", "Dix fichiers au maximum.");
    files = [...files, ...added].slice(0, MAX_FILES);
    // La taille d'un fichier choisi dans Windows n'arrive qu'un instant plus tard.
    void Promise.all(added.map((f) => f.ready ?? f)).then(() => (files = files.map((f) => describePath(f.path))));
  }
  function remove(f: LocalFile) {
    files = files.filter((x) => x !== f);
    releaseFile(f.path);
  }
  onDestroy(() => {
    if (!sent) files.forEach((f) => releaseFile(f.path));
  });

  async function go(e: SubmitEvent) {
    e.preventDefault();
    if (!ready || busy) return;
    busy = true;
    const dateLabel = `${new Date(opensAt).toLocaleDateString("fr-FR", { day: "numeric", month: "long", year: "numeric" })} à ${new Date(opensAt).toLocaleTimeString("fr-FR", { hour: "2-digit", minute: "2-digit" })}`;
    try {
      const m = await core.backend.createCapsule({ channelId, content: content.trim(), filePaths: files.map((f) => f.path), opensAt, dateLabel });
      sent = true;
      void core.sent(m);
      onclose();
    } catch (err) {
      ui.toast("error", errorText(err));
    } finally {
      busy = false;
    }
  }
</script>

<Modal title="Capsule temporelle" subtitle="Rien de son contenu ne part avant la date. S'ouvrira à cette date, dès que ton appli est allumée." size="cc" {onclose}>
  <form id="capsule-form" onsubmit={go}>
    <TextArea label="Message" bind:value={content} maxlength={4000} rows={4} placeholder="Ce qui sera lu à l'ouverture" />
    <div class="group">
      <span class="label">Pièces jointes</span>
      {#each files as f (f.path)}
        <div class="file">
          <FileIcon size={16} />
          <span class="ellipsis">{f.name}</span>
          <span class="size">{f.size ? fileSize(f.size) : ""}</span>
          <button type="button" class="rm" aria-label="Retirer {f.name}" use:tooltip={"Retirer"} onclick={() => remove(f)}><Trash2 size={16} /></button>
        </div>
      {/each}
      <div><Button variant="secondary" size="sm" disabled={files.length >= MAX_FILES || busy} onclick={pick}><Paperclip size={16} /> Ajouter des fichiers</Button></div>
    </div>
    <div class="group">
      <label class="label" for="capsule-date">Date d'ouverture</label>
      <input id="capsule-date" type="datetime-local" bind:value={date} min={local(core.now + MIN_MS)} max={local(inFiveYears())} />
      {#if problem}<p class="err" role="alert">{problem}</p>{/if}
    </div>
  </form>
  {#snippet footer()}
    <Button variant="secondary" onclick={onclose}>Annuler</Button>
    <Button type="submit" form="capsule-form" loading={busy} disabled={!ready}>Sceller la capsule</Button>
  {/snippet}
</Modal>

<style>
  form {
    display: flex;
    flex-direction: column;
    gap: 24px;
  }
  .group {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .label {
    font-size: var(--fs-14);
    font-weight: 500;
    color: var(--text-normal);
  }
  .file {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
    font-size: var(--fs-14);
  }
  .size {
    flex: none;
    margin-left: auto;
    color: var(--text-muted);
  }
  .rm {
    flex: none;
    width: 32px;
    height: 32px;
    display: flex;
    align-items: center;
    justify-content: center;
    border-radius: var(--r-8);
    color: var(--interactive-normal);
  }
  .rm:hover {
    color: var(--danger-text);
    background: var(--bg-nav-hover);
  }
  input {
    height: 40px;
    padding: 0 12px;
    border: 1px solid var(--line-input);
    border-radius: var(--r-8);
    background: var(--bg-input);
    color: var(--text-normal);
    color-scheme: dark;
    font: inherit;
    font-size: var(--fs-14);
  }
  :global([data-theme="light"]) input {
    color-scheme: light;
  }
  .err {
    font-size: var(--fs-14);
    color: var(--danger-text);
  }
</style>
