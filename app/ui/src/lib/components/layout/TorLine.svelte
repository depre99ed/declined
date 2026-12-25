<!-- Ligne discrète sous la barre de titre : connexion à Tor en arrière-plan, puis proposition de cacher son usage. -->
<script lang="ts">
  import { core } from "../../state/core.svelte";
  import { openUserSettings } from "../../open";
  import { LoaderCircle, TriangleAlert } from "../../icons";
  const tor = $derived(core.settings?.torEnabled ? core.tor.status : "off");
</script>

{#if tor === "connecting"}
  <div class="line" role="status"><span class="spin"><LoaderCircle size={14} /></span><span>Connexion à Tor…</span></div>
{:else if tor === "failed"}
  <div class="line" role="status">
    <span class="warn"><TriangleAlert size={14} /></span><span>Tor ne répond pas : tes messages attendent.</span>
    <button type="button" onclick={() => openUserSettings("network", "tor")}>Voir pourquoi</button>
  </div>
{:else if core.torHint}
  <div class="line" role="note">
    <span>Ton fournisseur d'accès voit que tu utilises Tor. Tu peux aussi le cacher.</span>
    <button type="button" onclick={() => ((core.torHint = false), openUserSettings("network", "tor"))}>Configurer</button>
    <button type="button" class="later" onclick={() => (core.torHint = false)}>Plus tard</button>
  </div>
{/if}

<style>
  .line {
    flex: none;
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 8px;
    height: 24px;
    padding: 0 16px;
    font-size: var(--fs-12);
    font-weight: 500;
    color: var(--interactive-normal);
    animation: in var(--t-mid) var(--ease);
  }
  .spin {
    display: flex;
    animation: rot 1s linear infinite;
  }
  .warn {
    display: flex;
    color: var(--warning);
  }
  button {
    color: var(--link);
    border-radius: var(--r-4);
  }
  button:hover {
    text-decoration: underline;
  }
  .later {
    color: var(--interactive-normal);
  }
  @keyframes rot {
    to {
      transform: rotate(360deg);
    }
  }
  @keyframes in {
    from {
      opacity: 0;
    }
  }
  :global([data-mobile]) .line {
    flex-wrap: wrap;
    height: auto;
    min-height: 24px;
    padding: 4px 16px;
  }
</style>
