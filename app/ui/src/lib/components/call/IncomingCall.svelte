<!-- Appel entrant : carte au centre, sans voile (on peut continuer à écrire). Échap refuse. -->
<script lang="ts">
  import { styleOf } from "../../decor/style.svelte";
  import { core } from "../../state/core.svelte";
  import { call } from "../../call/call.svelte";
  import { pushLayer } from "../../state/layers";
  import { tooltip } from "../../actions/tooltip";
  import { vp } from "../../state/viewport.svelte";
  import { Phone, Video, X } from "../../icons";
  import Avatar from "../ui/Avatar.svelte";

  let { dmId, fromUserId }: { dmId: string; fromUserId: string } = $props();
  const dm = $derived(core.dm(dmId));
  const group = $derived(dm?.kind === "group_dm");
  const from = $derived(core.displayName(fromUserId));
  $effect(() => pushLayer(() => call.decline()));
</script>

<div class="card" role="alertdialog" aria-labelledby="inc-t" aria-describedby="inc-s">
  <Avatar src={core.avatarUrl(fromUserId)} decor={styleOf(fromUserId)} size={vp.mobile ? 120 : 80} alt="" />
  <h2 id="inc-t" class="ellipsis">{group && dm ? core.dmTitle(dm) : from}</h2>
  <p id="inc-s">{group ? `${from} t'appelle` : "Appel entrant"}</p>
  <div class="acts">
    <button class="no" type="button" aria-label="Refuser" use:tooltip={"Refuser"} onclick={() => call.decline()}><X size={22} /></button>
    <button class="cam" type="button" aria-label="Répondre avec la caméra" use:tooltip={"Répondre avec la caméra"} onclick={() => call.accept(true)}><Video size={20} /></button>
    <button class="yes" type="button" aria-label="Répondre" use:tooltip={"Répondre"} onclick={() => call.accept(false)}><Phone size={20} fill="currentColor" /></button>
  </div>
</div>

<style>
  /* Téléphone : tout l'écran, deux grands boutons en bas. */
  :global([data-mobile]) .card {
    inset: 0;
    width: auto;
    margin: 0;
    padding: calc(var(--safe-t) + 18vh) 24px calc(var(--safe-b) + 56px);
    border: 0;
    border-radius: 0;
    background: var(--wash, none) var(--bg-app);
  }
  :global([data-mobile]) h2 {
    font-size: var(--fs-24);
    line-height: calc(30px * var(--font-scale));
  }
  :global([data-mobile]) p {
    font-size: var(--fs-16);
  }
  :global([data-mobile]) .acts {
    justify-content: space-between;
    width: 100%;
    max-width: 320px;
    margin-top: auto;
  }
  :global([data-mobile]) .acts button {
    width: 72px;
    height: 72px;
  }
  :global([data-mobile]) .no :global(svg),
  :global([data-mobile]) .cam :global(svg),
  :global([data-mobile]) .yes :global(svg) {
    width: 30px;
    height: 30px;
  }
  .card {
    position: fixed;
    left: 50%;
    top: 50%;
    z-index: 190;
    width: 240px;
    margin: -132px 0 0 -120px;
    padding: 24px 16px 16px;
    display: flex;
    flex-direction: column;
    align-items: center;
    border-radius: var(--r-12);
    border: 1px solid var(--line-menu);
    background: var(--bg-elevated);
    box-shadow: var(--shadow-high);
    animation: in var(--t-mid) var(--ease);
  }
  h2 {
    max-width: 100%;
    margin-top: 16px;
    font-size: var(--fs-20);
    font-weight: 600;
    line-height: 24px;
    color: var(--text-strong);
  }
  p {
    margin-top: 4px;
    font-size: var(--fs-14);
    color: var(--text-muted);
  }
  .acts {
    display: flex;
    gap: 16px;
    margin-top: 24px;
  }
  .acts button {
    width: 48px;
    height: 48px;
    display: flex;
    align-items: center;
    justify-content: center;
    border-radius: 50%;
    color: var(--white);
    transition: background-color var(--t-fast) var(--ease);
  }
  .no {
    background: var(--danger-strong);
  }
  .no:hover {
    background: #b52531;
  }
  .cam {
    background: var(--bg-button-secondary);
  }
  .cam:hover {
    background: var(--bg-button-secondary-hover);
  }
  .yes {
    background: #248046;
  }
  .yes:hover {
    background: #1a6535;
  }
  .acts button:focus-visible {
    border-radius: 50%;
  }
  @keyframes in {
    from {
      opacity: 0;
    }
  }
</style>
