<script lang="ts">
  import { isPhone } from "../../util/platform";
  import { words } from "../../util/words";
  import { vp } from "../../state/viewport.svelte";
  import Notice from "../ui/Notice.svelte";
  import { core } from "../../state/core.svelte";
  import Button from "../ui/Button.svelte";
  import Select from "../ui/Select.svelte";
  import Slider from "../ui/Slider.svelte";
  import Toggle from "../ui/Toggle.svelte";
  import Section from "./Section.svelte";
  import Row from "./Row.svelte";
  import RadioRow from "./RadioRow.svelte";
  import KeyRecorder from "./KeyRecorder.svelte";
  import OptionRow from "./OptionRow.svelte";
  import { GROUPS } from "./privacyOptions";
  import MicTest from "./MicTest.svelte";
  import NoiseTest from "./NoiseTest.svelte";
  import MySounds from "./MySounds.svelte";
  import MicShare from "./MicShare.svelte";

  const s = $derived(core.settings!);
  const calls = GROUPS.find((g) => g.id === "appels")!;
  const NOISE: { value: typeof s.noiseSuppression; label: string; text: string }[] = [
    { value: "strong", label: "Forte", text: "Clavier, ventilateur, chien, rue : le plus efficace." },
    { value: "standard", label: "Standard", text: "Plus douce : baisse le bruit mais garde un peu d'ambiance." },
    { value: "off", label: "Désactivée", text: "Son brut du micro, par exemple pour de la musique." },
  ];
  type Opt = { value: string | null; label: string };
  let inputs = $state<Opt[]>([]);
  let outputs = $state<Opt[]>([]);
  let cams = $state<Opt[]>([]);

  // Les identifiants viennent de la fenêtre web : ce sont eux que getUserMedia attend.
  async function loadDevices() {
    const list = (await navigator.mediaDevices?.enumerateDevices().catch(() => [])) ?? [];
    const pick = (kind: string, name: string): Opt[] => {
      const own = list.filter((d) => d.kind === kind && d.deviceId && d.deviceId !== "default" && d.deviceId !== "communications");
      return [{ value: null, label: words.defaultDevice }, ...own.map((d, i) => ({ value: d.deviceId, label: d.label || `${name} ${i + 1}` }))];
    };
    inputs = pick("audioinput", "Micro");
    outputs = pick("audiooutput", "Sortie");
    cams = pick("videoinput", "Caméra");
  }
  $effect(() => {
    void loadDevices();
    navigator.mediaDevices?.addEventListener("devicechange", loadDevices);
    return () => navigator.mediaDevices?.removeEventListener("devicechange", loadDevices);
  });

  const withCurrent = (opts: Opt[], id: string | null): Opt[] => (id && !opts.some((o) => o.value === id) ? [...opts, { value: id, label: "Appareil débranché" }] : opts);
  // svelte-ignore state_referenced_locally
  let inVol = $state(s.inputVolume);
  // svelte-ignore state_referenced_locally
  let outVol = $state(s.outputVolume);
  // svelte-ignore state_referenced_locally
  let boardVol = $state(s.soundboardVolume);
  const pct = (v: number) => `${Math.round(v * 100)} %`;

  // ---------- Aperçu de la caméra ----------
  let video = $state<HTMLVideoElement>();
  let cam = $state.raw<MediaStream | null>(null);
  let camError = $state<string | null>(null);
  async function preview() {
    camError = null;
    if (cam) return stopCam();
    try {
      cam = await navigator.mediaDevices.getUserMedia({ video: { deviceId: s.videoDeviceId ? { exact: s.videoDeviceId } : undefined, width: 1280, height: 720 } });
      void loadDevices();
    } catch (e) {
      camError = (e as DOMException).name === "NotAllowedError" ? (vp.mobile ? "Android refuse l'accès à la caméra. Autorise-la dans les réglages du téléphone, à la page de Declined." : "Windows refuse l'accès à la caméra. Vérifie Paramètres, Confidentialité, Caméra.") : "Aucune caméra disponible.";
    }
  }
  function stopCam() {
    cam?.getTracks().forEach((t) => t.stop());
    cam = null;
  }
  $effect(() => {
    if (video) video.srcObject = cam;
  });
  $effect(() => () => stopCam());
</script>

<Section id="voix" title="Voix">
  <div class="two">
    <div class="f"><span class="l">Micro</span><Select label="Micro" value={s.inputDeviceId} options={withCurrent(inputs, s.inputDeviceId)} onchange={(v) => core.setSettings({ inputDeviceId: v })} /></div>
    <div class="f"><span class="l">Haut-parleur</span><Select label="Haut-parleur" value={s.outputDeviceId} options={withCurrent(outputs, s.outputDeviceId)} onchange={(v) => core.setSettings({ outputDeviceId: v })} /></div>
    <div class="f"><span class="l">Volume du micro</span><Slider label="Volume du micro" bind:value={inVol} max={2} format={pct} onchange={(v) => core.setSettings({ inputVolume: v })} /></div>
    <div class="f"><span class="l">Volume du haut-parleur</span><Slider label="Volume du haut-parleur" bind:value={outVol} max={2} format={pct} onchange={(v) => core.setSettings({ outputVolume: v })} /></div>
  </div>
  <Row label="Volume de la table de sons" text="Les sons joués par les autres dans un appel, et les tiens. À 0, tu ne les entends plus." stack>
    {#snippet control()}<Slider label="Volume de la table de sons" bind:value={boardVol} format={pct} onchange={(v) => core.setSettings({ soundboardVolume: v })} />{/snippet}
  </Row>
  <div>
    {#key s.inputDeviceId}<MicTest />{/key}
    <p class="note">Le son du test reste dans l'appli : il n'est ni enregistré, ni envoyé.</p>
  </div>
</Section>

<Section id="sons" title="Mes sons" text="Ta table de sons personnelle, jouable dans tout appel : privé, groupe ou salon vocal. Elle reste sur {words.yours} ; les autres reçoivent un son seulement quand tu le joues avec eux. Une identité séparée n'y a pas accès.">
  <MySounds />
</Section>

<Section id="traitement" title="Traitement du son">
  <Row label="Suppression du bruit" text="Retire ce qui n'est pas ta voix. Tout se passe sur {words.yours}." stack>
    {#snippet control()}
      <RadioRow
        label="Suppression du bruit"
        value={s.noiseSuppression}
        options={NOISE}
        onchange={(v) => core.setSettings({ noiseSuppression: v })}
      />
    {/snippet}
  </Row>
  {#key s.inputDeviceId}<NoiseTest />{/key}
  <Row label="Annulation de l'écho" text="Évite que ton micro renvoie le son de tes haut-parleurs. Inutile avec un casque.">
    {#snippet control()}<Toggle label="Annulation de l'écho" checked={s.echoCancellation} onchange={(v) => core.setSettings({ echoCancellation: v })} />{/snippet}
  </Row>
</Section>

{#if !(vp.mobile || isPhone)}
<Section id="partage" title="Micro partagé" text="Fais entendre la voix d'une personne de ton appel dans un autre appel (Discord, un jeu), avec son accord. Ton micro y part aussi, à travers un câble audio virtuel.">
  <MicShare {outputs} />
</Section>
{/if}

<Section id="prive" title="Confidentialité des appels" text={calls.text}>
  {#each calls.options as o (o.key)}<OptionRow option={o} />{/each}
</Section>

{#if !(vp.mobile || isPhone) || s.pushToTalk}
<Section id="mode" title="Mode de saisie" text={vp.mobile ? "Appuyer pour parler demande une touche de clavier. Sans clavier, choisis la détection de la voix." : undefined}>
  <RadioRow
    label="Mode de saisie"
    value={s.pushToTalk}
    options={[
      { value: false, label: "Détection de la voix", text: "Ton micro s'ouvre quand tu parles." },
      { value: true, label: "Appuyer pour parler", text: "Ton micro s'ouvre tant que la touche est enfoncée." },
    ]}
    onchange={(v) => core.setSettings({ pushToTalk: v })}
  />
  {#if s.pushToTalk}
    {#if !s.pushToTalkKey}<Notice tone="warning">Choisis une touche. En attendant, ton micro s'ouvre quand tu parles.</Notice>{/if}
    <Row label="Touche" stack>
      {#snippet control()}<KeyRecorder label="Touche pour parler" value={s.pushToTalkKey} onchange={(v) => core.setSettings({ pushToTalkKey: v })} />{/snippet}
    </Row>
  {/if}
</Section>
{/if}

<Section id="camera" title="Caméra">
  <div class="f half">
    <span class="l">Caméra</span>
    <Select
      label="Caméra"
      value={s.videoDeviceId}
      options={withCurrent(cams, s.videoDeviceId)}
      onchange={(v) => {
        stopCam();
        void core.setSettings({ videoDeviceId: v });
      }}
    />
  </div>
  <div class="cam">
    {#if cam}
      <video bind:this={video} autoplay muted playsinline></video>
    {:else}
      <Button size="lg" onclick={preview}>Tester la caméra</Button>
      {#if camError}<p role="alert">{camError}</p>{/if}
    {/if}
  </div>
  {#if cam}<div><Button variant="secondary" size="lg" onclick={preview}>Arrêter la caméra</Button></div>{/if}
</Section>

<style>
  .two {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 24px 16px;
  }
  .f {
    display: flex;
    flex-direction: column;
    gap: 8px;
    min-width: 0;
  }
  .half {
    width: calc(50% - 8px);
  }
  .l {
    font-size: var(--fs-16);
    font-weight: 500;
    line-height: calc(20px * var(--font-scale));
  }
  .note {
    margin-top: 16px;
    font-size: var(--fs-14);
    color: var(--interactive-normal);
  }
  .cam {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 12px;
    aspect-ratio: 16 / 9;
    border-radius: var(--r-8);
    border: 1px solid var(--line-field);
    background: var(--bg-card);
    overflow: hidden;
  }
  .cam video {
    width: 100%;
    height: 100%;
    object-fit: cover;
    transform: scaleX(-1);
  }
  .cam p {
    font-size: var(--fs-14);
    color: var(--danger-text);
  }
</style>
