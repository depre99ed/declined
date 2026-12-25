<!-- Un prompt prêt pour chaque genre de décoration : on dit son idée, on copie, on colle dans l'IA de son choix. -->
<script lang="ts">
  import { vp } from "../../state/viewport.svelte";
  import { ui } from "../../state/ui.svelte";
  import { Copy, Check } from "../../icons";
  import { KINDS } from "../../decor/catalog";
  import { copyText } from "../../util/clipboard";
  import Button from "../ui/Button.svelte";
  import TextInput from "../ui/TextInput.svelte";
  import { PROMPTS, buildPrompt } from "./prompts";
  import type { CustomKind } from "./templates";

  let { onimport }: { onimport: (k: CustomKind) => void } = $props();
  const kinds = KINDS.filter((k) => k.kind !== "name_style") as { kind: CustomKind; label: string }[];
  let kind = $state<CustomKind>("avatar_frame");
  let idea = $state("");
  let copied = $state(false);
  let timer: ReturnType<typeof setTimeout>;
  const prompt = $derived(buildPrompt(kind, idea));

  $effect(() => {
    void prompt;
    copied = false;
  });
  async function copy() {
    if (!(await copyText(prompt))) return ui.toast("error", vp.mobile ? "La copie n'a pas marché. Sélectionne le texte et copie-le." : "La copie n'a pas marché. Sélectionne le texte et fais Ctrl+C.");
    copied = true;
    clearTimeout(timer);
    timer = setTimeout(() => (copied = false), 2500);
  }
</script>

<section class="ai" aria-labelledby="ai-t">
  <div>
    <h3 id="ai-t">Créer avec une IA</h3>
    <p>Dis ce que tu veux, copie le prompt et donne-le à l'IA de ton choix (ChatGPT, Gemini…). Importe ensuite l'image ici : le fond et la taille s'ajustent tout seuls.</p>
  </div>
  <div class="kinds" role="group" aria-label="Que veux-tu créer ?">
    {#each kinds as k (k.kind)}<button type="button" class:on={kind === k.kind} aria-pressed={kind === k.kind} onclick={() => (kind = k.kind)}>{k.label}</button>{/each}
  </div>
  <TextInput label="Ton idée" bind:value={idea} maxlength={300} autocomplete="off" placeholder="Par exemple : {PROMPTS[kind].example}" hint={idea.trim() ? undefined : "Laisse vide si tu préfères que l'IA te pose la question."} />
  <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
  <div class="box scroll" tabindex="0" role="region" aria-label="Prompt">{prompt}</div>
  <div class="act">
    <Button onclick={copy}>{#if copied}<Check size={16} strokeWidth={3} /> Copié{:else}<Copy size={16} /> Copier le prompt{/if}</Button>
    <Button variant="secondary" onclick={() => onimport(kind)}>Importer l'image</Button>
    <span class="note">Le prompt ne dit rien de toi, mais l'IA verra ton idée.</span>
  </div>
  <span class="sr-only" role="status">{copied ? "Prompt copié" : ""}</span>
</section>

<style>
  .ai {
    display: flex;
    flex-direction: column;
    gap: 16px;
    margin-top: 32px;
    padding-top: 24px;
    border-top: 1px solid var(--line);
  }
  h3 {
    font-size: var(--fs-14);
    font-weight: 600;
    color: var(--text-strong);
  }
  p,
  .note {
    font-size: var(--fs-14);
    line-height: calc(20px * var(--font-scale));
    color: var(--text-muted);
  }
  p {
    max-width: 640px;
    margin-top: 4px;
  }
  .kinds {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
    margin-left: -12px;
  }
  .kinds button {
    height: 32px;
    padding: 0 12px;
    border-radius: var(--r-8);
    font-size: var(--fs-14);
    font-weight: 500;
    color: var(--interactive-normal);
    transition: background-color var(--t-fast) var(--ease);
  }
  .kinds button:hover {
    background: var(--bg-hover);
    color: var(--interactive-hover);
  }
  .kinds .on {
    background: var(--bg-tab-selected);
    color: var(--interactive-active);
  }
  .box {
    height: 132px;
    padding: 12px;
    overflow-y: auto;
    white-space: pre-wrap;
    border-radius: var(--r-8);
    background: var(--bg-input-alt);
    border: 1px solid var(--line);
    font-size: var(--fs-14);
    line-height: calc(20px * var(--font-scale));
    color: var(--text-normal);
    user-select: text;
  }
  .act {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 12px;
  }
</style>
