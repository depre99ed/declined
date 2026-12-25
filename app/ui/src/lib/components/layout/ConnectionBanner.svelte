<!-- Fine barre colorée sous la barre de titre (comme les bandeaux de connexion de Discord). -->
<script lang="ts">
  import { words } from "../../util/words";
  import { core } from "../../state/core.svelte";
  import { openUserSettings } from "../../open";
  import { WifiOff, CloudOff, LoaderCircle } from "../../icons";
  // Tor a sa propre ligne, plus discrète (TorLine).
  // Sans relais : seul le réseau de la maison est possible, et rien du tout si l'adresse est cachée.
  const none = $derived(!!core.settings && !core.settings.relays.length);
  const alone = $derived(none && !!core.settings?.relayCalls);
  const local = $derived(none && !alone && core.friends().length > 0 && !core.friends().some((f) => f.status !== "offline"));
  let hidden = $state(false);
  const viaTor = $derived(!!core.settings?.torEnabled && core.tor.status !== "ready");
  // Tor coupé alors que mon relais n'est joignable que par lui : rien ne peut partir, et ce n'est pas une panne.
  const needsTor = $derived(core.onlyThroughTor && !core.settings?.torEnabled);
  const link = $derived(viaTor && core.connection !== "offline" ? "online" : core.connection);
</script>

{#if alone}
  <div class="banner relay_unreachable" role="status">
    <CloudOff size={16} />
    <span>Ton adresse est cachée et tu n'as pas de relais : tu ne peux joindre personne.</span>
    <button type="button" onclick={() => openUserSettings("network", "relais")}>Ajouter un relais</button>
  </div>
{:else if local && !hidden}
  <div class="banner local" role="status">
    <CloudOff size={16} />
    <span>Sans relais, tu ne joins que les {words.devices} de ton réseau.</span>
    <button type="button" onclick={() => openUserSettings("network", "relais")}>Ajouter un relais</button>
    <button type="button" onclick={() => (hidden = true)}>Masquer</button>
  </div>
{:else if needsTor}
  <div class="banner relay_unreachable" role="status">
    <CloudOff size={16} />
    <span>Tor est coupé, et ton relais n'est joignable que par lui : tu ne peux joindre personne.</span>
    <button type="button" onclick={() => core.setSettings({ torEnabled: true, ...(core.settings?.ghostMode ? {} : { hideTor: false }) })}>Réactiver Tor</button>
  </div>
{:else if link !== "online"}
  <div class="banner {link}" role="status" aria-live="polite">
    {#if link === "offline"}
      <WifiOff size={16} />
      <span>Ton relais ne répond pas. Vérifie ta connexion Internet : tes messages partiront dès son retour.</span>
    {:else if link === "relay_unreachable"}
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
  button {
    padding: 2px 8px;
    border-radius: var(--r-4);
    border: 1px solid currentColor;
    font-weight: 500;
    color: inherit;
  }
  .offline {
    background: var(--danger-strong);
  }
  .relay_unreachable {
    background: #a66a00;
  }
  .local {
    background: var(--bg-elevated);
    border-bottom: 1px solid var(--line);
    color: var(--text-normal);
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
  /* Téléphone : la phrase tient sur plusieurs lignes, le bouton passe à côté ou dessous, rien n'est rogné. */
  :global([data-mobile]) .banner {
    flex-wrap: wrap;
    height: auto;
    min-height: 32px;
    padding: 6px 16px;
  }
  :global([data-mobile]) .banner span:not(.spin) {
    flex: 1 1 200px;
  }
  :global([data-mobile]) button {
    min-height: 32px;
  }
</style>
