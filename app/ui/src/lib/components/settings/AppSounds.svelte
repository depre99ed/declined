<!-- Sons de l'appli : écouter, remplacer par un fichier à soi, revenir au nôtre. -->
<script lang="ts">
  import { words } from "../../util/words";
  import type { CueName } from "../../api/types";
  import { core, errorText } from "../../state/core.svelte";
  import { cues } from "../../state/cues.svelte";
  import { ui } from "../../state/ui.svelte";
  import { sounds } from "../../call/sounds";
  import { readSound } from "../../audio/importSound";
  import { tooltip } from "../../actions/tooltip";
  import { Pause, Play, RotateCcw } from "../../icons";
  import Button from "../ui/Button.svelte";
  import SoundModal from "../server/settings/SoundModal.svelte";

  const GROUPS: { title: string; list: [CueName, string][] }[] = [
    { title: "Messages", list: [["message", "Message privé"], ["mention", "Mention"], ["friend", "Demande d'ami"]] },
    { title: "Appels", list: [["ring_in", "Appel entrant"], ["ring_out", "Appel sortant"], ["join", "Arrivée en vocal"], ["leave", "Départ du vocal"], ["hangup", "Raccrocher"]] },
    { title: "Micro, casque et partage", list: [["mute", "Micro coupé"], ["unmute", "Micro rétabli"], ["deafen", "Casque coupé"], ["undeafen", "Casque rétabli"], ["stream_start", "Début du partage"], ["stream_stop", "Fin du partage"]] },
    { title: "Appli", list: [["launch", "Ouverture"], ["unlock", "Déverrouillage"], ["lock", "Verrouillage"]] },
  ];
  /** Mêmes limites que le cœur (engine/sounds.rs). */
  const maxMs = (c: CueName) => (c === "ring_in" || c === "ring_out" ? 30_000 : c === "launch" ? 10_000 : 5_000);

  let input = $state<HTMLInputElement>();
  let target: { id: CueName; label: string; maxMs: number } | null = null;
  let playing = $state<CueName | null>(null);
  let halt: (() => void) | null = null;

  function stop() {
    halt?.();
    halt = null;
    playing = null;
  }
  function listen(c: CueName) {
    const same = playing === c;
    stop();
    if (same) return;
    sounds.setSink(core.settings?.outputDeviceId ?? null);
    sounds.volume = core.settings?.outputVolume ?? 1;
    playing = c;
    halt = sounds.hear(c, () => playing === c && ((playing = null), (halt = null)));
  }
  function choose(id: CueName, label: string) {
    stop();
    target = { id, label, maxMs: maxMs(id) };
    input?.click();
  }
  async function open(file: File | undefined) {
    if (!file || !target) return;
    try {
      ui.openModal(SoundModal, { cue: target, source: await readSound(file) });
    } catch (e) {
      ui.toast("error", e instanceof Error ? e.message : errorText(e));
    }
  }
  $effect(() => stop);
</script>

<input
  bind:this={input}
  class="sr-only"
  type="file"
  accept="audio/*,.ogg,.opus,.mp3,.wav,.flac,.m4a"
  tabindex="-1"
  aria-hidden="true"
  onchange={(e) => {
    void open(e.currentTarget.files?.[0]);
    e.currentTarget.value = "";
  }}
/>
<p class="lead">Remplace n'importe quel son par un fichier à toi : MP3, WAV, OGG, FLAC ou M4A. Toi seul entends tes sons, et ils restent chiffrés sur {words.yours}.</p>
{#each GROUPS as g (g.title)}
  <h3>{g.title}</h3>
  <ul>
    {#each g.list as [id, label] (id)}
      <li class="cue">
        <button type="button" class="ic" aria-label={playing === id ? `Arrêter ${label}` : `Écouter ${label}`} use:tooltip={playing === id ? "Arrêter" : "Écouter"} onclick={() => listen(id)}>
          {#if playing === id}<Pause size={18} />{:else}<Play size={18} />{/if}
        </button>
        <span class="name">{label}</span>
        <span class="file ellipsis">{cues.names[id] ?? "Son de Declined"}</span>
        {#if cues.names[id]}
          <button
            type="button"
            class="ic"
            aria-label="Remettre le son de Declined pour {label}"
            use:tooltip={"Remettre le son de Declined"}
            onclick={() => {
              stop();
              cues.reset(id).catch((e) => ui.toast("error", errorText(e)));
            }}><RotateCcw size={18} /></button
          >
        {:else}<span></span>{/if}
        <Button variant="secondary" size="sm" onclick={() => choose(id, label)}><span class="sr-only">{label} : </span>Choisir un fichier</Button>
      </li>
    {/each}
  </ul>
{/each}

<style>
  .lead {
    font-size: var(--fs-14);
    line-height: calc(20px * var(--font-scale));
    color: var(--interactive-normal);
  }
  h3 {
    margin: 24px 0 4px;
    font-size: var(--fs-14);
    font-weight: 500;
    color: var(--interactive-normal);
  }
  li {
    display: grid;
    grid-template-columns: 32px minmax(120px, 1fr) minmax(0, 1fr) 32px auto;
    align-items: center;
    gap: 12px;
    min-height: 48px;
    border-bottom: 1px solid var(--line-soft);
    font-size: var(--fs-14);
  }
  .name {
    font-weight: 500;
    color: var(--text-strong);
  }
  .file {
    color: var(--interactive-normal);
  }
  .ic {
    width: 32px;
    height: 32px;
    display: flex;
    align-items: center;
    justify-content: center;
    border-radius: var(--r-8);
    color: var(--interactive-normal);
  }
  .ic:hover {
    color: var(--interactive-hover);
    background: var(--bg-nav-hover);
  }
</style>
