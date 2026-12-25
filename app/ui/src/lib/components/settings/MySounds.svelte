<!-- « Mes sons » : ajouter, écouter, renommer, supprimer, et choisir son son d'entrée. -->
<script lang="ts">
  import { words } from "../../util/words";
  import type { MySound } from "../../api/types";
  import { core } from "../../state/core.svelte";
  import { ui } from "../../state/ui.svelte";
  import { MAX_MY_SOUNDS, mySounds } from "../../state/mySounds.svelte";
  import { board, mineSounds } from "../../call/soundboard.svelte";
  import { tooltip } from "../../actions/tooltip";
  import { Pause, Pencil, Play, Trash2 } from "../../icons";
  import Button from "../ui/Button.svelte";
  import ConfirmModal from "../ui/ConfirmModal.svelte";
  import Select from "../ui/Select.svelte";
  import Toggle from "../ui/Toggle.svelte";
  import Row from "./Row.svelte";
  import EditSoundModal from "../sounds/EditSoundModal.svelte";
  import { addMySound } from "../sounds/pick";

  const s = $derived(core.settings!);
  const list = $derived(mineSounds().map((b, i) => ({ b, m: mySounds.list[i] })));
  const entry = $derived([{ value: null as string | null, label: "Aucun" }, ...mySounds.list.map((m) => ({ value: m.id as string | null, label: m.name }))]);
  const remove = (m: MySound) =>
    ui.openModal(ConfirmModal, {
      title: `Supprimer « ${m.name} »`,
      text: `Ce son est effacé de ${words.here}.`,
      confirm: "Supprimer",
      danger: true,
      onconfirm: () => mySounds.remove(m.id),
    });
  $effect(() => () => board.silence());
</script>

<div class="head">
  <Button variant="secondary" onclick={addMySound} disabled={mySounds.list.length >= MAX_MY_SOUNDS}>Ajouter un son</Button>
  <span class="count tabular">{mySounds.list.length} / {MAX_MY_SOUNDS}</span>
</div>
{#if list.length}
  <ul>
    {#each list as { b, m } (b.id)}
      <li>
        <button type="button" class="ic" aria-label={board.preview === b.id ? `Arrêter ${m.name}` : `Écouter ${m.name}`} use:tooltip={"Écouter pour toi seulement"} onclick={() => board.listen(b)}>
          {#if board.preview === b.id}<Pause size={18} />{:else}<Play size={18} />{/if}
        </button>
        <span class="name"><span class="emoji" aria-hidden="true">{b.emoji}</span><span class="ellipsis">{m.name}</span></span>
        <span class="vol tabular">{m.volume} %</span>
        <button type="button" class="ic" aria-label="Modifier {m.name}" use:tooltip={"Modifier"} onclick={() => ui.openModal(EditSoundModal, { sound: m })}><Pencil size={18} /></button>
        <button type="button" class="ic del" aria-label="Supprimer {m.name}" use:tooltip={"Supprimer"} onclick={() => remove(m)}><Trash2 size={18} /></button>
      </li>
    {/each}
  </ul>
{:else}
  <p class="none">Aucun son pour l'instant. Ajoute un MP3, un WAV ou un OGG : tu pourras le jouer dans n'importe quel appel.</p>
{/if}

<Row label="Son d'entrée" text="Joué tout seul quand tu entres dans un salon vocal d'un serveur. Il ne part pas si ton micro ou ton casque est coupé.">
  {#snippet control()}<div class="sel"><Select label="Son d'entrée" value={s.entranceSound} options={entry} onchange={(v) => core.setSettings({ entranceSound: v })} /></div>{/snippet}
</Row>
<Row label="Entendre les sons d'entrée des autres" text="Coupé, ils ne sont même pas téléchargés.">
  {#snippet control()}<Toggle label="Entendre les sons d'entrée des autres" checked={s.hearEntrySounds} onchange={(v) => core.setSettings({ hearEntrySounds: v })} />{/snippet}
</Row>

<style>
  .head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
  }
  .count {
    font-size: var(--fs-14);
    color: var(--text-muted);
  }
  li {
    display: grid;
    grid-template-columns: 32px minmax(0, 1fr) 56px 32px 32px;
    align-items: center;
    gap: 12px;
    min-height: 48px;
    border-bottom: 1px solid var(--line-soft);
    font-size: var(--fs-14);
  }
  .name {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
    color: var(--text-strong);
  }
  .emoji {
    flex: none;
    font-size: 18px;
    line-height: 1;
  }
  .vol {
    color: var(--interactive-normal);
    text-align: right;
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
  .del:hover {
    color: var(--danger-text);
  }
  .none {
    font-size: var(--fs-14);
    line-height: calc(20px * var(--font-scale));
    color: var(--text-muted);
  }
  .sel {
    width: 220px;
  }
</style>
