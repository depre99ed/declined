<!-- Une commande choisie : ses options, juste au-dessus de la zone de saisie. Entrée l'envoie, Échap l'abandonne. -->
<script lang="ts">
  import { onMount } from "svelte";
  import type { BotOption, DmChannel, Id } from "../../api/types";
  import { bots, type Offer } from "../../state/bots.svelte";
  import { core } from "../../state/core.svelte";
  import { describePath, releaseFile } from "../../util/files";
  import { Paperclip, X } from "../../icons";
  import Avatar from "../ui/Avatar.svelte";
  import Button from "../ui/Button.svelte";
  import PickButton from "./PickButton.svelte";
  import { picks } from "./picks";

  let { offer, channelId, serverId, dm, onclose }: { offer: Offer; channelId: Id; serverId: Id | null; dm?: DmChannel; onclose: () => void } = $props();
  type Value = string | number | boolean | null;
  let values = $state<Record<string, Value>>({});
  let paths = $state<Record<string, string>>({});
  /** Options facultatives ouvertes. */
  let added = $state<string[]>([]);
  let suggestions = $state<{ name: string; list: { name: string; value: string | number }[] } | null>(null);
  let tried = $state(false);
  let root = $state<HTMLFormElement>();
  const shown = $derived(offer.options.filter((o) => o.required || added.includes(o.name)));
  const rest = $derived(offer.options.filter((o) => !shown.includes(o)));
  const numeric = (o: BotOption) => o.type === "integer" || o.type === "number";
  const pickable = (o: BotOption) => (o.type === "user" || o.type === "role" || o.type === "channel" || o.type === "mentionable" ? o.type : null);

  onMount(() => root?.querySelector<HTMLElement>("input, button.sel, button[type=submit]")?.focus());

  /** Ce qui ne va pas, dit avant d'envoyer. Le bot revérifie tout. */
  function problem(o: BotOption): string | null {
    const v = values[o.name];
    if (o.type === "attachment") {
      if (!paths[o.name]) return o.required ? "Joins un fichier." : null;
      const { name, mime } = describePath(paths[o.name]);
      const fits = (t: string) => (t.startsWith(".") ? name.toLowerCase().endsWith(t.toLowerCase()) : mime.startsWith(t + "/") || mime === "application/octet-stream"); // type inconnu ici : le bot tranchera
      return o.fileTypes?.length && !o.fileTypes.some(fits) ? `Il faut : ${o.fileTypes.map((t) => ({ image: "une image", video: "une vidéo", audio: "un son" })[t] ?? t).join(", ")}.` : null;
    }
    if (v == null || v === "") return o.required ? "À remplir." : null;
    if (numeric(o)) {
      const n = Number(v);
      if (!Number.isFinite(n) || (o.type === "integer" && !Number.isInteger(n))) return o.type === "integer" ? "Un nombre entier." : "Un nombre.";
      if (o.min != null && n < o.min) return `Au moins ${o.min}.`;
      if (o.max != null && n > o.max) return `Au plus ${o.max}.`;
    }
    if (o.type === "string" && !o.choices?.length) {
      const n = [...String(v)].length;
      if (o.minLength && n < o.minLength) return `Au moins ${o.minLength} caractères.`;
      if (n > (o.maxLength ?? 6000)) return `Au plus ${o.maxLength ?? 6000} caractères.`;
    }
    return null;
  }
  const typed = (o: BotOption, v: Value): Value => (v === "" || v == null ? null : numeric(o) ? Number(v) : v);
  const filled = () => Object.fromEntries(shown.map((o) => [o.name, typed(o, values[o.name] ?? null)] as const).filter(([, v]) => v !== null));

  // Suggestions du bot : une demande à la fois, après une courte pause dans la frappe.
  let timer: ReturnType<typeof setTimeout> | undefined;
  function ask(o: BotOption) {
    clearTimeout(timer);
    if (!o.autocomplete) return;
    timer = setTimeout(async () => {
      const a = await bots.ask(channelId, offer.bot.userId, { kind: "autocomplete", commandKind: "slash", name: offer.command.name, path: offer.path, options: { ...filled(), [o.name]: String(values[o.name] ?? "") }, focused: o.name }, { quiet: true });
      if (a.type === "choices") suggestions = { name: o.name, list: a.choices };
    }, 250);
  }
  async function attach(o: BotOption) {
    const [p] = await core.backend.pickFiles({ multiple: false });
    if (p) paths[o.name] = p;
  }
  function add(o: BotOption) {
    added = [...added, o.name];
    requestAnimationFrame(() => root?.querySelector<HTMLElement>(`[data-opt="${CSS.escape(o.name)}"] :is(input, button)`)?.focus());
  }
  function send(e: SubmitEvent) {
    e.preventDefault();
    tried = true;
    if (shown.some(problem)) return;
    const files: string[] = [];
    const options: Record<string, unknown> = filled();
    for (const o of shown) if (o.type === "attachment" && paths[o.name]) options[o.name] = `$${files.push(paths[o.name]) - 1}`;
    void bots.ask(channelId, offer.bot.userId, { kind: "command", commandKind: "slash", name: offer.command.name, path: offer.path, options }, { label: "/" + offer.label, files }).then(() => files.forEach(releaseFile));
    onclose();
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<form class="bar" bind:this={root} onsubmit={send} onkeydown={(e) => e.key === "Escape" && (e.stopPropagation(), suggestions ? (suggestions = null) : onclose())}>
  <div class="h">
    <Avatar src={core.avatarUrl(offer.bot.userId, serverId)} size={24} alt="" />
    <p class="ellipsis"><strong>/{offer.label}</strong> {offer.description}</p>
    <button type="button" class="x" aria-label="Abandonner la commande" onclick={onclose}><X size={18} /></button>
  </div>
  {#if shown.length}
    <div class="opts">
      {#each shown as o (o.name)}
        {@const wrong = tried ? problem(o) : null}
        {@const kind = pickable(o)}
        <div class="opt" data-opt={o.name}>
          <span class="l">{o.name}{#if !o.required}<button type="button" class="x" aria-label="Retirer {o.name}" onclick={() => ((added = added.filter((n) => n !== o.name)), delete values[o.name], delete paths[o.name])}><X size={14} /></button>{/if}</span>
          {#if kind}
            <PickButton label={o.name} placeholder={o.description} items={picks(kind, serverId, dm, o.channelKinds)} value={values[o.name] ? [String(values[o.name])] : []} onpick={(v) => (values[o.name] = v[0] ?? null)} />
          {:else if o.choices?.length}
            <PickButton label={o.name} placeholder={o.description} items={o.choices.map((c) => ({ value: String(c.value), label: c.name }))} value={values[o.name] != null ? [String(values[o.name])] : []} onpick={(v) => (values[o.name] = v[0] ?? null)} />
          {:else if o.type === "boolean"}
            <PickButton label={o.name} placeholder={o.description} items={[{ value: "1", label: "Oui" }, { value: "0", label: "Non" }]} value={values[o.name] == null ? [] : [values[o.name] ? "1" : "0"]} onpick={(v) => (values[o.name] = v[0] === "1")} />
          {:else if o.type === "attachment"}
            <button type="button" class="file" onclick={() => attach(o)}><Paperclip size={16} /><span class="ellipsis">{paths[o.name] ? describePath(paths[o.name]).name : o.description}</span></button>
          {:else}
            <input
              value={values[o.name] ?? ""}
              inputmode={o.type === "integer" ? "numeric" : o.type === "number" ? "decimal" : undefined}
              placeholder={o.description}
              aria-label="{o.name} : {o.description}"
              aria-invalid={!!wrong}
              autocomplete="off"
              oninput={(e) => ((values[o.name] = numeric(o) ? e.currentTarget.value.replace(",", ".") : e.currentTarget.value), ask(o))}
              onfocus={() => ask(o)}
              onblur={() => setTimeout(() => suggestions?.name === o.name && (suggestions = null), 150)}
            />
            {#if suggestions?.name === o.name && suggestions.list.length}
              <ul class="sugg scroll-thin">{#each suggestions.list as c (c.value)}<li><button type="button" onmousedown={(e) => e.preventDefault()} onclick={() => ((values[o.name] = c.value), (suggestions = null))}>{c.name}</button></li>{/each}</ul>
            {/if}
          {/if}
          {#if wrong}<span class="err" role="alert">{wrong}</span>{/if}
        </div>
      {/each}
    </div>
  {/if}
  <div class="f">
    <div class="more">{#each rest as o (o.name)}<button type="button" class="chip" title={o.description} onclick={() => add(o)}>+ {o.name}</button>{/each}</div>
    <Button size="sm" type="submit">Envoyer</Button>
  </div>
</form>

<style>
  .bar {
    margin-bottom: 8px;
    padding: 12px;
    border: 1px solid var(--line-input);
    border-radius: var(--r-8);
    background: var(--bg-card);
  }
  .h,
  .f,
  .more {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .h p {
    flex: 1;
    min-width: 0;
    font-size: var(--fs-14);
    color: var(--text-muted);
  }
  .h strong {
    color: var(--text-normal);
  }
  .x {
    display: flex;
    color: var(--interactive-normal);
  }
  .x:hover {
    color: var(--interactive-hover);
  }
  .opts {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(220px, 1fr));
    gap: 12px;
    margin-top: 12px;
  }
  .opt {
    position: relative;
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
  }
  .l {
    display: flex;
    align-items: center;
    gap: 4px;
    font-size: var(--fs-12);
    font-weight: 500;
    color: var(--text-muted);
  }
  input,
  .file {
    width: 100%;
    height: 40px;
    padding: 0 12px;
    border: 1px solid var(--line-input);
    border-radius: var(--r-8);
    background: var(--bg-input);
    font-size: var(--fs-14);
    color: var(--text-normal);
  }
  input:focus {
    border-color: var(--accent);
    outline: none;
  }
  input[aria-invalid="true"] {
    border-color: var(--danger);
  }
  .file {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .err {
    font-size: var(--fs-12);
    color: var(--danger-text);
  }
  .sugg {
    position: absolute;
    z-index: 5;
    bottom: calc(100% - 16px);
    left: 0;
    right: 0;
    max-height: 200px;
    overflow-y: auto;
    padding: 4px;
    border: 1px solid var(--line-input);
    border-radius: var(--r-8);
    background: var(--bg-card);
  }
  .sugg button {
    width: 100%;
    padding: 8px;
    border-radius: var(--r-4);
    font-size: var(--fs-14);
    text-align: left;
    color: var(--text-normal);
  }
  .sugg button:hover {
    background: var(--bg-hover);
  }
  .f {
    justify-content: space-between;
    margin-top: 12px;
  }
  .more {
    flex-wrap: wrap;
  }
  .chip {
    padding: 4px 8px;
    border: 1px solid var(--line-input);
    border-radius: var(--r-8);
    font-size: var(--fs-12);
    color: var(--text-muted);
  }
  .chip:hover {
    color: var(--text-normal);
  }
</style>
