<!--
  « Inviter » sur téléphone : un bouton par ami. Il crée un code à usage unique et l'envoie en message privé.
  La personne rejoint comme avec n'importe quel code : les mots de vérification restent obligatoires.
-->
<script lang="ts">
  import { SvelteMap } from "svelte/reactivity";
  import type { Server, User } from "../../api/types";
  import { core, errorText } from "../../state/core.svelte";
  import { ui } from "../../state/ui.svelte";
  import { avatarOf } from "../../util/avatar";
  import { Check, UsersRound } from "../../icons";
  import StyledName from "../../decor/StyledName.svelte";
  import Avatar from "../ui/Avatar.svelte";
  import Button from "../ui/Button.svelte";
  import EmptyState from "../ui/EmptyState.svelte";
  import SearchField from "./SearchField.svelte";

  let { server, channelId, onsent }: { server: Server; channelId?: string; onsent?: () => void } = $props();
  const WEEK = 604800;
  let query = $state("");
  const sending = new SvelteMap<string, "busy" | "sent">();
  const friends = $derived(
    core
      .friends()
      .filter((u) => !server.members.some((m) => m.userId === u.userId))
      .sort((a, b) => a.displayName.localeCompare(b.displayName, "fr")),
  );
  const shown = $derived(friends.filter((u) => (u.displayName + " " + u.username).toLowerCase().includes(query.trim().toLowerCase())));

  async function invite(u: User) {
    sending.set(u.userId, "busy");
    let code: string | undefined;
    try {
      const dm = await core.backend.openDm({ userId: u.userId });
      code = (await core.backend.createServerInvite({ serverId: server.id, channelId, maxUses: 1, expiresInSeconds: WEEK })).code;
      const send = (content: string) => core.backend.sendMessage({ channelId: dm.id, content, filePaths: [], once: false });
      await send(`Je t'invite sur « ${server.name} ». Copie le message suivant, puis colle-le dans « Ajouter un serveur ».`);
      // Le code seul dans son message : « Copier le texte » suffit.
      await send(code);
      sending.set(u.userId, "sent");
    } catch (e) {
      sending.delete(u.userId);
      // Un code qui n'est pas parti ne doit pas rester utilisable.
      if (code) await core.backend.revokeInvite({ code }).catch(() => {});
      ui.toast("error", errorText(e));
    }
    onsent?.();
  }
</script>

{#if friends.length}
  <div class="find"><SearchField bind:value={query} placeholder="Rechercher un ami" /></div>
  {#if shown.length}
    <ul>
      {#each shown as u (u.userId)}
        {@const at = sending.get(u.userId)}
        <li>
          <Avatar src={avatarOf(u)} decor={u.style} size={40} status={u.status} alt="" />
          <span class="n ellipsis"><StyledName name={u.displayName} decor={u.style} /></span>
          {#if at === "sent"}
            <span class="sent" role="status"><Check size={16} />Envoyé</span>
          {:else}
            <Button variant="secondary" loading={at === "busy"} onclick={() => invite(u)}>Inviter<span class="sr-only"> {u.displayName}</span></Button>
          {/if}
        </li>
      {/each}
    </ul>
  {:else}
    <p class="none">Aucun ami ne correspond.</p>
  {/if}
{:else}
  <EmptyState icon={UsersRound} text="Aucun ami à inviter ici. Partage un code à la place." />
{/if}

<style>
  .find {
    display: flex;
  }
  li {
    display: flex;
    align-items: center;
    gap: 12px;
    min-height: 56px;
  }
  .n {
    flex: 1;
    min-width: 0;
    font-size: var(--fs-16);
    font-weight: 500;
  }
  li :global(button) {
    min-height: 40px;
  }
  .sent {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-height: 40px;
    font-size: var(--fs-14);
    color: var(--interactive-normal);
  }
  .sent :global(svg) {
    color: var(--success);
  }
  .none {
    padding: 16px 0;
    text-align: center;
    font-size: var(--fs-14);
    color: var(--text-muted);
  }
</style>
