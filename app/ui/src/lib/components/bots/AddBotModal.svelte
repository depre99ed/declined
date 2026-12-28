<!-- Ajouter un bot : ses droits, puis la ligne à donner à son programme. -->
<script lang="ts">
  import type { Permission } from "../../api/types";
  import { core, errorText } from "../../state/core.svelte";
  import { ui } from "../../state/ui.svelte";
  import { copyText } from "../../util/clipboard";
  import Button from "../ui/Button.svelte";
  import Checkbox from "../ui/Checkbox.svelte";
  import Modal from "../ui/Modal.svelte";
  import Notice from "../ui/Notice.svelte";
  import ChannelChecks from "./ChannelChecks.svelte";
  let { serverId, onclose }: { serverId: string; onclose: () => void } = $props();
  /** Ce qu'un bot peut recevoir. Administrateur, gérer le serveur et inviter n'en font pas partie : le cœur les refuse. */
  const RIGHTS: [Permission, string][] = [
    ["ATTACH_FILES", "Joindre des fichiers"],
    ["ADD_REACTIONS", "Ajouter des réactions"],
    ["CREATE_THREADS", "Créer des fils"],
    ["PIN_MESSAGES", "Épingler des messages"],
    ["MENTION_EVERYONE", "Prévenir tout le monde"],
    ["MANAGE_MESSAGES", "Supprimer les messages et les réactions des autres"],
    ["MANAGE_ROLES", "Donner et retirer des rôles placés sous le sien"],
    ["MANAGE_CHANNELS", "Créer et modifier des salons et des événements"],
    ["MANAGE_NICKNAMES", "Changer les pseudos"],
    ["MODERATE_MEMBERS", "Exclure temporairement"],
    ["KICK_MEMBERS", "Expulser (cinq personnes en dix minutes au plus)"],
    ["BAN_MEMBERS", "Bannir (compté avec les expulsions)"],
    ["MUTE_MEMBERS", "Couper un micro en vocal"],
    ["MOVE_MEMBERS", "Déconnecter ou déplacer quelqu'un en vocal"],
    ["MANAGE_EXPRESSIONS", "Gérer les emojis, autocollants et sons"],
    ["VIEW_AUDIT_LOG", "Lire le journal des actions"],
  ];
  let rights = $state<Permission[]>(["ATTACH_FILES", "ADD_REACTIONS"]);
  let read = $state<string[]>([]);
  let voice = $state(false);
  let readOwn = $state(false);
  let readAll = $state(false);
  let more = $state(false);
  let line = $state("");
  let busy = $state(false);
  const can = (p: Permission) => core.can(serverId, p);

  async function make() {
    busy = true;
    try {
      const i = await core.backend.createBotInvite({ serverId, permissions: ["VIEW_CHANNEL", "SEND_MESSAGES", "SEND_IN_THREADS", "READ_HISTORY", ...(voice ? ["CONNECT", "SPEAK", "VIDEO"] : []), ...rights].filter((p) => can(p as Permission)) as Permission[], readChannelIds: readAll ? [] : read, voice, readOwn, readAll });
      line = i.code;
    } catch (e) {
      ui.toast("error", errorText(e));
    } finally {
      busy = false;
    }
  }
</script>

<Modal title={line ? "Donne cette ligne au bot" : "Ajouter un bot"} subtitle={line ? "Elle sert une seule fois, pendant 24 heures. Garde Declined ouvert jusqu'à son arrivée." : "Coche seulement ce dont il a besoin. Tu pourras changer d'avis dans Rôles."} size="cc" {onclose}>
  {#if line}
    <div class="b">
      <code class="code scroll-thin">{line}</code>
      <Notice>Le bot d'accueil, prêt à l'emploi, se lance avec : <code>declined-bot accueil --rejoindre</code> suivi de cette ligne.</Notice>
    </div>
  {:else}
    <div class="b">
      <div class="g">{#each RIGHTS.filter(([p]) => can(p)) as [p, label] (p)}<Checkbox checked={rights.includes(p)} onchange={(on) => (rights = on ? [...rights, p] : rights.filter((x) => x !== p))}>{label}</Checkbox>{/each}</div>
      <Checkbox bind:checked={voice}>Jouer du son et des vidéos en vocal. Il verra qui est dans le salon, mais n'entendra personne.</Checkbox>
      <Checkbox bind:checked={more} onchange={(on) => !on && ((read = []), (readOwn = readAll = false))}>Lui laisser lire tous les messages de certains salons</Checkbox>
      {#if more}
        <Checkbox bind:checked={readAll}>Tous les salons qu'il voit, même ceux créés plus tard</Checkbox>
        {#if !readAll}
          <Checkbox bind:checked={readOwn}>Les salons qu'il crée lui-même, comme des tickets</Checkbox>
          <ChannelChecks {serverId} bind:value={read} />
        {/if}
        <Notice tone="warning">La personne qui fait tourner ce bot pourra lire tout ce qui s'écrit dans ces salons. Un bandeau le dit à tout le monde.</Notice>
      {/if}
      <Notice>Avant de l'ajouter, vérifie que tous les membres ont Declined 1.3.0 ou plus : une version plus ancienne lui envoie encore tous ses messages.</Notice>
    </div>
  {/if}
  {#snippet footer()}
    {#if line}
      <Button variant="secondary" onclick={onclose}>Fermer</Button>
      <Button onclick={async () => (await copyText(line)) && ui.toast("success", "Ligne copiée.")}>Copier la ligne</Button>
    {:else}
      <Button variant="secondary" onclick={onclose}>Annuler</Button>
      <Button onclick={make} loading={busy}>Continuer</Button>
    {/if}
  {/snippet}
</Modal>

<style>
  .b,
  .g {
    display: flex;
    flex-direction: column;
    gap: 20px;
  }
  .g {
    gap: 12px;
  }
  .code {
    display: block;
    max-height: 120px;
    overflow-y: auto;
    padding: 12px;
    border: 1px solid var(--line-input);
    border-radius: var(--r-8);
    background: var(--bg-input);
    font-size: var(--fs-12);
    word-break: break-all;
    user-select: all;
  }
</style>
