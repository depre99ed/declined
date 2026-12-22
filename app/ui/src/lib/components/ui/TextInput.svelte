<script lang="ts">
  import type { Component } from "svelte";
  import type { HTMLInputAttributes } from "svelte/elements";

  let {
    value = $bindable(""),
    label,
    hint,
    error,
    icon: Icon,
    size = "md",
    inputEl = $bindable(),
    ...rest
  }: Omit<HTMLInputAttributes, "size"> & {
    value?: string;
    label?: string;
    hint?: string;
    error?: string | null;
    icon?: Component<any>;
    size?: "sm" | "md" | "lg";
    inputEl?: HTMLInputElement;
  } = $props();
  const uid = $props.id();
</script>

<div class="field">
  {#if label}<label class="label" for="in-{uid}">{label}</label>{/if}
  <div class="box {size}" class:invalid={!!error}>
    {#if Icon}<span class="icon"><Icon size={size === "sm" ? 16 : 18} /></span>{/if}
    <input id="in-{uid}" bind:this={inputEl} bind:value aria-invalid={!!error} aria-describedby={error || hint ? `hint-${uid}` : undefined} {...rest} />
  </div>
  {#if error}
    <p class="msg error" id="hint-{uid}" role="alert">{error}</p>
  {:else if hint}
    <p class="msg" id="hint-{uid}">{hint}</p>
  {/if}
</div>

<style>
  .field {
    display: flex;
    flex-direction: column;
    gap: 8px;
    min-width: 0;
  }
  .label {
    line-height: calc(20px * var(--font-scale));
    font-size: var(--fs-16);
    font-weight: 500;
    color: var(--text-normal);
  }
  .box {
    display: flex;
    align-items: center;
    gap: 8px;
    border: 1px solid var(--line-field);
    background: var(--bg-input-alt);
    border-radius: var(--r-8);
    padding: 0 12px;
    transition: border-color var(--t-fast) var(--ease);
  }
  .box:focus-within {
    border-color: var(--accent);
  }
  .box.invalid {
    border-color: var(--danger);
  }
  .sm {
    height: 32px;
  }
  .md {
    height: 40px;
  }
  .lg {
    height: 48px;
  }
  .icon {
    color: var(--text-muted);
    display: flex;
  }
  input {
    flex: 1;
    min-width: 0;
    padding: 0;
    background: none;
    border: 0;
    outline: none;
    font-size: var(--fs-16);
    color: var(--text-normal);
    height: 100%;
  }
  .sm input {
    font-size: var(--fs-14);
  }
  input::placeholder {
    color: var(--text-placeholder);
  }
  input:focus-visible {
    outline: none;
  }
  .msg {
    font-size: var(--fs-12);
    color: var(--text-muted);
  }
  .msg.error {
    color: var(--danger-text);
  }
</style>
