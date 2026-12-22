<!-- Une option de confidentialité (voir privacyOptions.ts) : même ligne dans le questionnaire et dans les paramètres. -->
<script lang="ts">
  import type { Settings } from "../../api/types";
  import { core } from "../../state/core.svelte";
  import Toggle from "../ui/Toggle.svelte";
  import Select from "../ui/Select.svelte";
  import EphemeralSelect from "../ui/EphemeralSelect.svelte";
  import RadioRow from "./RadioRow.svelte";
  import DecoySlider from "./DecoySlider.svelte";
  import Row from "./Row.svelte";
  import type { PrivacyOption } from "./privacyOptions";

  let { option: o }: { option: PrivacyOption } = $props();
  const s = $derived(core.settings!);
  const value = $derived(s[o.key]);
  const off = $derived(o.disabled?.(s) ?? false);
  const set = (v: unknown) => core.setSettings({ [o.key]: v } as Partial<Settings>);
</script>

<Row label={o.label} text={o.text} disabled={off} stack={o.control === "radio"}>
  {#if o.cost}<p class="cost">{o.cost}</p>{/if}
  {#if o.control === "decoy" && s.decoyEnabled}<DecoySlider />{/if}
  {#snippet control()}
    {#if o.control === "radio"}
      <RadioRow label={o.label} {value} options={o.choices!} onchange={set} />
    {:else if o.control === "ephemeral"}
      <div class="sel"><EphemeralSelect label={o.label} never={o.key === "myMessagesExpire" ? "Jamais" : undefined} value={value as number | null} onchange={set} /></div>
    {:else if Array.isArray(o.control)}
      <div class="sel"><Select label={o.label} {value} options={o.control} onchange={set} /></div>
    {:else}
      <Toggle label={o.label} checked={!!value} disabled={off} onchange={set} />
    {/if}
  {/snippet}
</Row>

<style>
  .sel {
    width: 220px;
  }
  .cost {
    margin-top: 4px;
    font-size: var(--fs-14);
    line-height: calc(18px * var(--font-scale));
    color: var(--text-muted);
  }
</style>
