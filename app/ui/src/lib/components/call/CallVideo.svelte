<!-- Affiche un MediaStream (srcObject n'est pas un attribut HTML). Toujours muet : le son passe par le moteur. -->
<script lang="ts">
  let { stream, mirror = false, contain = false, label, onsize }: { stream: MediaStream; mirror?: boolean; contain?: boolean; label: string; onsize?: (h: number) => void } = $props();
  let el = $state<HTMLVideoElement>();
  let playing = $state(false);
  $effect(() => {
    if (!el) return;
    const v = el;
    playing = false;
    v.srcObject = stream;
    v.play().catch(() => {});
    return () => {
      v.srcObject = null;
    };
  });
</script>

<video
  bind:this={el}
  class:mirror
  class:contain
  class:playing
  autoplay
  muted
  playsinline
  disablepictureinpicture
  aria-label={label}
  onloadeddata={() => (playing = true)}
  onresize={() => onsize?.(el?.videoHeight ?? 0)}
></video>

<style>
  video {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: cover;
    opacity: 0;
    transition: opacity var(--t-mid) var(--ease);
  }
  .playing {
    opacity: 1;
  }
  .contain {
    object-fit: contain;
  }
  .mirror {
    transform: scaleX(-1);
  }
</style>
