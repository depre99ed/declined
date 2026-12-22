<!-- Bouton « Suppression du bruit » de l'appel : choisir le niveau, et s'écouter pour entendre la différence. -->
<script lang="ts">
  import { core } from "../../state/core.svelte";
  import { ui } from "../../state/ui.svelte";
  import { Check } from "../../icons";
  import { openVoiceSettings } from "../../call/openSettings";
  import type { NoiseMode } from "../../call/denoise";
  import MicTest from "../settings/MicTest.svelte";

  const LEVELS: { value: NoiseMode; label: string; text: string }[] = [
    { value: "strong", label: "Forte", text: "Clavier, ventilateur, chien, rue" },
    { value: "standard", label: "Standard", text: "Plus douce, garde un peu d'ambiance" },
    { value: "off", label: "Désactivée", text: "Son brut du micro" },
  ];
  const now = $derived(core.settings?.noiseSuppression ?? "off");
</script>

<div class="card">
  <h2>Suppression du bruit</h2>
  <div class="levels" role="radiogroup" aria-label="Suppression du bruit">
    {#each LEVELS as l (l.value)}
      <button type="button" role="radio" aria-checked={now === l.value} class:on={now === l.value} onclick={() => core.setSettings({ noiseSuppression: l.value })}>
        <span class="t"><span class="l">{l.label}</span><span class="h">{l.text}</span></span>
        {#if now === l.value}<Check size={16} strokeWidth={3} />{/if}
      </button>
    {/each}
  </div>
  <div class="test"><MicTest bars={22} size="sm" /></div>
  <button type="button" class="more" onclick={() => ((ui.popout = null), openVoiceSettings())}>Réglages de la voix</button>
</div>

<style>
  .card {
    width: 312px;
    padding: 16px;
    border-radius: var(--r-8);
    border: 1px solid var(--line-menu);
    background: var(--bg-elevated);
    box-shadow: var(--shadow-pop);
  }
  h2 {
    font-size: var(--fs-16);
    font-weight: 600;
    color: var(--text-strong);
  }
  .levels {
    display: flex;
    flex-direction: column;
    gap: 2px;
    margin: 12px -8px 0;
  }
  .levels button {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 8px;
    border-radius: var(--r-8);
    text-align: left;
    color: var(--accent-text);
    transition: background-color var(--t-fast) var(--ease);
  }
  .levels button:hover {
    background: var(--bg-hover);
  }
  .levels .on {
    background: var(--bg-selected);
  }
  .t {
    display: flex;
    flex-direction: column;
  }
  .l {
    font-size: var(--fs-14);
    font-weight: 500;
    line-height: calc(18px * var(--font-scale));
    color: var(--text-strong);
  }
  .h {
    font-size: var(--fs-12);
    line-height: calc(16px * var(--font-scale));
    color: var(--text-muted);
  }
  .test {
    margin-top: 12px;
    padding-top: 16px;
    border-top: 1px solid var(--line-soft);
  }
  .more {
    margin-top: 12px;
    font-size: var(--fs-14);
    font-weight: 500;
    color: var(--accent-text);
  }
  .more:hover {
    text-decoration: underline;
  }
</style>
