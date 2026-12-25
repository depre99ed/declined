<script lang="ts">
  import { haptic } from "../../util/haptics";
  import { vp } from "../../state/viewport.svelte";
  import { core } from "../../state/core.svelte";
  import Toggle from "../ui/Toggle.svelte";
  import Section from "./Section.svelte";
  import Row from "./Row.svelte";
  import PhoneBackground from "./PhoneBackground.svelte";
  import { isPhone } from "../../util/platform";
  import Button from "../ui/Button.svelte";
  import AppSounds from "./AppSounds.svelte";
  import { getGoto } from "./settingsNav";
  const s = $derived(core.settings!);
  const goto = getGoto();
</script>

<Section id="notifications" title="Notifications">
  <Row label={vp.mobile ? "Notifications" : "Notifications sur le bureau"} text="Pour les messages privés et les mentions. Le statut Ne pas déranger les coupe.">
    {#snippet control()}<Toggle label={vp.mobile ? "Notifications" : "Notifications sur le bureau"} checked={s.desktopNotifications} onchange={(v) => core.setSettings({ desktopNotifications: v })} />{/snippet}
  </Row>
  <Row label="Sons" text="Message privé ou mention, appel entrant, arrivée et départ en vocal.">
    {#snippet control()}<Toggle label="Sons" checked={s.notificationSounds} onchange={(v) => core.setSettings({ notificationSounds: v })} />{/snippet}
  </Row>
  {#if isPhone}
  <Row label="Vibrations" text="Gestes, appels et messages. Android garde le dernier mot : retour tactile coupé, silencieux ou Ne pas déranger.">
    {#snippet control()}
      <Button variant="secondary" size="lg" disabled={s.vibrations === false} onclick={() => haptic("envoi")}>Essayer</Button>
      <Toggle label="Vibrations" checked={s.vibrations !== false} onchange={(v) => core.setSettings({ vibrations: v })} />
    {/snippet}
  </Row>
  {/if}
  <Row label="Son d'ouverture" text="Joué quand tu déverrouilles l'appli, et tout bas quand elle se verrouille. Muet en Ne pas déranger et en mode fantôme.">
    {#snippet control()}<Toggle label="Son d'ouverture" checked={s.launchSound} onchange={(v) => core.setSettings({ launchSound: v })} />{/snippet}
  </Row>
  <Row label="Contenu des notifications" text="Texte du message, nom de la personne ou rien du tout." center>
    {#snippet control()}<Button variant="secondary" size="lg" onclick={() => goto("privacy", "notifications")}>Ouvrir Données et confidentialité</Button>{/snippet}
  </Row>
</Section>

<Section id="sons" title="Sons de l'appli"><AppSounds /></Section>

{#if isPhone}<PhoneBackground />{:else if !vp.mobile}
<Section id="fond" title="En arrière-plan">
  <Row label="Rester ouverte quand je ferme la fenêtre" text={s.ghostMode ? "En mode fantôme, fermer la fenêtre verrouille et arrête l'appli." : "L'appli reste près de l'horloge et reçoit toujours messages et appels. Clic droit sur son icône pour quitter."}>
    {#snippet control()}<Toggle label="Rester ouverte quand je ferme la fenêtre" checked={s.closeToTray && !s.ghostMode} disabled={s.ghostMode} onchange={(v) => core.setSettings({ closeToTray: v })} />{/snippet}
  </Row>
  <Row label="Démarrer avec Windows" text="L'appli s'ouvre à l'allumage du PC et attend ton mot de passe.">
    {#snippet control()}<Toggle label="Démarrer avec Windows" checked={s.autostart} onchange={(v) => core.setSettings({ autostart: v })} />{/snippet}
  </Row>
</Section>
{/if}
