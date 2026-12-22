<!-- Partager l'écran : on choisit une application ou un écran entier, la qualité et le son, tout au même endroit. -->
<script lang="ts">
  import { isTauri } from "@tauri-apps/api/core";
  import { onMount } from "svelte";
  import { call } from "../../call/call.svelte";
  import { SCREEN_PRESETS, type ScreenQuality } from "../../call/codecs";
  import { listScreens, type ScreenSource } from "../../call/nativeScreen";
  import { demoScreens } from "../../call/demoScreens";
  import { AppWindow, Monitor, RefreshCw } from "../../icons";
  import Modal from "../ui/Modal.svelte";
  import Button from "../ui/Button.svelte";
  import Select from "../ui/Select.svelte";
  import Toggle from "../ui/Toggle.svelte";
  import Spinner from "../ui/Spinner.svelte";
  import EmptyState from "../ui/EmptyState.svelte";

  let { onclose }: { onclose: () => void } = $props();
  let tab = $state<"window" | "screen">("window");
  let sources = $state<ScreenSource[] | null>(null);
  let failed = $state(false);
  let picked = $state<string | null>(null);
  let quality = $state<ScreenQuality>(call.quality);
  let withAudio = $state(true);
  const others = $derived(call.participants.length - 1);
  const shown = $derived((sources ?? []).filter((s) => s.kind === tab));
  const chosen = $derived(sources?.find((s) => s.id === picked) ?? null);
  /** L'Explorateur a lancé presque tout le PC : son « son » serait celui de tout le monde. */
  const mute = $derived(chosen?.app.toLowerCase() === "explorer");
  const presets = Object.entries(SCREEN_PRESETS).map(([value, p]) => ({ value: value as ScreenQuality, label: p.label }));

  async function load() {
    try {
      const l = isTauri() ? await listScreens() : demoScreens();
      // Une fenêtre qu'on ne sait plus redessiner garde sa dernière vignette plutôt que de clignoter.
      const before = new Map((sources ?? []).map((s) => [s.id, s.thumbnail]));
      sources = l.map((s) => ({ ...s, thumbnail: s.thumbnail ?? before.get(s.id) ?? null }));
      failed = false;
      if (picked && !l.some((s) => s.id === picked)) picked = null;
      if (tab === "window" && !l.some((s) => s.kind === "window")) tab = "screen";
    } catch {
      failed = sources === null;
    }
  }
  onMount(() => {
    void load();
    // Les fenêtres s'ouvrent et se ferment pendant qu'on choisit.
    let busy = false;
    const t = setInterval(async () => {
      if (busy || document.hidden) return;
      busy = true;
      await load();
      busy = false;
    }, 4000);
    return () => clearInterval(t);
  });

  function show(t: typeof tab) {
    tab = t;
    if (chosen && chosen.kind !== t) picked = null;
  }
  function go(id = picked) {
    if (!id) return;
    void call.startScreen(quality, withAudio && !mute, isTauri() ? id : null);
    onclose();
  }
  function tabKeys(e: KeyboardEvent) {
    if (e.key !== "ArrowLeft" && e.key !== "ArrowRight") return;
    show(tab === "window" ? "screen" : "window");
    (e.currentTarget as HTMLElement).querySelector<HTMLElement>("[aria-selected=true]")?.focus();
  }
</script>

<Modal title="Partager ton écran" size="lg" {onclose}>
  <div class="tabs" role="tablist" tabindex="-1" aria-label="Quoi partager" onkeydown={tabKeys}>
    {#each [["window", "Applications"], ["screen", "Écrans entiers"]] as const as [id, label] (id)}
      <button type="button" role="tab" aria-selected={tab === id} tabindex={tab === id ? 0 : -1} class:on={tab === id} onclick={() => show(id)}>{label}</button>
    {/each}
  </div>

  <div class="pane scroll" role="radiogroup" aria-label={tab === "window" ? "Applications ouvertes" : "Écrans"}>
    {#if failed}
      <EmptyState icon={RefreshCw} title="Impossible de voir tes fenêtres" text="Windows n'a pas répondu.">
        <Button variant="secondary" onclick={load}>Réessayer</Button>
      </EmptyState>
    {:else if !sources}
      <div class="wait"><Spinner size={28} label="Recherche de tes fenêtres" /></div>
    {:else if !shown.length}
      <EmptyState icon={AppWindow} title="Aucune application ouverte" text="Ouvre celle que tu veux montrer : elle apparaîtra ici. Une fenêtre réduite ne peut pas être partagée." />
    {:else}
      <div class="grid">
        {#each shown as s (s.id)}
          <button type="button" role="radio" aria-checked={picked === s.id} class="src" class:on={picked === s.id} onclick={() => (picked = s.id)} ondblclick={() => go(s.id)}>
            <span class="img">
              {#if s.thumbnail}<img src={s.thumbnail} alt="" draggable="false" />{:else if s.kind === "window"}<AppWindow size={32} />{:else}<Monitor size={32} />{/if}
            </span>
            <span class="name">
              {#if s.icon}<img src={s.icon} alt="" width="16" height="16" />{:else if s.kind === "screen"}<Monitor size={16} />{:else}<AppWindow size={16} />{/if}
              <span class="ellipsis">{s.name}</span>
            </span>
          </button>
        {/each}
      </div>
    {/if}
  </div>

  <div class="opts">
    <div class="q"><Select label="Qualité" bind:value={quality} options={presets} /></div>
    <div class="snd">
      <span class="txt"><span class="t">Partager le son</span><span class="h">{mute ? "L'Explorateur de fichiers n'a pas de son à partager." : tab === "window" ? "Seulement celui de cette application." : "Tout le PC, sans les voix de l'appel."}</span></span>
      <Toggle label="Partager le son" disabled={mute} checked={withAudio && !mute} onchange={(v) => (withAudio = v)} />
    </div>
  </div>
  <p class="note">{SCREEN_PRESETS[quality].hint}{others >= 6 ? ` Vous êtes ${others + 1} dans l'appel : au-delà de 6, la qualité baisse.` : ""}</p>

  {#snippet footer()}
    <Button variant="secondary" onclick={onclose}>Annuler</Button>
    <Button disabled={!picked} onclick={() => go()}>Partager</Button>
  {/snippet}
</Modal>

<style>
  .tabs {
    display: flex;
    gap: 24px;
    border-bottom: 1px solid var(--line);
  }
  .tabs button {
    padding: 0 0 10px;
    margin-bottom: -1px;
    border-bottom: 2px solid transparent;
    font-size: var(--fs-16);
    font-weight: 500;
    color: var(--interactive-normal);
  }
  .tabs button:hover {
    color: var(--interactive-hover);
  }
  .tabs .on {
    color: var(--text-strong);
    border-color: var(--accent);
  }
  .pane {
    height: min(380px, 44vh);
    margin: 0 -8px;
    padding: 16px 8px;
    overflow-y: auto;
  }
  .wait {
    height: 100%;
    display: grid;
    place-items: center;
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(200px, 1fr));
    gap: 16px;
  }
  .src {
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 8px;
    text-align: left;
    color: var(--interactive-normal);
  }
  .img {
    aspect-ratio: 16 / 9;
    display: grid;
    grid-template: 100% / 100%;
    place-items: center;
    overflow: hidden;
    border-radius: var(--r-8);
    border: 1px solid var(--line);
    background: var(--bg-input-alt);
    color: var(--interactive-muted);
  }
  .img img {
    width: 100%;
    height: 100%;
    object-fit: contain;
  }
  .src:hover .img {
    border-color: var(--interactive-normal);
  }
  .src.on .img {
    border-color: var(--accent);
    box-shadow: 0 0 0 1px var(--accent);
  }
  .name {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
    font-size: var(--fs-14);
    font-weight: 500;
    line-height: calc(18px * var(--font-scale));
  }
  .name :global(svg),
  .name img {
    flex: none;
  }
  .src:hover .name,
  .src.on .name {
    color: var(--text-strong);
  }
  .opts {
    display: flex;
    align-items: center;
    gap: 24px;
    padding-top: 16px;
    border-top: 1px solid var(--line);
  }
  .q {
    flex: 0 0 240px;
  }
  .snd {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: 16px;
  }
  .txt {
    display: flex;
    flex-direction: column;
  }
  .t {
    font-size: var(--fs-16);
    font-weight: 500;
    line-height: calc(20px * var(--font-scale));
    color: var(--text-normal);
  }
  .h,
  .note {
    font-size: var(--fs-14);
    line-height: calc(18px * var(--font-scale));
    color: var(--text-muted);
  }
  .note {
    margin-top: 8px;
  }
</style>
