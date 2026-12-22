<!-- Enregistreur de raccourci : clic, puis la combinaison ; Échap annule. Format « Ctrl+Alt+Shift+X ». -->
<script lang="ts">
  import { keyCombo, comboLabel } from "../../util/keys";
  import { Keyboard } from "../../icons";
  let { value, label, minModifiers = 0, onchange, disabled = false }: { value: string; label: string; minModifiers?: number; onchange: (v: string) => void; disabled?: boolean } = $props();
  let recording = $state(false);
  let error = $state<string | null>(null);
  let btn = $state<HTMLButtonElement>();

  function onkey(e: KeyboardEvent) {
    if (!recording) return;
    e.preventDefault();
    e.stopPropagation();
    if (e.key === "Escape") {
      recording = false;
      error = null;
      return;
    }
    const c = keyCombo(e);
    if (!c) return;
    if (c.modifiers < minModifiers) {
      error = `Ajoute au moins ${minModifiers} touches parmi Ctrl, Alt et Maj, pour éviter un appui par accident.`;
      return;
    }
    error = null;
    recording = false;
    onchange(c.text);
  }
</script>

<div class="wrap">
  <button
    type="button"
    class={["rec", { recording }]}
    bind:this={btn}
    {disabled}
    aria-label="{label} : {recording ? 'appuie sur la combinaison' : comboLabel(value) || 'aucun raccourci'}"
    onclick={() => {
      recording = !recording;
      error = null;
      btn?.focus();
    }}
    onkeydown={onkey}
    onblur={() => (recording = false)}
  >
    <span class={["v", { none: !value || recording }]}>{recording ? "Appuie sur la combinaison" : comboLabel(value) || "Aucun raccourci"}</span>
    <span class="hint"><Keyboard size={18} />{recording ? "Échap pour annuler" : "Modifier"}</span>
  </button>
  {#if error}<p role="alert">{error}</p>{/if}
</div>

<style>
  .rec {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    width: 100%;
    min-width: 320px;
    height: 40px;
    padding: 0 12px;
    border-radius: var(--r-8);
    border: 1px solid var(--line-field);
    background: var(--bg-input-alt);
    font-size: var(--fs-16);
  }
  .rec:hover:not(:disabled) {
    border-color: var(--line-input);
  }
  .rec.recording {
    border-color: var(--danger);
  }
  .rec:disabled {
    opacity: 0.5;
  }
  .v {
    font-weight: 500;
  }
  .none {
    color: var(--text-muted);
    font-weight: 400;
  }
  .hint {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: var(--fs-14);
    color: var(--interactive-normal);
  }
  p {
    margin-top: 8px;
    font-size: var(--fs-14);
    line-height: calc(18px * var(--font-scale));
    color: var(--danger-text);
  }
</style>
