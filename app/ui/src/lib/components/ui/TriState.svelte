<!-- Contrôle à trois états d'une permission : refuser, hériter, autoriser. -->
<script lang="ts">
  import { Check, Slash, X } from "../../icons";
  import { tooltip } from "../../actions/tooltip";
  type S = "deny" | "inherit" | "allow";
  let { value, label, disabled = false, onchange }: { value: S; label: string; disabled?: boolean; onchange: (v: S) => void } = $props();
  const opts = [
    { v: "deny" as const, icon: X, l: "Refuser" },
    { v: "inherit" as const, icon: Slash, l: "Par défaut" },
    { v: "allow" as const, icon: Check, l: "Autoriser" },
  ];
  function key(e: KeyboardEvent) {
    const d = e.key === "ArrowRight" ? 1 : e.key === "ArrowLeft" ? -1 : 0;
    if (!d || disabled) return;
    e.preventDefault();
    const i = Math.max(0, Math.min(2, opts.findIndex((o) => o.v === value) + d));
    onchange(opts[i].v);
    ((e.currentTarget as HTMLElement).children[i] as HTMLElement).focus();
  }
</script>

<!-- svelte-ignore a11y_interactive_supports_focus -->
<div class="tri" role="radiogroup" aria-label={label} onkeydown={key}>
  {#each opts as o (o.v)}
    <button type="button" role="radio" aria-checked={value === o.v} aria-label={o.l} tabindex={value === o.v ? 0 : -1} class={[o.v, { on: value === o.v }]} {disabled} use:tooltip={o.l} onclick={() => onchange(o.v)}><o.icon size={16} strokeWidth={2.5} /></button>
  {/each}
</div>

<style>
  .tri {
    flex: none;
    display: flex;
    height: 26px;
    border: 1px solid var(--line-button);
    border-radius: var(--r-4);
    background: var(--bg-button-secondary);
    overflow: hidden;
  }
  button {
    width: 32px;
    display: flex;
    align-items: center;
    justify-content: center;
    color: var(--interactive-normal);
  }
  button + button {
    border-left: 1px solid var(--line-button);
  }
  .deny {
    color: var(--danger-text);
  }
  .allow {
    color: var(--success);
  }
  button:hover:not(:disabled):not(.on) {
    background: var(--bg-nav-hover);
  }
  button:focus-visible {
    outline-offset: -2px;
  }
  button:disabled {
    opacity: 0.45;
  }
  .on {
    color: var(--white);
  }
  .deny.on {
    background: var(--danger-strong);
  }
  .inherit.on {
    background: var(--interactive-muted);
  }
  .allow.on {
    background: #248046;
  }
</style>
