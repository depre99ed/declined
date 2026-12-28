<!-- Bots d'un serveur : qui les a ajoutés, ce qu'ils lisent, leurs commandes, et de quoi les couper. -->
<script lang="ts">
  import type { Server, ServerBot } from "../../../api/types";
  import { core, errorText } from "../../../state/core.svelte";
  import { ui } from "../../../state/ui.svelte";
  import Avatar from "../../ui/Avatar.svelte";
  import Button from "../../ui/Button.svelte";
  import ConfirmModal from "../../ui/ConfirmModal.svelte";
  import AddBotModal from "../../bots/AddBotModal.svelte";
  import BotPromptModal from "../../bots/BotPromptModal.svelte";
  import BotSettingsModal from "../../bots/BotSettingsModal.svelte";
  import BotTracesModal from "../../bots/BotTracesModal.svelte";
  import PageHead from "./PageHead.svelte";
  let { server }: { server: Server } = $props();
  const MAX = 10;
  const name = (b: ServerBot) => core.displayName(b.userId, server.id);
  const reads = (b: ServerBot) => {
    const l = b.readChannelIds.map((id) => server.channels.find((c) => c.id === id)?.name).filter(Boolean);
    if (b.readAll) return "Lit tous les salons qu'il voit";
    if (b.readOwn) l.push("");
    return l.length ? `Lit tout dans ${l.map((n) => (n ? "#" + n : "les salons qu'il crée")).join(", ")}` : "Ne reçoit que ce qui lui est adressé";
  };
  const cut = (b: ServerBot) =>
    ui.openModal(ConfirmModal, {
      title: `Couper « ${name(b)} »`,
      text: "Il sort du serveur tout de suite et ne reçoit plus rien. Ses messages restent. Pour le remettre, il faudra l'ajouter de nouveau.",
      confirm: "Couper ce bot",
      danger: true,
      onconfirm: () => core.backend.kickMember({ serverId: server.id, userId: b.userId, reason: "Bot coupé" }).catch((e) => ui.toast("error", errorText(e))),
    });
</script>

<PageHead title="Bots" text="Un bot est un programme que quelqu'un fait tourner sur son ordinateur. Il ne reçoit que ses commandes et les messages qui le mentionnent : le reste ne lui est pas envoyé." />
<div class="top">
  <Button size="lg" onclick={() => ui.openModal(AddBotModal, { serverId: server.id })} disabled={server.bots.length >= MAX || !core.can(server.id, "MANAGE_ROLES")}>Ajouter un bot</Button>
  <Button size="lg" variant="secondary" onclick={() => ui.openModal(BotPromptModal, {})}>Écrire un bot avec une IA</Button>
</div>

{#if server.bots.length}
  <ul>
    {#each server.bots as b (b.userId)}
      <li>
        <Avatar src={core.avatarUrl(b.userId, server.id)} size={40} status={core.status(b.userId)} alt="" />
        <div class="who">
          <span class="name ellipsis">{name(b)}</span>
          <span class="sub">Ajouté par {core.isMe(b.ownerId) ? "toi" : core.displayName(b.ownerId, server.id)} · {reads(b)}{b.voice ? " · Joue en vocal, sans entendre" : ""}</span>
          {#if b.commands.length}<span class="sub">{b.commands.map((c) => (c.kind === "slash" ? "/" + c.name : c.name)).join(" · ")}</span>{/if}
        </div>
        <div class="acts">
          <Button size="sm" variant="secondary" onclick={() => ui.openModal(BotSettingsModal, { serverId: server.id, bot: b })}>Régler</Button>
          <Button size="sm" variant="ghost" onclick={() => ui.openModal(BotTracesModal, { serverId: server.id, botId: b.userId })}>Reçu de toi</Button>
          {#if core.can(server.id, "KICK_MEMBERS")}<Button size="sm" variant="ghost" onclick={() => cut(b)}>Couper</Button>{/if}
        </div>
      </li>
    {/each}
  </ul>
{:else}
  <div class="none">
    <h2>Aucun bot</h2>
    <p>Un bot d'accueil est prêt à l'emploi : bienvenue et choix de rôles. On peut aussi écrire le sien en JavaScript ou en Python.</p>
  </div>
{/if}
<p class="note">Ses droits se règlent dans Rôles : chaque bot a le sien. Ce qu'un bot reçoit, la personne qui le fait tourner peut le lire. Un ami resté dans une version d'avant la 1.3.0 lui envoie encore tous ses messages : demande-lui de se mettre à jour.</p>

<style>
  ul,
  .none {
    margin-top: 32px;
  }
  li {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 12px 16px;
    padding: 16px 0;
    border-bottom: 1px solid var(--line);
  }
  .who {
    flex: 1 1 220px;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .name {
    font-size: var(--fs-16);
    font-weight: 500;
  }
  .sub,
  .note {
    font-size: var(--fs-14);
    line-height: calc(18px * var(--font-scale));
    color: var(--text-muted);
  }
  .note {
    margin-top: 24px;
  }
  .top {
    display: flex;
    flex-wrap: wrap;
    gap: 12px;
  }
  .acts {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
  .none {
    color: var(--text-muted);
  }
  .none h2 {
    font-size: var(--fs-20);
    font-weight: 500;
  }
  .none p {
    margin-top: 4px;
    font-size: var(--fs-16);
  }
</style>
