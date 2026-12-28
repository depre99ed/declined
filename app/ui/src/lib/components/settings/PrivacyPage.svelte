<!-- Données et confidentialité : mode fantôme et préréglage, puis chaque option à sa place unique (privacyOptions.ts). -->
<script lang="ts">
  import { vp } from "../../state/viewport.svelte";
  import { core } from "../../state/core.svelte";
  import { onboarding } from "../../state/onboarding.svelte";
  import { ui } from "../../state/ui.svelte";
  import { presetLabel } from "../../privacy/presets";
  import { askGhost, setGhost } from "../../privacy/actions";
  import { ghost as ghosting } from "../../state/ghost.svelte";
  import Button from "../ui/Button.svelte";
  import Notice from "../ui/Notice.svelte";
  import Toggle from "../ui/Toggle.svelte";
  import Section from "./Section.svelte";
  import Row from "./Row.svelte";
  import OptionRow from "./OptionRow.svelte";
  import StorageSection from "./StorageSection.svelte";
  import { GROUPS } from "./privacyOptions";
  import { getGoto } from "./settingsNav";

  const s = $derived(core.settings!);
  const goto = getGoto();
  let round = $state(0);

  async function ghost(on: boolean) {
    if (on) await askGhost();
    else await setGhost(false);
    round++;
  }
  function review() {
    ui.closeModal();
    onboarding.review = true;
  }
</script>

<Section id="fantome" title="Mode fantôme">
  <Row label="Activer le mode fantôme" text="Allume d'un coup toutes les protections, même celles qui se remarquent : adresse IP cachée, présence masquée, messages effacés partout après un jour. Tes amis voient que tu l'as activé. Quand tu le coupes, tes réglages d'avant reviennent.">
    {#snippet control()}{#key `${round}${ghosting.busy}`}<Toggle label="Mode fantôme" checked={s.ghostMode} disabled={ghosting.busy} onchange={ghost} />{/key}{/snippet}
  </Row>
  {#if ghosting.busy}<Notice>Changement en cours, le réseau se refait…</Notice>{/if}
  {#if s.wipeAfterErrors && core.security && core.security.lastBackupAt === null}
    <Notice tone="warning">Tu n'as pas de fichier de secours, et 10 mots de passe faux effacent tout. <button type="button" class="a" onclick={() => goto("account", "secours")}>Créer un fichier de secours</button></Notice>
  {/if}
  <Row label="Préréglage actuel" text="Confort, Équilibré ou Fantôme. « Personnalisé » quand tu as changé des options une par une." center>
    {#snippet control()}<span class="v">{presetLabel(s)}</span><Button variant="secondary" size="lg" onclick={review}>Revoir mes choix</Button>{/snippet}
  </Row>
</Section>

{#each GROUPS as g (g.id)}
  <Section id={g.id} title={g.title} text={g.text}>
    {#if g.page}
      {@const page = g.page}
      <Row label={g.options.map((o) => o.label).join(", ")} center>
        {#snippet control()}<Button variant="secondary" size="lg" onclick={() => goto(page.id)}>Ouvrir {page.label}</Button>{/snippet}
      </Row>
    {:else}
      {#each g.options as o (o.key)}<OptionRow option={o} />{/each}
      {#if g.id === "messages"}
        <p class="limit">L'effacement repose sur l'appli de tes interlocuteurs. Une photo d'écran ou une version modifiée de l'appli peut garder une copie.</p>
      {:else if g.id === "pc"}
        <Row label="Verrouiller maintenant" center>
          {#snippet control()}<Button variant="secondary" size="lg" onclick={() => core.backend.lock()}>Verrouiller</Button>{/snippet}
        </Row>
        <Row label={vp.mobile ? "Mot de passe de contrainte, conversations cachées" : "Mot de passe de contrainte, clé USB, conversations cachées"} center>
          {#snippet control()}<Button variant="secondary" size="lg" onclick={() => goto("security", "contrainte")}>Ouvrir Sécurité</Button>{/snippet}
        </Row>
      {/if}
    {/if}
  </Section>
{/each}

<Section id="stockage" title="Stockage" text="Les fichiers restent chiffrés ici jusqu'à ce que leur message disparaisse. Tes propres envois sont gardés pour ceux qui ne les ont pas encore."><StorageSection /></Section>

<style>
  .v {
    font-size: var(--fs-16);
    color: var(--text-normal);
  }
  .limit {
    font-size: var(--fs-14);
    line-height: calc(18px * var(--font-scale));
    color: var(--interactive-normal);
  }
  .a {
    color: var(--link);
  }
  .a:hover {
    text-decoration: underline;
  }
</style>
