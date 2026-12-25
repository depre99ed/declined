<!-- Chaque réglage enregistré : valeur, valeur d'origine, changement direct. -->
<script lang="ts">
  import { vp } from "../../state/viewport.svelte";
  import type { Settings } from "../../api/types";
  import { core } from "../../state/core.svelte";
  import { copyText } from "../../util/clipboard";
  import { tooltip } from "../../actions/tooltip";
  import { RotateCcw } from "../../icons";
  import Button from "../ui/Button.svelte";
  import TextInput from "../ui/TextInput.svelte";
  import Toggle from "../ui/Toggle.svelte";
  import { isPhone } from "../../util/platform";
  import { DESKTOP_ONLY, EXPLAIN, EXPLAIN_PHONE, READ_ONLY } from "./allSettings";

  type Key = keyof Settings;
  const ALL = (Object.keys(EXPLAIN) as Key[]).sort((a, b) => a.localeCompare(b));
  const s = $derived(core.settings!);
  let base = $state.raw<Settings | null>(null);
  let query = $state("");
  let changed = $state(false);
  $effect(() => {
    core.backend.getDefaultSettings().then(
      (d) => (base = d),
      () => {},
    );
  });
  const same = (k: Key) => !base || JSON.stringify(s[k]) === JSON.stringify(base[k]);
  const norm = (t: string) =>
    t
      .toLowerCase()
      .normalize("NFD")
      .replace(/[\u0300-\u036f]/g, "");
  const explain = (k: Key) => (vp.mobile && EXPLAIN_PHONE[k]) || EXPLAIN[k];
  const keys = $derived(ALL.filter((k) => !((vp.mobile || isPhone) && DESKTOP_ONLY.has(k)) && norm(k + " " + explain(k)).includes(norm(query.trim())) && (!changed || (!same(k) && !READ_ONLY.has(k)))));
  const count = (n: number) => `${n} élément${n > 1 ? "s" : ""}`;
  const show = (v: unknown) => (Array.isArray(v) ? count(v.length) : v && typeof v === "object" ? count(Object.keys(v).length) : v === null || v === "" ? "vide" : v === true ? "oui" : v === false ? "non" : String(v));
  const set = (k: Key, v: unknown) => core.setSettings({ [k]: v } as Partial<Settings>);
  /** Le cœur vérifie et corrige : la valeur affichée ensuite est celle qu'il a gardée. */
  function save(k: Key, text: string) {
    const now = s[k];
    const t = text.trim();
    const number = typeof now === "number" || typeof base?.[k] === "number" || (now === null && /^\d+$/.test(t));
    const v = !t && (now === null || base?.[k] === null) ? null : number ? Number(t.replace(",", ".")) : t;
    if (typeof v === "number" && !Number.isFinite(v)) return;
    if (v !== now) void set(k, v);
  }
</script>

<div class="top">
  <div class="q"><TextInput bind:value={query} placeholder="Chercher un réglage" aria-label="Chercher un réglage" /></div>
  <div class="only"><Toggle label="Seulement ceux que j'ai changés" checked={changed} onchange={(v) => (changed = v)} /><span>Seulement ceux que j'ai changés</span></div>
</div>
<ul>
  {#each keys as k (k)}
    {@const v = k === "hideTor" ? core.hidesTor : s[k]}
    {@const back = !same(k) && !!base && !READ_ONLY.has(k)}
    <li>
      <div>
        <code class="selectable">{k}</code>
        <p>{explain(k)}{back ? ` D'origine : ${show(base![k])}.` : ""}</p>
      </div>
      {#if back}
        <button type="button" class="ic" aria-label="Remettre {k} à sa valeur d'origine" use:tooltip={"Remettre la valeur d'origine"} onclick={() => set(k, base![k])}><RotateCcw size={18} /></button>
      {:else}<span></span>{/if}
      <div class="v">
        {#if READ_ONLY.has(k) || (typeof v === "object" && v !== null)}
          <span class="ro">{show(v)}</span>
        {:else if typeof v === "boolean"}
          <Toggle label={k} checked={v} onchange={(x) => set(k, x)} />
        {:else}
          {#key v}<input aria-label={k} value={v ?? ""} placeholder="vide" spellcheck="false" onblur={(e) => save(k, e.currentTarget.value)} onkeydown={(e) => e.key === "Enter" && e.currentTarget.blur()} />{/key}
        {/if}
      </div>
    </li>
  {:else}
    <li class="none">Aucun réglage ne correspond.</li>
  {/each}
</ul>
<Button variant="secondary" onclick={() => copyText(JSON.stringify(Object.fromEntries(ALL.filter((k) => !READ_ONLY.has(k) && k !== "callVolumes").map((k) => [k, s[k]])), null, 2))}>Copier mes réglages en JSON</Button>

<style>
  .top {
    display: flex;
    align-items: center;
    gap: 24px;
    margin-bottom: 8px;
  }
  .q {
    flex: 1;
  }
  .only {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: var(--fs-14);
  }
  ul {
    margin-bottom: 24px;
  }
  li {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 32px 180px;
    align-items: center;
    gap: 12px;
    min-height: 56px;
    padding: 8px 0;
    border-bottom: 1px solid var(--line-soft);
  }
  code {
    font-family: var(--font-mono, monospace);
    font-size: var(--fs-14);
    color: var(--text-strong);
    overflow-wrap: anywhere;
  }
  p {
    font-size: var(--fs-14);
    line-height: calc(18px * var(--font-scale));
    color: var(--interactive-normal);
  }
  .v {
    display: flex;
    justify-content: flex-end;
    min-width: 0;
  }
  .ro {
    font-size: var(--fs-14);
    color: var(--interactive-normal);
  }
  input {
    width: 100%;
    height: 36px;
    padding: 0 10px;
    border: 1px solid var(--line-field);
    border-radius: var(--r-8);
    background: var(--bg-input-alt);
    color: var(--text-normal);
    font-size: var(--fs-14);
  }
  .ic {
    width: 32px;
    height: 32px;
    display: flex;
    align-items: center;
    justify-content: center;
    border-radius: var(--r-8);
    color: var(--interactive-normal);
  }
  .ic:hover {
    color: var(--interactive-hover);
    background: var(--bg-nav-hover);
  }
  .none {
    display: block;
    font-size: var(--fs-14);
    color: var(--interactive-normal);
  }
</style>
