<!-- Liaisons réelles, relues toutes les deux secondes tant que la page est ouverte. -->
<script lang="ts">
  import { words } from "../../util/words";
  import type { Diagnostics } from "../../api/types";
  import { core } from "../../state/core.svelte";
  import { copyText } from "../../util/clipboard";
  import { fileSize } from "../../util/format";
  import Avatar from "../ui/Avatar.svelte";
  import Button from "../ui/Button.svelte";

  let d = $state.raw<Diagnostics | null>(null);
  let failed = $state(false);
  $effect(() => {
    let live = true;
    const read = () =>
      core.backend.getDiagnostics().then(
        (v) => live && ((d = v), (failed = false)),
        () => live && (failed = true),
      );
    void read();
    const t = setInterval(read, 2000);
    return () => {
      live = false;
      clearInterval(t);
    };
  });
  const PATH = { direct: "En direct", relay: "Par un relais", tor: "Par Tor", other: "Autre" };
  const age = (s: number) => (s < 3600 ? `${Math.floor(s / 60)} min` : `${Math.floor(s / 3600)} h ${Math.floor((s % 3600) / 60)} min`);
  const policy = $derived(!d ? "" : d.hidden ? "Adresse IP cachée : tout passe par ton relais" : d.tor ? "Tor pour se trouver, puis en direct quand c'est possible" : d.homeRelays.length ? "En direct quand c'est possible, sinon par ton relais" : "Sans relais : réseau de la maison seulement");
</script>

{#if failed}<p class="none">Le réseau ne répond pas pour l'instant.</p>{/if}
{#if d}
  {#if d.people.length}
    <div role="table" aria-label="Liaisons">
      <div class="tr th" role="row"><span role="columnheader">Personne</span><span role="columnheader">Chemin</span><span role="columnheader">Aller-retour</span><span role="columnheader">En attente</span></div>
      {#each d.people as p (p.userId)}
        <div class="tr" role="row">
          <span class="who" role="cell"><Avatar src={core.avatarUrl(p.userId)} size={24} alt="" /><span class="ellipsis">{core.displayName(p.userId)}</span></span>
          <span role="cell" class="path"><span>{p.path ? PATH[p.path] : "Non connecté"}</span>{#if p.address}<span class="addr ellipsis selectable" title={p.address}>{p.address}</span>{/if}</span>
          <span role="cell" class="tabular">{p.rttMs === null ? "" : `${p.rttMs} ms`}</span>
          <span role="cell" class="tabular">{p.waiting || p.deposited ? `${p.waiting} ici, ${p.deposited} sur le relais` : "Rien"}</span>
        </div>
      {/each}
    </div>
  {:else}<p class="none">Aucun ami pour l'instant.</p>{/if}
  <dl>
    <dt>Règle actuelle</dt><dd>{policy}</dd>
    <dt>Relais utilisé</dt><dd class="selectable">{d.homeRelays.join(", ") || "Aucun"}</dd>
    <dt>Adresses de {words.here}</dt><dd class="selectable">{d.localAddresses.join(", ") || "Aucune"}</dd>
    <dt>Ports ouverts</dt><dd class="selectable">{d.sockets.join(", ")}</dd>
    <dt>Identifiant de cet appareil</dt><dd class="mono selectable">{d.deviceId}</dd>
    <dt>Ouverte depuis</dt><dd>{age(d.uptimeSeconds)}</dd>
    <dt>Place sur le disque</dt><dd>{fileSize(d.databaseBytes)} de messages, {fileSize(d.filesBytes)} de fichiers, tout chiffré</dd>
  </dl>
  <Button variant="secondary" onclick={() => copyText(JSON.stringify(d, null, 2))}>Copier en JSON</Button>
{/if}

<style>
  .tr {
    display: grid;
    grid-template-columns: minmax(0, 1.2fr) minmax(0, 1.6fr) 96px 132px;
    align-items: center;
    gap: 12px;
    min-height: 48px;
    border-bottom: 1px solid var(--line-soft);
    font-size: var(--fs-14);
  }
  .th {
    min-height: 32px;
    color: var(--interactive-normal);
    font-weight: 500;
  }
  .who {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
    font-weight: 500;
  }
  .path {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }
  .addr {
    font-size: var(--fs-12);
    color: var(--interactive-normal);
  }
  dl {
    display: grid;
    grid-template-columns: 200px minmax(0, 1fr);
    gap: 8px 16px;
    margin: 24px 0;
    font-size: var(--fs-14);
    line-height: calc(20px * var(--font-scale));
  }
  dt {
    color: var(--interactive-normal);
  }
  dd {
    margin: 0;
    overflow-wrap: anywhere;
  }
  .none {
    font-size: var(--fs-14);
    color: var(--interactive-normal);
  }
  .mono {
    font-family: var(--font-mono, monospace);
    font-size: var(--fs-12);
  }
</style>
