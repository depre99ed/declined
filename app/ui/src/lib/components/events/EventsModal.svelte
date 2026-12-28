<!-- Événements d'un serveur : à venir ou en cours, avec qui vient. -->
<script lang="ts">
  import type { ServerEvent } from "../../api/types";
  import { core, errorText } from "../../state/core.svelte";
  import { nav } from "../../state/nav.svelte";
  import { ui } from "../../state/ui.svelte";
  import { Calendar, Hash, MapPin, Pencil, Trash2, Volume2 } from "../../icons";
  import Button from "../ui/Button.svelte";
  import ConfirmModal from "../ui/ConfirmModal.svelte";
  import IconButton from "../ui/IconButton.svelte";
  import Modal from "../ui/Modal.svelte";
  import EventModal from "./EventModal.svelte";
  let { serverId, onclose }: { serverId: string; onclose: () => void } = $props();
  const server = $derived(core.server(serverId));
  const list = $derived(server?.events ?? []);
  const manage = $derived(core.can(serverId, "MANAGE_SERVER") || core.can(serverId, "MANAGE_CHANNELS"));
  const day = new Intl.DateTimeFormat("fr", { weekday: "long", day: "numeric", month: "long", hour: "2-digit", minute: "2-digit" });
  const hour = new Intl.DateTimeFormat("fr", { hour: "2-digit", minute: "2-digit" });
  const when = (e: ServerEvent) => {
    const same = e.endsAt && new Date(e.endsAt).toDateString() === new Date(e.startsAt).toDateString();
    return day.format(e.startsAt) + (e.endsAt ? ` → ${(same ? hour : day).format(e.endsAt)}` : "");
  };
  const going = (e: ServerEvent) => e.goingIds.includes(core.me!.userId);
  function people(e: ServerEvent) {
    const n = e.goingIds.map((id) => (core.isMe(id) ? "toi" : core.displayName(id, serverId)));
    return n.length > 4 ? `${n.slice(0, 3).join(", ")} et ${n.length - 3} autres` : n.length > 1 ? `${n.slice(0, -1).join(", ")} et ${n[n.length - 1]}` : n[0];
  }
  const toggle = (e: ServerEvent) => core.backend.joinEvent({ serverId, eventId: e.id, going: !going(e) }).catch((x) => ui.toast("error", errorText(x)));
  function go(channelId: string) {
    onclose();
    nav.openChannel(serverId, channelId);
  }
  const remove = (e: ServerEvent) =>
    ui.openModal(ConfirmModal, {
      title: `Annuler « ${e.name} »`,
      text: "Il disparaît pour tout le monde. Les personnes inscrites ne reçoivent pas de message : préviens-les.",
      confirm: "Annuler l'événement",
      danger: true,
      onconfirm: () => core.backend.deleteEvent({ serverId, eventId: e.id }),
    });
</script>

<Modal title="Événements" subtitle="Dis que tu viens : ton appli te prévient au début." size="cc" {onclose}>
  {#if list.length}
    <ul>
      {#each list as e (e.id)}
        {@const c = e.channelId ? core.channel(e.channelId) : undefined}
        <li>
          <p class="when" class:live={e.startsAt <= core.now}><Calendar size={14} />{e.startsAt <= core.now ? "En cours · " : ""}{when(e)}</p>
          <h3>{e.name}</h3>
          {#if e.text}<p class="text">{e.text}</p>{/if}
          {#if c}<button type="button" class="place link" onclick={() => go(c.id)}>{#if c.kind === "voice"}<Volume2 size={14} />{:else}<Hash size={14} />{/if}{c.name}</button>{:else if e.place}<p class="place"><MapPin size={14} />{e.place}</p>{/if}
          <p class="who">{e.goingIds.length ? `${e.goingIds.length > 1 ? "Viennent" : "Vient"} : ${people(e)}` : "Personne pour l'instant"} · proposé par {core.isMe(e.byUserId) ? "toi" : core.displayName(e.byUserId, serverId)}</p>
          <div class="acts">
            <Button size="sm" variant={going(e) ? "secondary" : "primary"} onclick={() => toggle(e)}>{going(e) ? "Je ne viens plus" : "Je viens"}</Button>
            {#if manage}
              <IconButton icon={Pencil} label="Modifier {e.name}" onclick={() => ui.openModal(EventModal, { serverId, event: e })} />
              <IconButton icon={Trash2} label="Annuler {e.name}" danger onclick={() => remove(e)} />
            {/if}
          </div>
        </li>
      {/each}
    </ul>
  {:else}
    <p class="none">Rien de prévu pour l'instant.</p>
  {/if}
  {#snippet footer()}
    <Button variant="secondary" onclick={onclose}>Fermer</Button>
    {#if manage}<Button onclick={() => ui.openModal(EventModal, { serverId })}>Créer un événement</Button>{/if}
  {/snippet}
</Modal>

<style>
  li {
    padding: 16px 0;
    border-bottom: 1px solid var(--line);
  }
  li:first-child {
    padding-top: 0;
  }
  li:last-child {
    border-bottom: 0;
  }
  .when,
  .place {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: var(--fs-14);
    color: var(--text-muted);
  }
  .when.live {
    color: var(--text-normal);
    font-weight: 500;
  }
  h3 {
    margin-top: 4px;
    font-size: var(--fs-16);
    font-weight: 600;
    overflow-wrap: anywhere;
  }
  .text {
    margin-top: 4px;
    font-size: var(--fs-14);
    white-space: pre-line;
    overflow-wrap: anywhere;
  }
  .place {
    margin-top: 8px;
  }
  .link:hover {
    color: var(--text-normal);
    text-decoration: underline;
  }
  .who,
  .none {
    margin-top: 8px;
    font-size: var(--fs-14);
    color: var(--text-muted);
  }
  .acts {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-top: 12px;
  }
</style>
