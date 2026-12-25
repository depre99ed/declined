<script lang="ts">
  import type * as T from "../../api/types";
  import { isPhone } from "../../util/platform";
  import { words } from "../../util/words";
  import { vp } from "../../state/viewport.svelte";
  import { core, errorText } from "../../state/core.svelte";
  import { update } from "../../state/update.svelte";
  import { ui } from "../../state/ui.svelte";
  import { comboLabel } from "../../util/keys";
  import { TriangleAlert, Check } from "../../icons";
  import Button from "../ui/Button.svelte";
  import Toggle from "../ui/Toggle.svelte";
  import ConfirmModal from "../ui/ConfirmModal.svelte";
  import Section from "./Section.svelte";
  import Row from "./Row.svelte";
  import KeyRecorder from "./KeyRecorder.svelte";
  import OpenMode from "./OpenMode.svelte";
  import PhoneWatch from "./PhoneWatch.svelte";
  import DuressModal from "../privacy/DuressModal.svelte";
  import NoPasswordModal from "../privacy/NoPasswordModal.svelte";
  import UsbModal from "../privacy/UsbModal.svelte";
  import HiddenCodeModal from "../privacy/HiddenCodeModal.svelte";
  import { closeHidden } from "../../privacy/actions";
  import { plural } from "../../util/format";

  const s = $derived(core.settings!);
  const sec = $derived(core.security);
  const p = $derived(core.protection);
  let watch = $state<T.PhoneWatch | null>(null);

  $effect(() => {
    core.backend
      .getSecurityStatus()
      .then((v) => {
        core.security = v;
      })
      .catch((e) => ui.toast("error", errorText(e)));
    void core.refreshProtection().catch(() => {});
  });

  const version = $derived(update.info?.current ?? core.appState?.version ?? "");
  const found = $derived(
    update.error ?? (update.info === null ? "" : !update.info.configured ? "Cette copie a été compilée sans canal de mise à jour." : update.available ? `La ${update.available} est disponible.` : "Tu as la dernière version."),
  );

  async function askPassword(ask: boolean) {
    if (!ask) return void ui.openModal(NoPasswordModal, {});
    try {
      await core.backend.setAskPassword({ ask, password: "" });
      await core.refreshAppState();
      ui.toast("success", "Le mot de passe sera demandé au prochain lancement.");
    } catch (e) {
      ui.toast("error", errorText(e));
    }
  }

  function wipe() {
    ui.openModal(ConfirmModal, {
      title: "Tout effacer maintenant",
      text: `Ton identité, tes messages et tes fichiers seront effacés de ${words.here}${core.devices.length > 1 ? " et de tes autres appareils" : ""}, et tes contacts recevront l'ordre d'effacer tes messages. Sans fichier de secours, rien ne pourra être retrouvé.`,
      confirm: "Tout effacer",
      danger: true,
      onconfirm: () => core.backend.panic(),
    });
  }
</script>

{#snippet verdict(ok: boolean, text: string)}
  <span class={["state", ok ? "ok" : "warn"]}>
    {#if ok}<Check size={16} strokeWidth={2.5} />{:else}<TriangleAlert size={16} />{/if}
    {text}
  </span>
{/snippet}

<Section id="appareil" title="État de cet appareil">
  <Row label="Protection contre les captures" text={vp.mobile ? "Elle empêche les captures d'écran et cache Declined dans les applis récentes. Un autre appareil qui filme l'écran n'est pas bloqué." : "Windows masque cette fenêtre dans les captures et les partages d'écran. Un téléphone qui filme l'écran n'est pas bloqué."}>
    {#snippet control()}{@render verdict(!!sec?.captureProtection, sec?.captureProtection ? "Active" : "Inactive")}{/snippet}
  </Row>
  {#if !(vp.mobile || isPhone)}
  <Row label="Logiciels d'enregistrement" text="Ceux qui tournent sur ce PC. Tes interlocuteurs en sont prévenus.">
    {#snippet control()}{@render verdict(!sec?.recordingSoftware.length, sec?.recordingSoftware.length ? sec.recordingSoftware.join(", ") : "Aucun détecté")}{/snippet}
  </Row>
  <Row label="Logiciels de contrôle à distance" text="Ils laissent quelqu'un voir et utiliser ton écran depuis un autre PC. L'alerte se règle dans Données et confidentialité.">
    {#snippet control()}{@render verdict(!sec?.remoteControl.length, sec?.remoteControl.length ? sec.remoteControl.join(", ") : "Aucun détecté")}{/snippet}
  </Row>
  {/if}
  {#if isPhone}<PhoneWatch onread={(w) => (watch = w)} />{/if}
  <Row label="Version de l'appli" text="Une version officielle est signée par ses auteurs. Les autres sont refusées par défaut dans les serveurs.">
    {#snippet control()}{@render verdict(!!sec?.official, sec?.official ? "Officielle" : "Non officielle")}{/snippet}
  </Row>
  <Row label="Chiffrement du coffre" text="Calcul qui transforme ton mot de passe en clé, volontairement lent.">
    {#snippet control()}<span class="state">{sec?.vaultParams}</span>{/snippet}
  </Row>
</Section>

{#if watch?.samsung}
<Section id="samsung" title="À régler sur ton Samsung" text="Declined ne peut pas changer ces réglages à ta place. Leur nom varie un peu d'une version à l'autre.">
  <Row label="Écran verrouillé" text="Notifications, puis masquer le contenu quand le téléphone est verrouillé." />
  <Row label="Historique des notifications" text="Notifications, Paramètres avancés : éteins-le. Il garde sinon une copie de ce qui s'est affiché." />
  <Row label="Clavier Samsung" text="Gestion globale, Paramètres du clavier : éteins le texte prédictif. Vide de temps en temps son presse-papiers, qu'aucune appli ne peut effacer." />
  <Row label="Galaxy AI" text="Active « Traiter les données uniquement sur l'appareil » : sans ça, l'aide à l'écriture peut envoyer du texte à Samsung ou à Google." />
  <Row label="Auto Blocker" text="Garde-le allumé, mais il refuse aussi les mises à jour de Declined : éteins-le le temps d'en installer une." />
</Section>
{/if}

<Section id="ouverture" title="Mot de passe à l'ouverture">
{#if isPhone}<OpenMode />{:else}
  <Row label={core.appState?.asksPassword === false ? "Declined s'ouvre sans mot de passe" : "Demandé à chaque lancement"} text={core.appState?.asksPassword === false ? (vp.mobile ? "Sur ce téléphone seulement : ses données copiées ailleurs ne s'ouvrent pas." : "Dans ta session Windows seulement : ce dossier copié sur un autre PC ne s'ouvre pas.") : vp.mobile ? "Tu peux t'en passer si personne d'autre ne peut déverrouiller ton téléphone." : "Tu peux t'en passer si personne d'autre n'utilise ta session Windows."} center>
    {#snippet control()}
      {#if core.appState?.asksPassword === false}<Button variant="primary" size="lg" onclick={() => askPassword(true)}>Redemander</Button>
      {:else}<Button variant="secondary" size="lg" onclick={() => askPassword(false)}>Ne plus demander</Button>{/if}
    {/snippet}
  </Row>
{/if}
</Section>

<Section id="contrainte" title="Mot de passe de contrainte" text="Si quelqu'un te force à ouvrir Declined, donne ce mot de passe à la place du tien. Tout s'efface, puis une appli vide s'ouvre comme si de rien n'était.">
  <Row label={p?.duress ? "Défini" : "Non défini"} text="Il se tape sur le même écran que le vrai, et rien ne les distingue." center>
    {#snippet control()}
      {#if p?.duress}<Button variant="danger-outline" size="lg" onclick={() => ui.openModal(DuressModal, { remove: true })}>Retirer</Button>{/if}
      <Button variant="secondary" size="lg" disabled={!p} onclick={() => ui.openModal(DuressModal, {})}>{p?.duress ? "Modifier" : "Définir"}</Button>
    {/snippet}
  </Row>
</Section>

{#if !(vp.mobile || isPhone)}
<Section id="cleusb" title="Clé USB" text="Une clé USB devient indispensable, en plus du mot de passe. Même s'il est deviné ou filmé, il ne suffit plus.">
  <Row label={p?.usbKey ? "Demandée à chaque ouverture" : "Non utilisée"} text={p?.usbKey ? "Retirer la clé verrouille Declined aussitôt." : "N'importe quelle clé convient. Tes fichiers dessus ne sont pas touchés."} center>
    {#snippet control()}
      {#if p?.usbKey}<Button variant="danger-outline" size="lg" onclick={() => ui.openModal(UsbModal, { remove: true })}>Ne plus l'utiliser</Button>
      {:else}<Button variant="secondary" size="lg" disabled={!p} onclick={() => ui.openModal(UsbModal, {})}>Configurer</Button>{/if}
    {/snippet}
  </Row>
</Section>
{/if}

<Section id="cachees" title="Conversations cachées" text="Une conversation cachée disparaît des listes, de la recherche et des notifications. Elles se referment quand Declined se verrouille.">
  <div class="what">
    <ul>
      <li>{vp.mobile ? "Pour en cacher une : appui long sur une conversation ou un serveur," : "Pour en cacher une : clic droit sur une conversation ou un serveur,"} puis « Cacher la conversation ». Tu choisis un code la première fois.</li>
      <li>{vp.mobile ? "Pour les revoir : ouvre la recherche, tape ton code, puis valide sur le clavier." : "Pour les revoir : ouvre la recherche rapide avec Ctrl+K, tape ton code, puis Entrée."}</li>
      <li>Le code se change ici, une fois les conversations ouvertes.</li>
    </ul>
  </div>
  {#if p?.hiddenOpen}
    <Row label="Ouvertes en ce moment" text={plural(p.hiddenCount, "conversation cachée", "conversations cachées") + "."} center>
      {#snippet control()}<Button variant="secondary" size="lg" onclick={closeHidden}>Refermer</Button>{/snippet}
    </Row>
    <Row label="Code" text="Le supprimer rend toutes tes conversations visibles." center>
      {#snippet control()}
        <Button variant="danger-outline" size="lg" onclick={() => ui.openModal(HiddenCodeModal, { remove: true })}>Supprimer</Button>
        <Button variant="secondary" size="lg" onclick={() => ui.openModal(HiddenCodeModal, {})}>Modifier</Button>
      {/snippet}
    </Row>
  {/if}
</Section>

<Section id="misesajour" title="Mises à jour">
  <Row label="Rechercher automatiquement" text="Au lancement, puis toutes les 4 heures. Le site de téléchargement (GitHub) voit alors ton adresse IP, sauf si tu utilises Tor. Rien ne s'installe sans ton accord.">
    {#snippet control()}<Toggle label="Rechercher automatiquement les mises à jour" checked={s.autoUpdate} onchange={(v) => core.setSettings({ autoUpdate: v })} />{/snippet}
  </Row>
  <Row label="Version {version}" text={found} center>
    {#snippet control()}
      {#if update.available}
        <Button variant="primary" size="lg" onclick={() => (update.open = true)}>Mettre à jour</Button>
      {:else}
        <Button variant="secondary" size="lg" loading={update.checking} onclick={() => update.check()}>Rechercher</Button>
      {/if}
    {/snippet}
  </Row>
</Section>

<Section id="urgence" title="Effacement d'urgence" text="Pour une situation où tu dois faire disparaître tes conversations tout de suite.">
  {#if !(vp.mobile || isPhone)}
  <Row label="Raccourci" text="Il agit immédiatement, sans confirmation, même si la fenêtre est réduite." stack>
    {#snippet control()}<KeyRecorder label="Raccourci d'effacement" value={s.panicHotkey} minModifiers={2} onchange={(v) => core.setSettings({ panicHotkey: v })} />{/snippet}
  </Row>
  {/if}
  <div class="what">
    <p>{vp.mobile ? "« Tout effacer maintenant »" : comboLabel(s.panicHotkey) || "Ce raccourci"} déclenche, dans l'ordre :</p>
    <ol>
      <li>Les clés prêtées à tes contacts sont révoquées, et leur appli reçoit l'ordre d'effacer tes messages.</li>
      <li>Ton identité, tes messages et tes fichiers sont effacés de {words.here}{core.devices.length > 1 ? ", et tes autres appareils reçoivent l'ordre d'en faire autant" : ""}.</li>
      <li>L'appli revient à l'écran de premier lancement.</li>
    </ol>
    <p>Un contact hors ligne reçoit l'ordre à sa prochaine connexion. Une appli modifiée peut l'ignorer.</p>
  </div>
  <div><Button variant="danger" size="lg" onclick={wipe}>Tout effacer maintenant</Button></div>
</Section>

<style>
  .state {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: var(--fs-16);
    line-height: calc(20px * var(--font-scale));
    color: var(--text-normal);
  }
  .ok :global(svg) {
    color: var(--success);
  }
  .warn :global(svg) {
    color: var(--warning);
  }
  .what {
    font-size: var(--fs-14);
    line-height: calc(20px * var(--font-scale));
    color: var(--interactive-normal);
  }
  ul {
    list-style: disc;
    padding-left: 20px;
  }
  li + li {
    margin-top: 4px;
  }
  ol {
    list-style: decimal;
    padding-left: 20px;
    margin: 8px 0;
  }
</style>
