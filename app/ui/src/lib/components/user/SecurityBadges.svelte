<!--
  Badges de sécurité propres à Declined, placés après un nom :
  - triangle « ! » : version non officielle ;
  - point d'enregistrement rouge : logiciel d'enregistrement détecté (badge différent, à dessein) ;
  - bouclier rouge : clé changée. Il se clique : c'est le chemin le plus court pour revérifier les mots.
-->
<script lang="ts">
  import type { User } from "../../api/types";
  import { tooltip } from "../../actions/tooltip";
  import { ui } from "../../state/ui.svelte";
  import { TriangleAlert, CircleDot, ShieldAlert } from "../../icons";
  import VerifyModal from "../verify/VerifyModal.svelte";
  let { user, size = 16 }: { user: Pick<User, "userId" | "official" | "recordingDetected" | "keyChanged"> | undefined | null; size?: number } = $props();
  function verify(e: Event) {
    // Le badge est souvent posé dans une ligne elle-même cliquable.
    e.preventDefault();
    e.stopPropagation();
    if (user) ui.openModal(VerifyModal, { mode: "reverify", userId: user.userId });
  }
</script>

{#if user?.keyChanged}
  <span
    class="badge key"
    role="button"
    tabindex="0"
    aria-label="Clé changée : revérifier les mots"
    use:tooltip={"Clé changée : clique pour revérifier les mots"}
    onclick={verify}
    onkeydown={(e) => (e.key === "Enter" || e.key === " ") && verify(e)}
  >
    <ShieldAlert size={size} strokeWidth={2.25} />
  </span>
{/if}
{#if user && !user.official}
  <span
    class="badge unofficial"
    role="img"
    tabindex="0"
    aria-label="Version non officielle"
    use:tooltip={"Version non officielle : l'effacement et la protection contre les captures ne sont pas garantis chez cette personne"}
  >
    <TriangleAlert size={size} strokeWidth={2.25} />
  </span>
{/if}
{#if user?.recordingDetected}
  <span class="badge rec" role="img" tabindex="0" aria-label="Logiciel d'enregistrement détecté" use:tooltip={"Logiciel d'enregistrement détecté chez cette personne"}>
    <CircleDot size={size} strokeWidth={2.25} />
  </span>
{/if}

<style>
  .badge {
    display: inline-flex;
    align-items: center;
    vertical-align: middle;
    flex: none;
    margin-left: 4px;
    border-radius: var(--r-4);
    cursor: help;
  }
  .unofficial {
    color: var(--warning);
  }
  .rec,
  .key {
    color: var(--danger);
  }
  .key {
    cursor: pointer;
  }
</style>
