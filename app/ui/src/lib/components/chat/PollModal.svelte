<!-- Créer un sondage : question, deux à dix réponses, durée, une ou plusieurs réponses permises. -->
<script lang="ts">
  import { tick } from "svelte";
  import { core, errorText } from "../../state/core.svelte";
  import { ui } from "../../state/ui.svelte";
  import { tooltip } from "../../actions/tooltip";
  import { Plus, Trash2 } from "../../icons";
  import Modal from "../ui/Modal.svelte";
  import Button from "../ui/Button.svelte";
  import Checkbox from "../ui/Checkbox.svelte";
  import Select from "../ui/Select.svelte";
  import TextInput from "../ui/TextInput.svelte";

  let { channelId, onclose }: { channelId: string; onclose: () => void } = $props();
  const MAX = 10;
  const HOURS: { value: number | null; label: string }[] = [
    { value: 1, label: "1 heure" },
    { value: 4, label: "4 heures" },
    { value: 8, label: "8 heures" },
    { value: 24, label: "24 heures" },
    { value: 72, label: "3 jours" },
    { value: 168, label: "1 semaine" },
    { value: 336, label: "2 semaines" },
    { value: null, label: "Sans fin" },
  ];
  let question = $state("");
  let answers = $state([{ id: 0, text: "" }, { id: 1, text: "" }]);
  let next = 2;
  let hours = $state<number | null>(24);
  let multi = $state(false);
  let busy = $state(false);
  let list = $state<HTMLDivElement>();
  const filled = $derived(answers.map((a) => a.text.trim()).filter(Boolean));
  const twice = $derived(new Set(filled.map((t) => t.toLowerCase())).size < filled.length);
  const ready = $derived(!!question.trim() && filled.length >= 2 && !twice);

  async function add() {
    if (answers.length >= MAX) return;
    answers.push({ id: next++, text: "" });
    await tick();
    list?.querySelector<HTMLInputElement>(".answer:last-of-type input")?.focus();
  }
  function key(e: KeyboardEvent, i: number) {
    if (e.key !== "Enter") return;
    e.preventDefault();
    if (i === answers.length - 1) void add();
    else list?.querySelectorAll<HTMLInputElement>(".answer input")[i + 1]?.focus();
  }

  async function go(e: SubmitEvent) {
    e.preventDefault();
    if (!ready || busy) return;
    busy = true;
    try {
      const m = await core.backend.sendPoll({ channelId, question: question.trim(), options: filled, multi, durationHours: hours });
      void core.sent(m);
      onclose();
    } catch (err) {
      ui.toast("error", errorText(err));
    } finally {
      busy = false;
    }
  }
</script>

<Modal title="Créer un sondage" size="cc" {onclose}>
  <form id="poll-form" onsubmit={go}>
    <TextInput label="Question" bind:value={question} maxlength={300} placeholder="Quelle question veux-tu poser ?" hint="{question.length}/300" data-autofocus />
    <div class="group" role="group" aria-labelledby="poll-answers" bind:this={list}>
      <span class="label" id="poll-answers">Réponses</span>
      {#each answers as a, i (a.id)}
        <div class="answer">
          <div class="in"><TextInput bind:value={a.text} maxlength={55} placeholder="Écris ta réponse" aria-label="Réponse {i + 1}" onkeydown={(e: KeyboardEvent) => key(e, i)} /></div>
          <button type="button" class="rm" disabled={answers.length <= 2} aria-label="Retirer la réponse {i + 1}" use:tooltip={"Retirer"} onclick={() => (answers = answers.filter((x) => x !== a))}><Trash2 size={18} /></button>
        </div>
      {/each}
      {#if twice}<p class="err" role="alert">Deux réponses sont identiques.</p>{/if}
      {#if answers.length < MAX}<button type="button" class="more" onclick={add}><Plus size={18} /> Ajouter une réponse</button>{/if}
    </div>
    <div class="group">
      <span class="label">Durée</span>
      <Select label="Durée" bind:value={hours} options={HOURS} />
    </div>
    <Checkbox bind:checked={multi}>Autoriser plusieurs réponses</Checkbox>
  </form>
  {#snippet footer()}
    <Button variant="secondary" onclick={onclose}>Annuler</Button>
    <Button type="submit" form="poll-form" loading={busy} disabled={!ready}>Publier</Button>
  {/snippet}
</Modal>

<style>
  form {
    display: flex;
    flex-direction: column;
    gap: 24px;
  }
  .group {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .label {
    font-size: var(--fs-14);
    font-weight: 500;
    color: var(--text-normal);
  }
  .answer {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .in {
    flex: 1;
    min-width: 0;
  }
  .rm {
    flex: none;
    width: 32px;
    height: 32px;
    display: flex;
    align-items: center;
    justify-content: center;
    border-radius: var(--r-8);
    color: var(--interactive-normal);
  }
  .rm:hover:not(:disabled) {
    color: var(--danger-text);
    background: var(--bg-nav-hover);
  }
  .rm:disabled {
    opacity: 0.3;
  }
  .more {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    align-self: flex-start;
    height: 32px;
    padding: 0 4px;
    border-radius: var(--r-4);
    font-size: var(--fs-14);
    font-weight: 500;
    color: var(--link);
  }
  .more:hover {
    text-decoration: underline;
  }
  .err {
    font-size: var(--fs-14);
    color: var(--danger-text);
  }
</style>
