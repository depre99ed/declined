<!-- Téléphone : ce qui pourrait lire Declined ici, et l'état du téléphone lui-même. Information seulement, rien n'est bloqué. -->
<script lang="ts">
  import type { PhoneWatch } from "../../api/types";
  import { core } from "../../state/core.svelte";
  import { Check, TriangleAlert } from "../../icons";
  import Row from "./Row.svelte";

  let { onread }: { onread?: (w: PhoneWatch | null) => void } = $props();
  let w = $state<PhoneWatch | null>(null);
  $effect(() => {
    const read = async () => {
      w = await core.backend.phoneWatch().catch(() => null);
      onread?.(w);
    };
    void read();
    const back = () => !document.hidden && void read(); // retour des réglages d'Android
    document.addEventListener("visibilitychange", back);
    return () => document.removeEventListener("visibilitychange", back);
  });
  const readers = $derived(w?.accessibility.filter((s) => !s.trusted).map((s) => s.name) ?? []);
  const tools = $derived(w?.accessibility.filter((s) => s.trusted).map((s) => s.name) ?? []);
  const builtin = $derived(w?.builtinListeners ?? []);
  const recording = $derived(core.security?.recordingSoftware ?? []);
  const old = $derived(w?.patchDays != null && w.patchDays > 180);
</script>

{#snippet verdict(ok: boolean, text: string)}
  <span class={["state", ok ? "ok" : "warn"]}>
    {#if ok}<Check size={16} strokeWidth={2.5} />{:else}<TriangleAlert size={16} />{/if}
    {text}
  </span>
{/snippet}

{#if w}
  <Row
    label="Applis qui lisent l'écran"
    text={"Les services d'accessibilité voient tout ce qui s'affiche : les logiciels espions passent par là." + (tools.length ? ` Reconnus comme outils : ${tools.join(", ")}.` : "") + " L'alerte se règle dans Données et confidentialité."}
  >
    {#snippet control()}{@render verdict(!readers.length, readers.length ? readers.join(", ") : "Aucune détectée")}{/snippet}
  </Row>
  <Row label="Applis qui lisent tes notifications" text="Elles reçoivent une copie de chaque notification. Pour ne rien leur laisser, active « Notifications discrètes » dans Données et confidentialité.">
    {#snippet control()}{@render verdict(!w!.listeners.length, w!.listeners.length ? w!.listeners.join(", ") : "Aucune détectée")}{/snippet}
  </Row>
  {#if builtin.length}
    <Row label="Livrées avec le téléphone" text="Celles-ci lisent aussi tes notifications, pour une montre ou un ordinateur relié par exemple. C'est courant, mais bon à savoir.">
      {#snippet control()}<span class="state">{builtin.join(", ")}</span>{/snippet}
    </Row>
  {/if}
  {#if recording.length}
    <Row label="Enregistrement de l'écran" text="Declined y apparaît en noir, mais ta voix peut être enregistrée. Tes interlocuteurs en sont prévenus.">
      {#snippet control()}{@render verdict(false, "En cours")}{/snippet}
    </Row>
  {/if}
  <Row label="Clavier" text="Ton clavier voit tout ce que tu tapes, ici comme ailleurs. Declined lui demande de ne rien retenir, sans pouvoir le vérifier.">
    {#snippet control()}<span class="state">{w!.keyboard ?? "Inconnu"}</span>{/snippet}
  </Row>
  <Row label="Verrouillage du téléphone" text="Sans code ni empreinte sur le téléphone, qui le prend en main n'a plus que le verrouillage de Declined à passer.">
    {#snippet control()}{@render verdict(w!.screenLock, w!.screenLock ? "Actif" : "Aucun")}{/snippet}
  </Row>
  <Row label="Système" text="Un téléphone rooté, ou dont le démarrage est déverrouillé, ne protège plus les applis les unes des autres.">
    {#snippet control()}{@render verdict(!w!.rooted && w!.unlocked !== true, w!.rooted ? "Rooté" : w!.unlocked === true ? "Démarrage déverrouillé" : w!.unlocked === null ? "Rien d'anormal détecté" : "Intact")}{/snippet}
  </Row>
  <Row label="Correctifs de sécurité" text="Ceux d'Android, installés avec les mises à jour du téléphone.">
    {#snippet control()}{@render verdict(!old && w!.patchDays !== null, w!.patchDays === null ? "Date inconnue" : w!.patchDays <= 31 ? "À jour" : `Datent de ${Math.round(w!.patchDays / 30)} mois`)}{/snippet}
  </Row>
{/if}

<style>
  .state {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: var(--fs-16);
    line-height: calc(20px * var(--font-scale));
    color: var(--text-normal);
  }
  .ok :global(svg) {
    color: var(--success);
  }
  .warn :global(svg) {
    color: var(--warning);
  }
</style>
