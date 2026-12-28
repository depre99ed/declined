<!-- Créer ou modifier un événement. -->
<script lang="ts">
  import type { ServerEvent } from "../../api/types";
  import { core, errorText } from "../../state/core.svelte";
  import { ui } from "../../state/ui.svelte";
  import { localInput } from "../../util/format";
  import Button from "../ui/Button.svelte";
  import Modal from "../ui/Modal.svelte";
  import Select from "../ui/Select.svelte";
  import TextArea from "../ui/TextArea.svelte";
  import TextInput from "../ui/TextInput.svelte";
  let { serverId, event, onclose }: { serverId: string; event?: ServerEvent; onclose: () => void } = $props();
  const HOUR = 3_600_000;
  // svelte-ignore state_referenced_locally
  let name = $state(event?.name ?? "");
  // svelte-ignore state_referenced_locally
  let text = $state(event?.text ?? "");
  // svelte-ignore state_referenced_locally
  let channelId = $state<string | null>(event ? event.channelId : (core.server(serverId)?.channels.find((c) => c.kind === "voice")?.id ?? null));
  // svelte-ignore state_referenced_locally
  let place = $state(event?.place ?? "");
  // svelte-ignore state_referenced_locally
  let start = $state(localInput(event?.startsAt ?? Math.ceil(Date.now() / HOUR + 1) * HOUR));
  // svelte-ignore state_referenced_locally
  let end = $state(event?.endsAt ? localInput(event.endsAt) : "");
  let busy = $state(false);
  let error = $state<string | null>(null);
  const places = $derived([...(core.server(serverId)?.channels ?? []).filter((c) => !c.forum).map((c) => ({ value: c.id as string | null, label: `${c.kind === "voice" ? "Vocal : " : "# "}${c.name}` })), { value: null, label: "Ailleurs" }]);
  const problem = $derived(!start ? "Choisis une date." : !event && new Date(start).getTime() < core.now - 60_000 ? "Cette date est passée." : end && new Date(end) <= new Date(start) ? "La fin vient après le début." : null);

  async function save(e: SubmitEvent) {
    e.preventDefault();
    if (!name.trim() || problem || busy) return;
    busy = true;
    error = null;
    const a = { serverId, name: name.trim(), text: text.trim(), channelId, place: channelId ? "" : place.trim(), startsAt: new Date(start).getTime(), endsAt: end ? new Date(end).getTime() : null };
    try {
      if (event) await core.backend.updateEvent({ ...a, eventId: event.id });
      else await core.backend.createEvent(a);
      onclose();
    } catch (x) {
      error = errorText(x);
    } finally {
      busy = false;
    }
  }
</script>

<Modal title={event ? "Modifier l'événement" : "Nouvel événement"} size="cc" {onclose}>
  <form id="event-form" onsubmit={save}>
    <TextInput label="Nom" bind:value={name} maxlength={100} placeholder="Soirée CS" data-autofocus />
    <div class="f">
      <span class="label">Où</span>
      <Select label="Où" bind:value={channelId} options={places} />
    </div>
    {#if channelId === null}<TextInput label="Lieu" bind:value={place} maxlength={100} placeholder="Une adresse, un lien, un jeu" />{/if}
    <div class="dates">
      <div class="f"><label class="label" for="ev-start">Début</label><input id="ev-start" type="datetime-local" bind:value={start} /></div>
      <div class="f"><label class="label" for="ev-end">Fin (facultative)</label><input id="ev-end" type="datetime-local" bind:value={end} /></div>
    </div>
    <TextArea label="Description" bind:value={text} maxlength={1000} rows={3} placeholder="Ce qu'il faut savoir" />
    {#if problem || error}<p class="err" role="alert">{problem ?? error}</p>{/if}
  </form>
  {#snippet footer()}
    <Button variant="secondary" onclick={onclose}>Annuler</Button>
    <Button type="submit" form="event-form" loading={busy} disabled={!name.trim() || !!problem}>{event ? "Enregistrer" : "Créer"}</Button>
  {/snippet}
</Modal>

<style>
  form {
    display: flex;
    flex-direction: column;
    gap: 20px;
  }
  .dates .f {
    flex: 1 1 200px;
  }
  .f {
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .dates {
    display: flex;
    flex-wrap: wrap;
    gap: 16px;
  }
  .label {
    font-size: var(--fs-16);
    font-weight: 500;
  }
  input[type="datetime-local"] {
    width: 100%;
    height: 44px;
    padding: 0 12px;
    border: 1px solid var(--line-input);
    border-radius: var(--r-8);
    background: var(--bg-input);
    color: var(--text-normal);
    font-size: var(--fs-16);
    color-scheme: dark;
  }
  :global([data-theme="light"]) input {
    color-scheme: light;
  }
  .err {
    font-size: var(--fs-14);
    color: var(--danger-text);
  }
</style>
