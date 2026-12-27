<!-- Téléphone : rester joignable sans les services de Google, et ce qu'Android doit autoriser pour cela. -->
<script lang="ts">
  import type { PhonePermission, PhoneState } from "../../api/types";
  import { core } from "../../state/core.svelte";
  import { Check } from "../../icons";
  import Toggle from "../ui/Toggle.svelte";
  import Button from "../ui/Button.svelte";
  import Section from "./Section.svelte";
  import Row from "./Row.svelte";

  const s = $derived(core.settings!);
  let phone = $state<PhoneState | null>(null);
  const read = async () => void (phone = await core.backend.phoneState().catch(() => null));
  $effect(() => {
    void read();
    const back = () => !document.hidden && void read(); // retour des réglages d'Android
    document.addEventListener("visibilitychange", back);
    return () => document.removeEventListener("visibilitychange", back);
  });
  async function ask(what: PhonePermission) {
    await core.backend.phoneAsk({ what }).catch(() => false);
    await read();
  }
  const on = $derived(s.closeToTray && !s.ghostMode);
</script>

{#snippet permission(what: PhonePermission, label: string, text: string)}
  <Row {label} {text} center>
    {#snippet control()}
      {#if phone?.[what]}<span class="ok"><Check size={16} strokeWidth={2.5} /> Autorisé</span>
      {:else}<Button variant="secondary" size="lg" disabled={!phone} onclick={() => ask(what)}>Autoriser</Button>{/if}
    {/snippet}
  </Row>
{/snippet}

<Section id="fond" title="En arrière-plan">
  <Row
    label="Rester joignable"
    text={s.ghostMode
      ? "En mode fantôme, Declined ne reçoit que lorsqu'elle est ouverte."
      : on
        ? "Tes messages et tes appels arrivent même quand Declined n'est pas à l'écran. Android affiche pour cela une notification permanente et discrète. Rien ne passe par Google."
        : "Declined ne reçoit que lorsqu'elle est ouverte. Tes messages attendent sur ton relais."}
  >
    {#snippet control()}<Toggle label="Rester joignable" checked={on} disabled={s.ghostMode} onchange={(v) => core.setSettings({ closeToTray: v })} />{/snippet}
  </Row>
  <Row label="Reprendre après un redémarrage" text="Quand le téléphone se rallume, Declined te rappelle de l'ouvrir. Elle se rouvre seule si tu as choisi de ne rien demander à l'ouverture.">
    {#snippet control()}<Toggle label="Reprendre après un redémarrage" checked={s.autostart} disabled={!on} onchange={(v) => core.setSettings({ autostart: v })} />{/snippet}
  </Row>
  {#if on}<Row label="Si Android ferme Declined" text="Ça peut arriver quand la mémoire manque. Avec un mot de passe ou une empreinte, rien n'arrive plus avant que tu la rouvres : une notification te le dit. Elle ne se rouvre seule que si tu as choisi de ne rien demander à l'ouverture. Pour les urgences, garde un autre moyen d'être joint." />{/if}
  {@render permission("notifications", "Notifications", "Sans elles, tu ne sauras pas qu'on t'écrit ou qu'on t'appelle.")}
  {@render permission("battery", "Économie de batterie", "Android coupe le réseau des applis quand le téléphone dort. Declined a besoin d'une exception pour recevoir tout de suite. Elle consomme un peu plus.")}
  {@render permission("fullscreen", "Appels sur l'écran verrouillé", "Un appel s'affiche en grand, même quand le téléphone est verrouillé.")}
</Section>

<style>
  .ok {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: var(--fs-16);
    color: var(--text-normal);
  }
  .ok :global(svg) {
    color: var(--success);
  }
</style>
