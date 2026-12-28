<!-- Formulaire ouvert par un bot. Ses réponses ne vont qu'à lui. -->
<script lang="ts">
  import type { BotForm, Id, RichPart, RichSelect } from "../../api/types";
  import { bots } from "../../state/bots.svelte";
  import { core } from "../../state/core.svelte";
  import { describePath, releaseFile } from "../../util/files";
  import Button from "../ui/Button.svelte";
  import Checkbox from "../ui/Checkbox.svelte";
  import Modal from "../ui/Modal.svelte";
  import Notice from "../ui/Notice.svelte";
  import Radio from "../ui/Radio.svelte";
  import Markdown from "../chat/Markdown.svelte";
  import PickButton from "./PickButton.svelte";
  import { picks, type Pick } from "./picks";

  let { channelId, botId, formId, form, onclose }: { channelId: Id; botId: Id; formId: Id; form: BotForm; onclose: () => void } = $props();
  const serverId = $derived(core.servers.find((s) => s.channels.some((c) => c.id === channelId))?.id ?? core.servers.find((s) => s.channels.some((c) => c.id === core.threads[channelId]?.parentChannelId))?.id ?? null);
  let values = $state<Record<string, any>>({});
  let paths = $state<Record<string, string[]>>({});
  let busy = $state(false);
  let error = $state("");
  const isSelect = (p: RichPart): p is RichSelect => /^(select|.+Select)$/.test(p.type);

  // svelte-ignore state_referenced_locally
  for (const c of form.components) {
    if (c.type !== "label") continue;
    const f = c.component;
    if (f.type === "input") values[f.id] = f.value ?? "";
    else if (f.type === "checkbox") values[f.id] = f.checked;
    else if (f.type === "color") values[f.id] = f.value ?? "#3b6ef5";
    else if (f.type === "checkboxes") values[f.id] = f.options.filter((o) => o.default).map((o) => o.value);
    else if (f.type === "radio") values[f.id] = f.options.find((o) => o.default)?.value ?? null;
    else if (isSelect(f)) values[f.id] = f.values ?? (f.options ?? []).filter((o) => o.default).map((o) => o.value);
  }
  const items = (s: RichSelect): Pick[] =>
    s.type === "select" ? (s.options ?? []).map((o) => ({ value: o.value, label: o.label, sub: o.description, emoji: o.emoji })) : picks(s.type === "userSelect" ? "user" : s.type === "roleSelect" ? "role" : s.type === "channelSelect" ? "channel" : "mentionable", serverId, core.dm(channelId));
  const missing = $derived(
    form.components.some((c) => {
      if (c.type !== "label") return false;
      const f = c.component;
      if (f.type === "input") return (f.required && !values[f.id].trim()) || (values[f.id].trim() && [...values[f.id]].length < f.min);
      if (f.type === "radio") return f.required && !values[f.id];
      if (f.type === "checkboxes") return values[f.id].length < f.min || values[f.id].length > f.max;
      if (f.type === "upload") return f.required && !paths[f.id]?.length;
      return isSelect(f) && values[f.id].length < f.min;
    }),
  );
  async function choose(id: string, max: number) {
    const l = await core.backend.pickFiles({ multiple: max > 1 });
    if (l.length) paths[id] = l.slice(0, max);
  }
  async function send(e: SubmitEvent) {
    e.preventDefault();
    if (missing || busy) return;
    busy = true;
    error = "";
    const files: string[] = [];
    const uploads = Object.fromEntries(Object.entries(paths).map(([id, l]) => [id, l.map((p) => `$${files.push(p) - 1}`)]));
    const a = await bots.ask(channelId, botId, { kind: "form", form: formId, values: { ...$state.snapshot(values), ...uploads } }, { files, quiet: false });
    files.forEach(releaseFile);
    busy = false;
    if (a.type === "error") error = a.message;
    else onclose();
  }
</script>

<Modal title={form.title} subtitle="Demandé par {core.displayName(botId, serverId)}, un bot." size="cc" {onclose}>
  <form id="bot-form" onsubmit={send}>
    {#each form.components as c, i (i)}
      {#if c.type === "text"}
        <Markdown content={c.content} {serverId} />
      {:else if c.type === "label"}
        {@const f = c.component}
        <div class="f">
          <span class="l">{c.label}</span>
          {#if c.description}<span class="d">{c.description}</span>{/if}
          {#if f.type === "input" && f.multiline}
            <textarea rows="4" bind:value={values[f.id]} maxlength={f.max} placeholder={f.placeholder} aria-label={c.label}></textarea>
          {:else if f.type === "input"}
            <input bind:value={values[f.id]} maxlength={f.max} placeholder={f.placeholder} aria-label={c.label} />
          {:else if f.type === "radio"}
            {#each f.options as o (o.value)}<Radio bind:group={values[f.id]} value={o.value} name={f.id}>{o.label}</Radio>{/each}
          {:else if f.type === "checkboxes"}
            {#each f.options as o (o.value)}<Checkbox checked={values[f.id].includes(o.value)} onchange={(on) => (values[f.id] = on ? [...values[f.id], o.value] : values[f.id].filter((v: string) => v !== o.value))}>{o.label}</Checkbox>{/each}
          {:else if f.type === "checkbox"}
            <Checkbox bind:checked={values[f.id]}>Oui</Checkbox>
          {:else if f.type === "color"}
            <input type="color" bind:value={values[f.id]} aria-label={c.label} />
          {:else if f.type === "upload"}
            <Button variant="secondary" onclick={() => choose(f.id, f.max)}>{paths[f.id]?.length ? paths[f.id].map((p) => describePath(p).name).join(", ") : "Choisir un fichier"}</Button>
          {:else if isSelect(f)}
            <PickButton label={c.label} placeholder={f.placeholder ?? "Choisis"} items={items(f)} bind:value={values[f.id]} min={f.min} max={f.max} />
          {/if}
        </div>
      {/if}
    {/each}
    <Notice>N'écris jamais ton mot de passe ici : un bot n'en a pas besoin.</Notice>
    {#if error}<p class="err" role="alert">{error}</p>{/if}
  </form>
  {#snippet footer()}
    <Button variant="secondary" onclick={onclose}>Annuler</Button>
    <Button type="submit" form="bot-form" loading={busy} disabled={missing}>Envoyer</Button>
  {/snippet}
</Modal>

<style>
  form {
    display: flex;
    flex-direction: column;
    gap: 20px;
  }
  .f {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 8px;
  }
  .l {
    font-size: var(--fs-16);
    font-weight: 500;
  }
  .d {
    font-size: var(--fs-14);
    color: var(--text-muted);
  }
  input:not([type="color"]),
  textarea {
    width: 100%;
    padding: 10px 12px;
    border: 1px solid var(--line-input);
    border-radius: var(--r-8);
    background: var(--bg-input);
    font: inherit;
    font-size: var(--fs-16);
    color: var(--text-normal);
    resize: vertical;
  }
  input:focus,
  textarea:focus {
    border-color: var(--accent);
    outline: none;
  }
  input[type="color"] {
    width: 64px;
    height: 40px;
  }
  .err {
    font-size: var(--fs-14);
    color: var(--danger-text);
  }
</style>
