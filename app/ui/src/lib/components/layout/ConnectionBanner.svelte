<!-- Fine barre colorée sous la barre de titre (comme les bandeaux de connexion de Discord). -->
<script lang="ts">
  import { core } from "../../state/core.svelte";
  import { WifiOff, CloudOff, LoaderCircle } from "../../icons";
  // Tor a sa propre ligne, plus discrète (TorLine).
  const viaTor = $derived(!!core.settings?.torEnabled && core.tor.status !== "ready");
  const state = $derived(viaTor && core.connection !== "offline" ? "online" : core.connection);
</script>

{#if state !== "online"}
  <div class="banner {state}" role="status" aria-live="polite">
    {#if state === "offline"}
      <WifiOff size={16} />
      <span>Tu es hors ligne. Les messages seront envoyés dès le retour de la connexion.</span>
    {:else if state === "relay_unreachable"}
      <CloudOff size={16} />
      <span>Relais injoignable : seules les connexions directes fonctionnent. Les messages aux personnes hors ligne attendront.</span>
    {:else}
      <span class="spin"><LoaderCircle size={16} /></span>
      <span>Connexion au réseau…</span>
    {/if}
  </div>
{/if}

<style>
  .banner {
    flex: none;
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 8px;
    height: 32px;
    padding: 0 16px;
    font-size: var(--fs-14);
    font-weight: 500;
    color: var(--white);
    animation: down var(--t-mid) var(--ease);
  }
  .offline {
    background: var(--danger-strong);
  }
  .relay_unreachable {
    background: #a66a00;
  }
  .connecting {
    background: var(--accent);
  }
  .spin {
    display: flex;
    animation: rot 1s linear infinite;
  }
  @keyframes rot {
    to {
      transform: rotate(360deg);
    }
  }
  @keyframes down {
    from {
      opacity: 0;
      transform: translateY(-4px);
    }
  }
</style>
