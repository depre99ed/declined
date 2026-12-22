<!-- Test du micro : je m'entends avec les effets choisis, et la barre montre ce que les autres recevraient. Rien n'est enregistré ni envoyé. -->
<script lang="ts">
  import { core } from "../../state/core.svelte";
  import { micCheck } from "../../call/miccheck.svelte";
  import Button from "../ui/Button.svelte";

  let { bars = 69, size = "lg" }: { bars?: number; size?: "sm" | "lg" } = $props();
  $effect(() => () => micCheck.stop());
  $effect(() => {
    void [core.settings?.noiseSuppression, core.settings?.voiceChange, core.settings?.inputVolume, core.settings?.outputVolume];
    micCheck.apply();
  });
</script>

<div class="mt">
  <Button {size} variant={micCheck.running ? "secondary" : "primary"} loading={micCheck.starting} onclick={() => (micCheck.running ? micCheck.stop() : void micCheck.start())}>{micCheck.running ? "Arrêter le test" : "Test du micro"}</Button>
  <div class="bars" role="meter" aria-label="Niveau du micro" aria-valuemin="0" aria-valuemax="100" aria-valuenow={Math.round(micCheck.level * 100)}>
    {#each { length: bars } as _, i (i)}<span class={{ on: micCheck.running && i / bars < micCheck.level }}></span>{/each}
  </div>
</div>
{#if micCheck.error}<p role="alert">{micCheck.error}</p>{:else if micCheck.running}<p class="q">{core.call ? "Tu t'entends. L'appel, lui, ne t'entend plus et tu ne l'entends plus." : "Tu t'entends comme les autres t'entendront. Avec un casque, c'est mieux."}</p>{/if}

<style>
  .mt {
    display: flex;
    align-items: center;
    gap: 18px;
  }
  .bars {
    flex: 1;
    display: flex;
    justify-content: space-between;
    height: 24px;
  }
  .bars span {
    width: 4px;
    border-radius: 2px;
    background: var(--interactive-muted);
  }
  .bars .on {
    background: var(--status-online);
  }
  p {
    margin-top: 8px;
    font-size: var(--fs-14);
    color: var(--danger-text);
  }
  .q {
    color: var(--interactive-normal);
  }
</style>
