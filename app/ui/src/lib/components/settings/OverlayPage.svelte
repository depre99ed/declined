<script lang="ts">
  import { core } from "../../state/core.svelte";
  import { overlayPreview, PREVIEW_MS } from "../../call/overlay.svelte";
  import type { Settings } from "../../api/types";
  import Toggle from "../ui/Toggle.svelte";
  import Select from "../ui/Select.svelte";
  import Slider from "../ui/Slider.svelte";
  import Button from "../ui/Button.svelte";
  import Section from "./Section.svelte";
  import Row from "./Row.svelte";

  const s = $derived(core.settings!);
  const off = $derived(!s.overlayEnabled || s.ghostMode);
  const CORNERS: { value: Settings["overlayCorner"]; label: string }[] = [
    { value: "top-left", label: "En haut à gauche" },
    { value: "top-right", label: "En haut à droite" },
    { value: "bottom-left", label: "En bas à gauche" },
    { value: "bottom-right", label: "En bas à droite" },
  ];
  const SIZES: { value: Settings["overlaySize"]; label: string }[] = [
    { value: "small", label: "Petite" },
    { value: "medium", label: "Moyenne" },
    { value: "large", label: "Grande" },
  ];
  // svelte-ignore state_referenced_locally
  let opacity = $state(core.settings?.overlayOpacity ?? 0.9);
  $effect(() => void (opacity = s.overlayOpacity));
</script>

<Section id="jeu" title="Affichage en jeu" text="Pendant un appel, un petit cadre par-dessus les autres fenêtres montre qui parle. Il se voit en plein écran fenêtré, pas en plein écran exclusif. Rien n'est injecté dans le jeu et la souris passe à travers.">
  <Row label="Activer l'affichage en jeu" text={s.ghostMode ? "Jamais affiché en mode fantôme." : "Seulement en appel, quand Declined n'est pas la fenêtre active. Comme l'appli, il n'apparaît pas sur les captures d'écran."}>
    {#snippet control()}<Toggle label="Activer l'affichage en jeu" checked={s.overlayEnabled && !s.ghostMode} disabled={s.ghostMode} onchange={(v) => core.setSettings({ overlayEnabled: v })} />{/snippet}
  </Row>
  <Row label="Coin de l'écran" text="Sur l'écran où se trouve la fenêtre active." disabled={off}>
    {#snippet control()}<div class="sel"><Select label="Coin de l'écran" value={s.overlayCorner} options={CORNERS} onchange={(v) => core.setSettings({ overlayCorner: v })} /></div>{/snippet}
  </Row>
  <Row label="Taille" text="En plus de la mise à l'échelle de Windows." disabled={off}>
    {#snippet control()}<div class="sel"><Select label="Taille" value={s.overlaySize} options={SIZES} onchange={(v) => core.setSettings({ overlaySize: v })} /></div>{/snippet}
  </Row>
  <Row label="Seulement ceux qui parlent" text="Le cadre disparaît quand personne ne parle." disabled={off}>
    {#snippet control()}<Toggle label="Seulement ceux qui parlent" checked={s.overlaySpeakingOnly} disabled={off} onchange={(v) => core.setSettings({ overlaySpeakingOnly: v })} />{/snippet}
  </Row>
  <Row label="Opacité" disabled={off} stack>
    {#snippet control()}<Slider label="Opacité" min={0.2} max={1} step={0.05} bind:value={opacity} disabled={off} format={(v) => `${Math.round(v * 100)} %`} onchange={(v) => core.setSettings({ overlayOpacity: v })} />{/snippet}
  </Row>
  <Row label="Aperçu" text={overlayPreview.on ? "Le cadre est affiché dans le coin choisi." : `Montre le cadre pendant ${PREVIEW_MS / 1000} secondes, avec des noms d'exemple.`} center>
    {#snippet control()}<Button variant="secondary" size="lg" disabled={s.ghostMode || overlayPreview.on} onclick={() => overlayPreview.show()}>Afficher l'aperçu</Button>{/snippet}
  </Row>
</Section>

<style>
  .sel {
    width: 220px;
  }
</style>
