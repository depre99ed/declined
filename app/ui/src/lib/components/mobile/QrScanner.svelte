<!--
  Lecture d'un QR code avec la caméra, entièrement sur l'appareil : aucune image n'est gardée ni envoyée.
  Toujours le décodeur embarqué (paquet « qr », licence MIT). Pas `BarcodeDetector` : sur Android, il confie l'image aux
  services Google Play, et ne lit rien quand leur module manque, tout en se disant disponible.

    <QrScanner onread={(texte) => …} onclose={() => …} />

  `onread` peut rendre un message d'erreur : la lecture continue, et il s'affiche (« Ce code a expiré »…).
-->
<script lang="ts">
  import { haptic } from "../../util/haptics";
  import { onMount } from "svelte";
  import { CircleAlert, X } from "../../icons";
  import Button from "../ui/Button.svelte";
  import EmptyState from "../ui/EmptyState.svelte";
  import Spinner from "../ui/Spinner.svelte";
  import Page from "./Page.svelte";

  let {
    title = "Scanner un code",
    hint = "Place le QR code dans le cadre.",
    accept,
    onread,
    onclose,
  }: {
    title?: string;
    hint?: string;
    /** Ne retient que les codes attendus ; les autres sont ignorés. */
    accept?: (text: string) => boolean;
    onread: (text: string) => string | void | Promise<string | void>;
    onclose: () => void;
  } = $props();

  let video = $state<HTMLVideoElement>();
  let phase = $state<"wait" | "live" | "error">("wait");
  let error = $state("");
  let notice = $state("");
  let alive = true;
  let stream: MediaStream | null = null;
  let timer: ReturnType<typeof setTimeout> | undefined;

  const reason = (e: unknown) => {
    const n = e instanceof DOMException ? e.name : "";
    if (n === "NotAllowedError") return "Declined n'a pas le droit d'utiliser la caméra. Autorise-la dans les réglages du téléphone, puis réessaie.";
    if (n === "NotFoundError" || n === "OverconstrainedError") return "Aucune caméra trouvée sur cet appareil.";
    if (n === "NotReadableError") return "La caméra sert déjà à une autre appli.";
    return "La caméra ne répond pas.";
  };

  async function start() {
    phase = "wait";
    error = "";
    try {
      const s = await navigator.mediaDevices.getUserMedia({ audio: false, video: { facingMode: { ideal: "environment" }, width: { ideal: 1280 }, height: { ideal: 720 } } });
      if (!alive) return s.getTracks().forEach((t) => t.stop());
      stream = s;
      video!.srcObject = s;
      await video!.play();
      phase = "live";
      void loop(await reader());
    } catch (e) {
      if (!alive) return;
      error = reason(e);
      phase = "error";
    }
  }

  /** Lit une image de la caméra ; `null` : aucun code. */
  async function reader(): Promise<(v: HTMLVideoElement) => Promise<string | null>> {
    const { default: decode } = await import("qr/decode.js");
    const canvas = document.createElement("canvas");
    const g = canvas.getContext("2d", { willReadFrequently: true })!;
    return async (v) => {
      // Le carré du milieu, où se trouve le cadre : tout son détail sert à lire un code dense (61 carreaux de côté).
      const side = Math.min(v.videoWidth, v.videoHeight);
      if (!side) return null;
      canvas.width = canvas.height = Math.min(720, side);
      g.drawImage(v, (v.videoWidth - side) / 2, (v.videoHeight - side) / 2, side, side, 0, 0, canvas.width, canvas.height);
      try {
        return decode(g.getImageData(0, 0, canvas.width, canvas.height)) || null;
      } catch {
        return null; // pas de code dans cette image
      }
    };
  }

  async function loop(read: (v: HTMLVideoElement) => Promise<string | null>) {
    let last = "";
    const turn = async () => {
      if (!alive || phase !== "live" || !video) return;
      const text = await read(video).catch(() => null);
      if (!alive) return;
      if (text && text !== last && (!accept || accept(text))) {
        last = text;
        haptic("qr");
        const wrong = await onread(text);
        if (!alive) return;
        notice = wrong || "";
      }
      timer = setTimeout(turn, 120);
    };
    await turn();
  }

  onMount(() => {
    void start();
    return () => {
      alive = false;
      clearTimeout(timer);
      stream?.getTracks().forEach((t) => t.stop());
    };
  });
</script>

<Page {title} bar={false} up {onclose}>
  <div class="scan">
    <!-- svelte-ignore a11y_media_has_caption -->
    <video bind:this={video} muted playsinline class={{ live: phase === "live" }}></video>
    {#if phase === "live"}<div class="frame" aria-hidden="true"><i></i><i></i><i></i><i></i></div>{/if}
    <header>
      <button type="button" aria-label="Fermer" onclick={onclose}><X size={24} /></button>
      <h1>{title}</h1>
    </header>
    {#if phase === "wait"}
      <div class="mid"><Spinner size={32} label="Ouverture de la caméra" /></div>
    {:else if phase === "error"}
      <div class="mid"><EmptyState icon={CircleAlert} tone="error" title="Caméra indisponible" text={error}><Button variant="secondary" onclick={start}>Réessayer</Button></EmptyState></div>
    {:else}
      <p class={{ bad: !!notice }} role="status">{notice || hint}</p>
    {/if}
  </div>
</Page>

<style>
  .scan {
    position: relative;
    flex: 1;
    min-height: 0;
    display: flex;
    background: #000;
    color: var(--white);
  }
  video {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: cover;
    opacity: 0;
    transition: opacity var(--t-mid) var(--ease);
  }
  .live {
    opacity: 1;
  }
  header {
    position: absolute;
    inset: 0 0 auto;
    display: flex;
    align-items: center;
    height: calc(var(--safe-t) + 56px);
    padding: var(--safe-t) 56px 0 0;
    background: rgba(0, 0, 0, 0.45);
  }
  header button {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 56px;
    height: 48px;
  }
  h1 {
    flex: 1;
    font-size: calc(18px * var(--font-scale));
    font-weight: 500;
    text-align: center;
  }
  /* Le cadre éclaire le code, le reste s'assombrit. */
  .frame {
    position: absolute;
    left: 50%;
    top: 46%;
    width: min(68vw, 46vh);
    aspect-ratio: 1;
    transform: translate(-50%, -50%);
    border-radius: 24px;
    box-shadow: 0 0 0 100vmax rgba(0, 0, 0, 0.5);
    clip-path: none;
  }
  .frame i {
    position: absolute;
    width: 36px;
    height: 36px;
    border: 3px solid var(--white);
  }
  .frame i:nth-child(1) {
    left: 0;
    top: 0;
    border-right: 0;
    border-bottom: 0;
    border-top-left-radius: 24px;
  }
  .frame i:nth-child(2) {
    right: 0;
    top: 0;
    border-left: 0;
    border-bottom: 0;
    border-top-right-radius: 24px;
  }
  .frame i:nth-child(3) {
    left: 0;
    bottom: 0;
    border-right: 0;
    border-top: 0;
    border-bottom-left-radius: 24px;
  }
  .frame i:nth-child(4) {
    right: 0;
    bottom: 0;
    border-left: 0;
    border-top: 0;
    border-bottom-right-radius: 24px;
  }
  .mid {
    flex: 1;
    display: flex;
    align-items: center;
    justify-content: center;
  }
  p {
    position: absolute;
    left: 24px;
    right: 24px;
    bottom: calc(var(--safe-b) + 40px);
    font-size: var(--fs-16);
    line-height: calc(22px * var(--font-scale));
    text-align: center;
  }
  .bad {
    color: var(--danger-text);
  }
</style>
