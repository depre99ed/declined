<!-- « Micro partagé » : choisir le câble audio virtuel ; s'il n'y en a pas, comment en avoir un. -->
<script lang="ts">
  import { core, errorText } from "../../state/core.svelte";
  import { ui } from "../../state/ui.svelte";
  import Button from "../ui/Button.svelte";
  import Notice from "../ui/Notice.svelte";
  import Select from "../ui/Select.svelte";

  let { outputs }: { outputs: { value: string | null; label: string }[] } = $props();
  const s = $derived(core.settings!);
  const SITE = "https://vb-audio.com/Cable/";

  const cable = (label: string) => /cable|virtual|voicemeeter/i.test(label);
  const devices = $derived(outputs.filter((o) => o.value !== null));
  const found = $derived(devices.some((o) => cable(o.label)));
  const options = $derived.by(() => {
    const list = [{ value: null as string | null, label: "Désactivé" }, ...devices.filter((o) => cable(o.label)), ...devices.filter((o) => !cable(o.label))];
    const id = s.micShareDeviceId;
    return id && !list.some((o) => o.value === id) ? [...list, { value: id, label: "Appareil débranché" }] : list;
  });
  const site = () => core.backend.openExternal({ url: SITE }).catch((e) => ui.toast("error", errorText(e)));
</script>

<div class="f">
  <span class="l">Sortie vers le câble audio virtuel</span>
  <Select label="Sortie vers le câble audio virtuel" value={s.micShareDeviceId} {options} onchange={(v) => core.setSettings({ micShareDeviceId: v })} />
</div>
{#if s.micShareDeviceId && s.micShareDeviceId === s.outputDeviceId}
  <Notice tone="warning">C'est ta sortie audio habituelle : rien n'y partira. Choisis un câble virtuel.</Notice>
{/if}
{#if found}
  <p>Dans l'autre appli (Discord, ton jeu), choisis la sortie du câble comme micro : « CABLE Output » pour VB-CABLE.</p>
{:else}
  <div class="steps">
    <p>Aucun câble audio virtuel trouvé. Pour en avoir un :</p>
    <ol>
      <li>Installe un câble virtuel, par exemple VB-CABLE, depuis le site officiel.</li>
      <li>Reviens ici et choisis « CABLE Input ».</li>
      <li>Dans Discord, choisis « CABLE Output » comme micro.</li>
    </ol>
    <div><Button variant="secondary" size="sm" onclick={site}>Ouvrir le site de VB-CABLE</Button></div>
  </div>
{/if}

<style>
  .f {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .l {
    font-size: var(--fs-16);
    font-weight: 500;
  }
  p,
  ol {
    font-size: var(--fs-14);
    line-height: calc(20px * var(--font-scale));
    color: var(--interactive-normal);
  }
  .steps {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  ol {
    margin: 0;
    padding-left: 20px;
  }
</style>
