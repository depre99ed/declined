<!--
  Questionnaire de confidentialité : premier lancement, puis « Revoir mes choix » dans les paramètres.
  Deux clics suffisent (un préréglage, Terminer). « Régler en détail » passe toutes les options par petits groupes ;
  chaque réglage est enregistré tout de suite, on peut donc revenir en arrière ou s'arrêter à tout moment.
-->
<script lang="ts">
  import { vp } from "../../state/viewport.svelte";
  import type { PresetId } from "../../api/types";
  import { core } from "../../state/core.svelte";
  import { ui } from "../../state/ui.svelte";
  import { currentPreset, PRESETS } from "../../privacy/presets";
  import { choosePreset } from "../../privacy/actions";
  import AuthShell from "../auth/AuthShell.svelte";
  import Button from "../ui/Button.svelte";
  import OptionRow from "../settings/OptionRow.svelte";
  import Row from "../settings/Row.svelte";
  import { GROUPS, UPDATE_OPTION } from "../settings/privacyOptions";
  import DuressModal from "./DuressModal.svelte";
  import UsbModal from "./UsbModal.svelte";

  let { ondone }: { ondone: () => void } = $props();
  const name = $props.id();
  // -1 : choix du préréglage ; 0 à n-1 : un groupe ; n : propositions de fin.
  let step = $state(-1);
  let applied = $state<PresetId | null>(currentPreset(core.settings!));
  // svelte-ignore state_referenced_locally
  let chosen = $state<PresetId | null>(applied);
  let busy = $state(false);

  const group = $derived(GROUPS[step]);
  const custom = $derived(currentPreset(core.settings!) === null);

  /** Applique le préréglage choisi, sauf s'il l'est déjà : les options changées une par une sont gardées. */
  async function apply(): Promise<boolean> {
    if (!chosen || chosen === applied) return true;
    busy = true;
    const ok = await choosePreset(chosen);
    busy = false;
    if (ok) applied = chosen;
    return ok;
  }
  async function finish() {
    if (await apply()) ondone();
  }
  async function detail() {
    if (await apply()) step = 0;
  }
</script>

{#snippet bar()}
  <div class="steps" role="progressbar" aria-label="Avancement" aria-valuemin="1" aria-valuemax={GROUPS.length} aria-valuenow={step + 1}>
    {#each GROUPS as g, i (g.id)}<span class:on={i <= step}></span>{/each}
  </div>
{/snippet}

{#if step === -1}
  <AuthShell title="Ta confidentialité" text="Tout est chiffré dans les trois cas. Choisis ce que Declined cache en plus : tu pourras changer d'avis dans les paramètres." width={920}>
    <div class="cards" role="radiogroup" aria-label="Préréglage">
      {#each PRESETS as p (p.id)}
        <label class="card">
          <input type="radio" {name} value={p.id} checked={chosen === p.id} disabled={busy} onchange={() => ((chosen = p.id), (applied = custom ? null : applied))} />
          <span class="head"><span class="dot" aria-hidden="true"></span><span class="t">{p.label}</span></span>
          <span class="gain">{p.gain}</span>
          <span class="cost">{p.cost}</span>
        </label>
      {/each}
    </div>
    <p class="note">
      {#if custom}Tes réglages actuels sont personnalisés. Choisir un préréglage les remplace.{:else}Le mode fantôme prévient aussi tes amis, pour qu'ils puissent faire pareil.{/if}
    </p>
    <div class="actions sticky">
      <Button variant="ghost" size="lg" disabled={busy} onclick={ondone}>Passer</Button>
      <span class="grow"></span>
      <Button variant="secondary" size="lg" disabled={busy} onclick={detail}>Régler en détail</Button>
      <Button size="lg" loading={busy} onclick={finish}>Terminer</Button>
    </div>
  </AuthShell>
{:else if group}
  <AuthShell title={group.title} text={group.text} back={() => step--} width={696} top>
    {@render bar()}
    <div class="rows">
      {#each group.options as o (o.key)}<OptionRow option={o} />{/each}
      {#if group.id === "reseau"}<OptionRow option={UPDATE_OPTION} />{/if}
    </div>
    <div class="actions sticky">
      <Button variant="ghost" size="lg" onclick={ondone}>Passer la suite</Button>
      <span class="grow"></span>
      <span class="n tabular">{step + 1} sur {GROUPS.length}</span>
      <Button size="lg" onclick={() => step++}>Suivant</Button>
    </div>
  </AuthShell>
{:else}
  <AuthShell title="C'est réglé" text={vp.mobile ? "Une protection de plus existe. Elle peut attendre : tu la retrouveras dans Paramètres, Sécurité." : "Deux protections de plus existent. Elles demandent un peu d'organisation, et peuvent attendre : tu les retrouveras dans Paramètres, Sécurité."} back={() => step--} width={696} top>
    <div class="rows">
      <Row label="Mot de passe de contrainte" text="Si on te force à ouvrir Declined, ce deuxième mot de passe efface tout et ouvre une appli vide." center>
        {#snippet control()}
          {#if core.protection?.duress}<span class="ok">Défini</span>{:else}<Button variant="secondary" size="lg" onclick={() => ui.openModal(DuressModal, {})}>Définir</Button>{/if}
        {/snippet}
      </Row>
      {#if !vp.mobile}
      <Row label="Clé USB" text="Declined ne s'ouvre qu'avec ton mot de passe et une clé USB branchée." center>
        {#snippet control()}
          {#if core.protection?.usbKey}<span class="ok">Configurée</span>{:else}<Button variant="secondary" size="lg" onclick={() => ui.openModal(UsbModal, {})}>Configurer</Button>{/if}
        {/snippet}
      </Row>
      {/if}
    </div>
    <div class="actions">
      <span class="grow"></span>
      <Button size="lg" onclick={ondone}>Terminer</Button>
    </div>
  </AuthShell>
{/if}

<style>
  .cards {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: 16px;
    margin-top: 24px;
  }
  .card {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 16px;
    border: 1px solid var(--line-input);
    border-radius: var(--r-8);
    font-size: var(--fs-14);
    line-height: calc(20px * var(--font-scale));
    cursor: pointer;
    transition:
      border-color var(--t-fast) var(--ease),
      background-color var(--t-fast) var(--ease);
  }
  .card:hover {
    background: var(--bg-hover);
  }
  .card:has(input:checked) {
    border-color: var(--accent);
    background: var(--bg-hover);
  }
  .card:has(input:focus-visible) {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }
  input {
    position: absolute;
    opacity: 0;
    width: 1px;
    height: 1px;
  }
  .head {
    display: flex;
    align-items: center;
    gap: 12px;
  }
  .dot {
    flex: none;
    width: 20px;
    height: 20px;
    border-radius: 50%;
    border: 1px solid var(--text-faint);
  }
  input:checked + .head .dot {
    border: 6px solid var(--accent);
    background: var(--white);
  }
  .t {
    font-size: var(--fs-16);
    font-weight: 600;
    color: var(--text-strong);
  }
  .gain {
    color: var(--text-normal);
  }
  .cost {
    margin-top: auto;
    color: var(--text-muted);
  }
  .note {
    margin-top: 16px;
    font-size: var(--fs-14);
    line-height: calc(18px * var(--font-scale));
    color: var(--text-muted);
  }
  .steps {
    display: flex;
    gap: 4px;
    margin-top: 24px;
  }
  .steps span {
    flex: 1;
    height: 4px;
    border-radius: 2px;
    background: var(--interactive-muted);
    transition: background-color var(--t-mid) var(--ease);
  }
  .steps .on {
    background: var(--interactive-hover);
  }
  .rows {
    display: flex;
    flex-direction: column;
    gap: 24px;
    margin-top: 32px;
  }
  .actions {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-top: 32px;
  }
  /* Les boutons restent visibles sur une petite fenêtre, même quand le groupe est long. */
  .sticky {
    position: sticky;
    /* Jusqu'au bord de la fenêtre, marge basse du cadre comprise. */
    bottom: -56px;
    padding: 16px 0 24px;
    margin-top: 16px;
    background: var(--wash, none) var(--bg-app);
    border-top: 1px solid var(--line);
  }
  .actions :global(.ghost:first-child) {
    margin-left: -16px;
  }
  .grow {
    flex: 1;
  }
  .n {
    margin-right: 8px;
    font-size: var(--fs-14);
    color: var(--text-muted);
  }
  .ok {
    font-size: var(--fs-16);
    color: var(--text-normal);
  }
  /* Téléphone : les préréglages l'un sous l'autre, à la hauteur de leur texte ; les boutons restent au bas de l'écran. */
  :global([data-mobile]) .cards {
    grid-template-columns: 1fr;
    gap: 8px;
    margin-top: 16px;
  }
  :global([data-mobile]) .cost {
    margin-top: 0;
  }
  :global([data-mobile]) .actions {
    flex-wrap: wrap;
  }
  :global([data-mobile]) .sticky {
    bottom: calc(-24px - var(--safe-b));
    padding-bottom: calc(12px + var(--safe-b));
  }
</style>
