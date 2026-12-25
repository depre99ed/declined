<!-- Une option de confidentialité (voir privacyOptions.ts) : même ligne dans le questionnaire et dans les paramètres. -->
<script lang="ts">
  import { here } from "../../util/platform";
  import { vp } from "../../state/viewport.svelte";
  import type { Settings } from "../../api/types";
  import { core } from "../../state/core.svelte";
  import { ui } from "../../state/ui.svelte";
  import ConfirmModal from "../ui/ConfirmModal.svelte";
  import Toggle from "../ui/Toggle.svelte";
  import Select from "../ui/Select.svelte";
  import EphemeralSelect from "../ui/EphemeralSelect.svelte";
  import RadioRow from "./RadioRow.svelte";
  import DecoySlider from "./DecoySlider.svelte";
  import Row from "./Row.svelte";
  import type { PrivacyOption } from "./privacyOptions";

  let { option: o }: { option: PrivacyOption } = $props();
  const s = $derived(core.settings!);
  const missing = $derived(o.key === "hideTor" && !core.canHideTor);
  const value = $derived(missing ? false : s[o.key]);
  const off = $derived(missing || (o.disabled?.(s) ?? false));
  const apply = (v: unknown) => core.setSettings({ [o.key]: v } as Partial<Settings>);
  let shown = $state(0); // remet l'interrupteur en place après un refus
  function set(v: unknown) {
    if (o.key !== "torEnabled" || v || !core.onlyThroughTor) return void apply(v);
    shown++;
    ui.openModal(ConfirmModal, {
      title: "Couper Tor",
      text: "Ton relais n'est joignable que par Tor. Sans lui, tu ne pourras plus parler à personne : ni messages, ni appels, ni salons vocaux.",
      confirm: "Couper quand même",
      danger: true,
      onconfirm: () => apply(false),
    });
  }
</script>

{#if !(o.desktop && vp.mobile)}
<Row label={o.label} text={o.text} disabled={off} stack={o.control === "radio"}>
  {#if missing}<p class="cost">Indisponible ici : cette copie de Declined n'a pas le programme de l'équipe Tor. Ton fournisseur d'accès peut voir que tu utilises Tor, jamais ce que tu y fais.</p>
  {:else if o.cost}<p class="cost">{here(o.cost)}</p>{/if}
  {#if o.control === "decoy" && s.decoyEnabled}<DecoySlider />{/if}
  {#snippet control()}
    {#if o.control === "radio"}
      <RadioRow label={o.label} {value} options={o.choices!} onchange={set} />
    {:else if o.control === "ephemeral"}
      <div class="sel"><EphemeralSelect label={o.label} never={o.key === "myMessagesExpire" ? "Jamais" : undefined} value={value as number | null} onchange={set} /></div>
    {:else if Array.isArray(o.control)}
      <div class="sel"><Select label={o.label} {value} options={o.control} onchange={set} /></div>
    {:else}
      {#key shown}<Toggle label={o.label} checked={!!value} disabled={off} onchange={set} />{/key}
    {/if}
  {/snippet}
</Row>
{/if}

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
