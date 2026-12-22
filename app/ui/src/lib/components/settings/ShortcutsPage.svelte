<script lang="ts">
  import { core } from "../../state/core.svelte";
  import { comboLabel } from "../../util/keys";
  import Section from "./Section.svelte";
  import Row from "./Row.svelte";
  import KeyRecorder from "./KeyRecorder.svelte";
  const s = $derived(core.settings!);
  const list: [string, string[]][] = [
    ["Rechercher ou lancer une conversation", ["Ctrl", "K"]],
    ["Salon ou conversation d'avant", ["Alt", "Haut"]],
    ["Salon ou conversation d'après", ["Alt", "Bas"]],
    ["Non-lu précédent", ["Alt", "Maj", "Haut"]],
    ["Non-lu suivant", ["Alt", "Maj", "Bas"]],
    ["Marquer comme lu", ["Échap"]],
    ["Couper ou réactiver le micro", ["Ctrl", "Maj", "M"]],
    ["Couper ou réactiver le son", ["Ctrl", "Maj", "D"]],
    ["Page précédente", ["Alt", "Gauche"]],
    ["Page suivante", ["Alt", "Droite"]],
    ["Envoyer le message", ["Entrée"]],
    ["Aller à la ligne", ["Maj", "Entrée"]],
    ["Modifier ton dernier message", ["Haut"]],
    ["Fermer une fenêtre ou annuler", ["Échap"]],
  ];
</script>

<Section id="raccourcis" title="Raccourcis clavier">
  <Row label="Effacement d'urgence" text="Agit immédiatement, sans confirmation. Détail dans Sécurité." stack>
    {#snippet control()}<KeyRecorder label="Raccourci d'effacement" value={s.panicHotkey} minModifiers={2} onchange={(v) => core.setSettings({ panicHotkey: v })} />{/snippet}
  </Row>
  {#if s.pushToTalk}
    <Row label="Appuyer pour parler" stack>
      {#snippet control()}<KeyRecorder label="Touche pour parler" value={s.pushToTalkKey} onchange={(v) => core.setSettings({ pushToTalkKey: v })} />{/snippet}
    </Row>
  {/if}
  <dl>
    {#each list as [name, keys] (name)}
      <div>
        <dt>{name}</dt>
        <dd aria-label={comboLabel(keys.join("+"))}>{#each keys as k (k)}<kbd>{k}</kbd>{/each}</dd>
      </div>
    {/each}
  </dl>
</Section>

<style>
  dl {
    margin: 0;
  }
  dl div {
    display: flex;
    align-items: center;
    justify-content: space-between;
    min-height: 48px;
    border-top: 1px solid var(--line);
  }
  dt {
    font-size: var(--fs-16);
  }
  dd {
    display: flex;
    gap: 4px;
    margin: 0;
  }
  kbd {
    min-width: 24px;
    padding: 0 8px;
    border-radius: var(--r-4);
    border: 1px solid var(--line-button);
    background: var(--bg-button-secondary);
    font-family: inherit;
    font-size: var(--fs-12);
    font-weight: 500;
    line-height: calc(22px * var(--font-scale));
    text-align: center;
  }
</style>
