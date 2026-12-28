<!-- Avancé : tout ce que l'appli fait et tout ce qui se règle. Rien ici n'est nécessaire au quotidien. -->
<script lang="ts">
  import { words } from "../../util/words";
  import { vp } from "../../state/viewport.svelte";
  import { core } from "../../state/core.svelte";
  import Toggle from "../ui/Toggle.svelte";
  import Select from "../ui/Select.svelte";
  import Section from "./Section.svelte";
  import Row from "./Row.svelte";
  import AdvancedLinks from "./AdvancedLinks.svelte";
  import AdvancedCrypto from "./AdvancedCrypto.svelte";
  import AdvancedJournal from "./AdvancedJournal.svelte";
  import AdvancedAll from "./AdvancedAll.svelte";
  import NumberField from "./NumberField.svelte";

  const s = $derived(core.settings!);
  const opt = <V,>(l: [V, string][]) => l.map(([value, label]) => ({ value, label }));
  const RATES = opt<number>([[0, "Automatique"], [24_000, "24 kbit/s"], [32_000, "32 kbit/s"], [48_000, "48 kbit/s"], [64_000, "64 kbit/s"], [96_000, "96 kbit/s"], [128_000, "128 kbit/s"]]);
  const COPIES = opt<number>([[0, "Automatique"], [1, "1 copie"], [2, "2 copies"], [3, "3 copies"], [4, "4 copies"]]);
  const DELAYS = opt<number>([[0, "Automatique"], [60, "60 ms"], [80, "80 ms"], [120, "120 ms"], [180, "180 ms"]]);
  const CODECS = opt<"auto" | "h264" | "vp9" | "vp8">([["auto", "Automatique"], ["h264", "H.264"], ["vp9", "VP9"], ["vp8", "VP8"]]);
  const HEIGHTS = opt<number>([[360, "360p"], [480, "480p"], [720, "720p"], [1080, "1080p"]]);
  const FPS = opt<number>([[15, "15"], [24, "24"], [30, "30"], [60, "60"]]);
</script>

<Section id="liaisons" title="Liaisons en cours" text="Par où passent tes données en ce moment, personne par personne. Ces adresses ne sont ni enregistrées ni envoyées."><AdvancedLinks /></Section>

<Section id="connexion" title="Connexion">
  <Row label="Port réseau" text={vp.mobile ? "Fixe-le si tu veux ouvrir ce port sur ta box pour ce téléphone. 0 laisse le système choisir. Changer coupe les liaisons un instant." : "Fixe-le si tu veux ouvrir ce port sur ta box pour ce PC. 0 laisse Windows choisir. Changer coupe les liaisons un instant."}>
    {#snippet control()}<NumberField label="Port réseau" value={s.udpPort} min={0} max={65535} onchange={(v) => core.setSettings({ udpPort: v })} />{/snippet}
  </Row>
  <Row label="Relève de la boîte aux lettres" text="Secondes entre deux visites à ton relais. 0 : toutes les 10 secondes, ou 4 avec Tor. Plus court, les messages en attente arrivent plus vite et ta connexion travaille plus.">
    {#snippet control()}<NumberField label="Relève de la boîte aux lettres" value={s.mailboxSeconds} min={0} max={600} onchange={(v) => core.setSettings({ mailboxSeconds: v })} />{/snippet}
  </Row>
  <Row label="Téléchargements en même temps" text="Fichiers reçus à la fois, de 1 à 10.">
    {#snippet control()}<NumberField label="Téléchargements en même temps" value={s.parallelDownloads} min={1} max={10} onchange={(v) => core.setSettings({ parallelDownloads: v })} />{/snippet}
  </Row>
  <Row label="Fichier déposé pour un absent" text="Taille maximale en Mo, 1024 au plus. Au-delà, le fichier part quand vous êtes connectés en même temps.">
    {#snippet control()}<NumberField label="Fichier déposé pour un absent" value={s.offlineFileMaxMb} min={0} max={1024} onchange={(v) => core.setSettings({ offlineFileMaxMb: v })} />{/snippet}
  </Row>
</Section>

{#if !vp.mobile}
  <Section id="webhooks" title="Webhooks sur ce PC" text="Un logiciel de ce PC peut poster dans un salon par une adresse locale. Rien n'est ouvert sur Internet. Le mode fantôme ferme la réception.">
    <Row label="Recevoir les webhooks" text="S'allume tout seul quand tu copies l'adresse d'un webhook.">
      {#snippet control()}<Toggle label="Recevoir les webhooks" checked={s.webhooksLocal} onchange={(v) => core.setSettings({ webhooksLocal: v })} />{/snippet}
    </Row>
    <Row label="Port de l'adresse" text="À changer seulement si un autre logiciel l'utilise déjà. Les adresses déjà copiées sont alors à recopier.">
      {#snippet control()}<NumberField label="Port de l'adresse" value={s.webhookPort} min={1024} max={65535} onchange={(v) => core.setSettings({ webhookPort: v })} />{/snippet}
    </Row>
  </Section>
{/if}

<Section id="son" title="Son des appels" text="En automatique, l'appli s'adapte à la connexion de chacun plusieurs fois par seconde. Un choix fixe peut couper le son sur une connexion faible.">
  <Row label="La voix avant les fichiers" text="Quand un appel coupe ou prend du retard, les fichiers ralentissent d'eux-mêmes, puis reprennent. La vidéo, elle, laisse toujours sa place à la voix.">
    {#snippet control()}<Toggle label="La voix avant les fichiers" checked={s.voiceFirst} onchange={(v) => core.setSettings({ voiceFirst: v })} />{/snippet}
  </Row>
  <Row label="Débit de ta voix">
    {#snippet control()}<div class="sel"><Select label="Débit de ta voix" value={s.voiceBitrate} options={RATES} onchange={(v) => core.setSettings({ voiceBitrate: v })} /></div>{/snippet}
  </Row>
  <Row label="Copies de secours" text="Chaque morceau de voix voyage avec les précédents : une perte ne s'entend pas, mais le débit augmente.">
    {#snippet control()}<div class="sel"><Select label="Copies de secours" value={s.voiceCopies} options={COPIES} onchange={(v) => core.setSettings({ voiceCopies: v })} /></div>{/snippet}
  </Row>
  <Row label="Réserve avant lecture" text="Plus longue, elle absorbe mieux les irrégularités. Plus courte, on se répond plus vite.">
    {#snippet control()}<div class="sel"><Select label="Réserve avant lecture" value={s.voiceDelayMin} options={DELAYS} onchange={(v) => core.setSettings({ voiceDelayMin: v })} /></div>{/snippet}
  </Row>
  <Row label="Gain automatique du micro" text="Relève une voix faible et baisse une voix forte.">
    {#snippet control()}<Toggle label="Gain automatique du micro" checked={s.autoGain} onchange={(v) => core.setSettings({ autoGain: v })} />{/snippet}
  </Row>
</Section>

<Section id="image" title="Image des appels" text="Ces choix s'appliquent au prochain démarrage de la caméra ou du partage.">
  <Row label="Format vidéo" text="Si {words.yours} ne sait pas l'encoder, l'appli en prend un autre.">
    {#snippet control()}<div class="sel"><Select label="Format vidéo" value={s.videoCodec} options={CODECS} onchange={(v) => core.setSettings({ videoCodec: v })} /></div>{/snippet}
  </Row>
  <Row label="Encoder avec la carte graphique" text="Coupé, le processeur fait le travail : utile si l'image se dégrade pendant un jeu.">
    {#snippet control()}<Toggle label="Encoder avec la carte graphique" checked={s.videoHardware} onchange={(v) => core.setSettings({ videoHardware: v })} />{/snippet}
  </Row>
  <Row label="Définition de la caméra" text="À plus de deux dans l'appel, l'appli la réduit pour ménager ta connexion.">
    {#snippet control()}<div class="sel"><Select label="Définition de la caméra" value={s.cameraHeight} options={HEIGHTS} onchange={(v) => core.setSettings({ cameraHeight: v })} /></div>{/snippet}
  </Row>
  <Row label="Images par seconde de la caméra">
    {#snippet control()}<div class="sel"><Select label="Images par seconde de la caméra" value={s.cameraFps} options={FPS} onchange={(v) => core.setSettings({ cameraFps: v })} /></div>{/snippet}
  </Row>
  <Row label="Montrer un aperçu de mon partage" text="Coupé, personne ne reçoit ton écran avant d'avoir cliqué sur Regarder. Allumé, les autres participants de l'appel en reçoivent une image par minute, même sans regarder.">
    {#snippet control()}<Toggle label="Montrer un aperçu de mon partage" checked={s.screenPreviews} onchange={(v) => core.setSettings({ screenPreviews: v })} />{/snippet}
  </Row>
</Section>

<Section id="appli" title="Appli">
  {#if !vp.mobile}
  <Row label="Libérer la mémoire en arrière-plan" text="Quand tu fais autre chose depuis 20 secondes, l'appli rend la mémoire dont elle n'a plus besoin. Rien ne s'arrête, et elle revient aussitôt.">
    {#snippet control()}<Toggle label="Libérer la mémoire en arrière-plan" checked={s.restInBackground} onchange={(v) => core.setSettings({ restInBackground: v })} />{/snippet}
  </Row>
  {/if}
  <Row label="Animations" text="Coupées, tout apparaît d'un coup, et les décorations restent fixes.">
    {#snippet control()}<Toggle label="Animations" checked={s.animations} onchange={(v) => core.setSettings({ animations: v })} />{/snippet}
  </Row>
</Section>

<Section id="chiffrement" title="Chiffrement" text="Il n'y a rien à régler ici, exprès : un chiffrement qu'on peut affaiblir finit par l'être. Voici ce que l'appli utilise."><AdvancedCrypto /></Section>

<Section id="journal" title="Journal" text="Ce que l'appli fait, ligne par ligne, pour comprendre un problème. Il reste en mémoire sur {words.here}, et disparaît quand tu l'éteins ou que l'appli se verrouille."><AdvancedJournal /></Section>

<Section id="tous" title="Tous les réglages" text="La liste complète de ce que l'appli enregistre, y compris ce qui n'a pas de bouton ailleurs."><AdvancedAll /></Section>

<style>
  .sel {
    width: 180px;
  }
</style>
