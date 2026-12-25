<!-- Les cinq commandes de l'appel, en carrés de 48 px : caméra, micro, son, table de sons, raccrocher. -->
<script lang="ts">
  import { core } from "../../state/core.svelte";
  import { ui } from "../../state/ui.svelte";
  import { call } from "../../call/call.svelte";
  import { Drum, HeadphoneOff, Headphones, Mic, MicOff, Phone, Video, VideoOff } from "../../icons";
  let { onsounds }: { onsounds: () => void } = $props();
  const micOff = $derived(ui.micMuted || !!call.mine?.serverMute || !!call.micError);
  const micLabel = $derived(call.micError ? "Micro indisponible : réessayer" : call.mine?.serverMute ? "Micro coupé par un modérateur" : ui.micMuted ? "Réactiver le micro" : "Couper le micro");
  const canVideo = $derived(!call.server || core.canIn(call.channelId, "VIDEO"));
</script>

<div class="row" role="toolbar" aria-label="Commandes de l'appel">
  <button type="button" class={{ on: !!call.camera }} disabled={!canVideo} aria-pressed={!!call.camera} aria-label={call.camera ? "Couper la caméra" : "Activer la caméra"} onclick={() => call.toggleCamera()}>{#if call.camera}<Video size={24} />{:else}<VideoOff size={24} />{/if}</button>
  <button type="button" class={{ off: micOff }} aria-pressed={micOff} aria-label={micLabel} onclick={() => (call.micError ? call.reopenMic() : call.toggleMute())}>{#if micOff}<MicOff size={24} />{:else}<Mic size={24} />{/if}</button>
  <button type="button" class={{ off: ui.deafened }} aria-pressed={ui.deafened} aria-label={ui.deafened ? "Réactiver le son" : "Mettre en sourdine"} onclick={() => call.toggleDeafen()}>{#if ui.deafened}<HeadphoneOff size={24} />{:else}<Headphones size={24} />{/if}</button>
  <button type="button" aria-label="Table de sons" onclick={onsounds}><Drum size={24} /></button>
  <button type="button" class="hang" aria-label="Se déconnecter" onclick={() => call.hangUp()}><Phone size={24} /></button>
</div>

<style>
  .row {
    display: flex;
    justify-content: space-between;
    padding: 0 16px;
  }
  button {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 48px;
    height: 48px;
    border-radius: 14px;
    color: var(--text-normal);
    transition: background-color var(--t-fast) var(--ease);
  }
  button:active:not(:disabled) {
    background: rgba(255, 255, 255, 0.08);
  }
  button:disabled {
    opacity: 0.4;
  }
  .on {
    background: var(--white);
    color: #0a0a0c;
  }
  .off {
    background: rgba(242, 63, 67, 0.14);
    color: var(--danger);
  }
  .hang {
    background: var(--danger-strong);
    color: var(--white);
  }
  .hang :global(svg) {
    transform: rotate(135deg);
  }
</style>
