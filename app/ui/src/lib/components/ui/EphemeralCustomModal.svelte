<!-- Durée éphémère personnalisée : nombre + unité, de 10 secondes à 52 semaines. -->
<script lang="ts">
  import { UNITS, ephemeralLabel, EPHEMERAL_NOTE } from "../../util/ephemeral";
  import Modal from "./Modal.svelte";
  import Button from "./Button.svelte";
  import Select from "./Select.svelte";
  import TextInput from "./TextInput.svelte";
  let { value, onpick, onclose }: { value: number | null; onpick: (s: number) => void; onclose: () => void } = $props();
  // svelte-ignore state_referenced_locally
  const start = value ? [...UNITS].reverse().find((u) => value % u.value === 0)! : UNITS[2];
  // svelte-ignore state_referenced_locally
  let amount = $state(String(value ? value / start.value : 12));
  let unit = $state(start.value);
  const n = $derived(/^\d+$/.test(amount.trim()) ? Number(amount) : NaN);
  const seconds = $derived(n * unit);
  const error = $derived(!Number.isFinite(n) || n < 1 ? "Saisis un nombre entier." : seconds < 10 ? "Au moins 10 secondes." : seconds > 52 * 604800 ? "Au plus 52 semaines." : null);
  function save(e: SubmitEvent) {
    e.preventDefault();
    if (error) return;
    onpick(seconds);
    onclose();
  }
</script>

<Modal title="Durée personnalisée" subtitle="Les messages sont effacés chez tout le monde après ce délai. {EPHEMERAL_NOTE}" {onclose}>
  <form id="eph-custom" onsubmit={save}>
    <div class="n"><TextInput label="Durée" bind:value={amount} inputmode="numeric" maxlength={5} {error} data-autofocus autocomplete="off" /></div>
    <div class="u"><Select label="Unité" bind:value={unit} options={UNITS.map((u) => ({ value: u.value, label: n > 1 ? u.many : u.one }))} /></div>
  </form>
  {#snippet footer()}
    <Button variant="secondary" size="lg" onclick={onclose}>Annuler</Button>
    <Button type="submit" form="eph-custom" size="lg" disabled={!!error}>{error ? "Appliquer" : `Effacer après ${ephemeralLabel(seconds)}`}</Button>
  {/snippet}
</Modal>

<style>
  form {
    display: flex;
    gap: 8px;
  }
  .n {
    flex: 1;
  }
  .u {
    width: 160px;
    padding-top: calc(20px * var(--font-scale) + 8px);
  }
</style>
