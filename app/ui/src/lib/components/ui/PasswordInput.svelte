<!-- Champ de mot de passe avec bouton afficher / masquer. -->
<script lang="ts">
  import { here } from "../../util/platform";
  import { Eye, EyeOff } from "../../icons";
  import { tooltip } from "../../actions/tooltip";
  let {
    value = $bindable(""),
    label,
    hint,
    error,
    autocomplete = "new-password",
    autofocus = false,
    disabled = false,
  }: { value?: string; label: string; hint?: string; error?: string | null; autocomplete?: "new-password" | "current-password"; autofocus?: boolean; disabled?: boolean } = $props();
  const uid = $props.id();
  let shown = $state(false);
</script>

<div class="field">
  <label for="pw-{uid}">{label}</label>
  <div class="box" class:invalid={!!error}>
    <input
      id="pw-{uid}"
      type={shown ? "text" : "password"}
      bind:value
      {autocomplete}
      {disabled}
      spellcheck="false"
      aria-invalid={!!error}
      aria-describedby={error || hint ? `pwh-${uid}` : undefined}
      data-autofocus={autofocus ? "" : undefined}
    />
    <button type="button" aria-label={shown ? "Masquer le mot de passe" : "Afficher le mot de passe"} aria-pressed={shown} use:tooltip={shown ? "Masquer" : "Afficher"} onclick={() => (shown = !shown)}>
      {#if shown}<EyeOff size={18} />{:else}<Eye size={18} />{/if}
    </button>
  </div>
  {#if error}<p class="msg error" id="pwh-{uid}" role="alert">{error}</p>{:else if hint}<p class="msg" id="pwh-{uid}">{here(hint)}</p>{/if}
</div>

<style>
  .field {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  label {
    font-size: var(--fs-16);
    font-weight: 500;
    line-height: calc(20px * var(--font-scale));
    color: var(--text-normal);
  }
  .box {
    display: flex;
    align-items: center;
    height: 40px;
    padding: 0 8px 0 12px;
    border: 1px solid var(--line-field);
    border-radius: var(--r-8);
    background: var(--bg-input-alt);
    transition: border-color var(--t-fast) var(--ease);
  }
  .box:focus-within {
    border-color: var(--accent);
  }
  .box.invalid {
    border-color: var(--danger);
  }
  input {
    flex: 1;
    min-width: 0;
    height: 100%;
    padding: 0;
    border: 0;
    background: none;
    font-size: var(--fs-16);
    color: var(--text-normal);
  }
  input:focus-visible {
    outline: none;
  }
  input::-ms-reveal {
    display: none;
  }
  button {
    display: flex;
    padding: 4px;
    border-radius: var(--r-4);
    color: var(--interactive-normal);
  }
  button:hover {
    color: var(--interactive-hover);
  }
  .msg {
    font-size: var(--fs-14);
    line-height: calc(18px * var(--font-scale));
    color: var(--text-muted);
  }
  .error {
    color: var(--danger-text);
  }
</style>
