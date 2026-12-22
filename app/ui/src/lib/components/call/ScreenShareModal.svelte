<!-- Partager l'écran : on choisit la qualité, puis Windows demande quel écran ou quelle fenêtre. -->
<script lang="ts">
  import { call } from "../../call/call.svelte";
  import { SCREEN_PRESETS, type ScreenQuality } from "../../call/codecs";
  import Modal from "../ui/Modal.svelte";
  import Button from "../ui/Button.svelte";
  import Toggle from "../ui/Toggle.svelte";

  let { onclose }: { onclose: () => void } = $props();
  let quality = $state<ScreenQuality>(call.quality);
  let withAudio = $state(true);
  const others = $derived(call.participants.length - 1);

  function go() {
    // Le sélecteur du système exige un clic récent : on l'ouvre avant de fermer la fenêtre.
    void call.startScreen(quality, withAudio);
    onclose();
  }
</script>

<Modal title="Partager ton écran" subtitle="Windows te demandera ensuite quel écran ou quelle fenêtre montrer." {onclose}>
  <fieldset>
    <legend>Qualité</legend>
    {#each Object.entries(SCREEN_PRESETS) as [id, p] (id)}
      <label class="opt" class:on={quality === id}>
        <input type="radio" name="quality" value={id} checked={quality === id} onchange={() => (quality = id as ScreenQuality)} />
        <span class="dot" aria-hidden="true"></span>
        <span class="txt"><span class="t">{p.label}</span><span class="h">{p.hint}</span></span>
      </label>
    {/each}
  </fieldset>
  <div class="row">
    <span class="txt"><span class="t">Partager le son</span><span class="h">Le son de l'ordinateur, sans les voix de l'appel.</span></span>
    <Toggle label="Partager le son" bind:checked={withAudio} />
  </div>
  {#if others >= 6}
    <p class="note">Vous êtes {others + 1} dans l'appel. L'image part de ton PC vers chaque personne : au-delà de 6, la qualité baisse.</p>
  {/if}
  {#snippet footer()}
    <Button variant="secondary" onclick={onclose}>Annuler</Button>
    <Button onclick={go} data-autofocus>Choisir quoi partager</Button>
  {/snippet}
</Modal>

<style>
  fieldset {
    border: 0;
    margin: 0;
    padding: 0;
  }
  legend {
    padding: 0;
    margin-bottom: 8px;
    font-size: var(--fs-14);
    font-weight: 500;
    color: var(--text-normal);
  }
  .opt {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 10px 12px;
    margin: 0 -12px;
    border-radius: var(--r-8);
    cursor: pointer;
  }
  .opt:hover {
    background: var(--bg-hover);
  }
  input {
    position: absolute;
    opacity: 0;
    width: 1px;
    height: 1px;
  }
  .dot {
    flex: none;
    width: 20px;
    height: 20px;
    border-radius: 50%;
    border: 2px solid var(--interactive-normal);
  }
  .on .dot {
    border: 6px solid var(--accent);
    background: var(--white);
  }
  input:focus-visible + .dot {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }
  .txt {
    flex: 1;
    display: flex;
    flex-direction: column;
  }
  .t {
    font-size: var(--fs-16);
    font-weight: 500;
    line-height: 20px;
    color: var(--text-normal);
  }
  .h,
  .note {
    font-size: var(--fs-14);
    line-height: 18px;
    color: var(--text-muted);
  }
  .row {
    display: flex;
    align-items: center;
    gap: 16px;
    margin-top: 16px;
    padding-top: 16px;
    border-top: 1px solid var(--line);
  }
  .note {
    margin-top: 16px;
  }
</style>
