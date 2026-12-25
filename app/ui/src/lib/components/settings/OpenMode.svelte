<!-- Téléphone : comment Declined s'ouvre. Changer demande toujours le mot de passe. -->
<script lang="ts">
  import type { OpenMode, PhoneState } from "../../api/types";
  import { core } from "../../state/core.svelte";
  import { ui } from "../../state/ui.svelte";
  import RadioRow from "./RadioRow.svelte";
  import OpenModeModal from "../privacy/OpenModeModal.svelte";

  let phone = $state<PhoneState | null>(null);
  let round = $state(0); // remet le choix en place si la personne renonce
  const read = async () => {
    phone = await core.backend.phoneState().catch(() => null);
    round++;
  };
  $effect(() => void read());

  const ghost = $derived(!!core.settings?.ghostMode);
  const options = $derived<{ value: OpenMode; label: string; text: string }[]>([
    { value: "password", label: "Mot de passe", text: "Demandé à chaque ouverture. Le plus sûr." },
    {
      value: "fingerprint",
      label: "Empreinte",
      text:
        phone?.fingerprint === "missing"
          ? "Ce téléphone n'a pas de lecteur d'empreinte assez sûr."
          : phone?.fingerprint === "none"
            ? "Enregistre d'abord une empreinte dans les réglages d'Android."
            : "La clé de ton coffre est gardée par la puce du téléphone et ne sert qu'avec ton doigt. Ton mot de passe est redemandé tous les trois jours et après un redémarrage.",
    },
    { value: "none", label: "Rien", text: "Declined s'ouvre directement, et se rouvre seule après un redémarrage pour recevoir tes messages. Qui a ton téléphone déverrouillé lit tout." },
  ]);

  function pick(mode: OpenMode) {
    if (!phone || mode === phone.openMode) return;
    if (mode === "fingerprint" && phone.fingerprint !== "ready") return void round++;
    ui.openModal(OpenModeModal, { mode, ondone: read });
  }
</script>

{#if ghost}<p class="ghost">En mode fantôme, seul le mot de passe ouvre Declined : on peut forcer un doigt, pas un mot de passe.</p>{/if}
{#key round}<RadioRow label="Ouverture de Declined" value={phone?.openMode ?? "password"} {options} disabled={!phone || ghost} onchange={pick} />{/key}

<style>
  .ghost {
    font-size: var(--fs-14);
    line-height: calc(20px * var(--font-scale));
    color: var(--interactive-normal);
  }
</style>
