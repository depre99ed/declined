<!-- Demandes de message (capture 14) : personnes qui ne sont pas amies. Pas d'onglet Spam : rien ne trie les messages chez nous. -->
<script lang="ts">
  import { avatarOf } from "../../util/avatar";
  import UserTag from "../user/UserTag.svelte";
  import HomonymMark from "../user/HomonymMark.svelte";
  import { core } from "../../state/core.svelte";
  import { nav } from "../../state/nav.svelte";
  import { Mail, MailOpen, Check, X } from "../../icons";
  import Avatar from "../ui/Avatar.svelte";
  import EmptyState from "../ui/EmptyState.svelte";
  import Button from "../ui/Button.svelte";
  import { plainText } from "../../util/markdown";
  import { messageTimestamp } from "../../util/format";

  const requests = $derived(core.dms.filter((d) => d.isRequest));

  $effect(() => {
    for (const r of requests) core.loadMessages(r.id);
  });

  function preview(id: string) {
    const list = core.channels[id]?.messages ?? [];
    const last = list[list.length - 1];
    return last ? { text: plainText(last.content) || "Pièce jointe", at: last.createdAt } : null;
  }
</script>

<header class="hdr">
  <div class="title"><Mail size={20} /><h1>Demandes de message</h1></div>
</header>

<div class="body scroll">
  {#if !requests.length}
    <EmptyState icon={MailOpen} text="Il n'y a aucune demande de message en attente." />
  {:else}
    <p class="intro">Ces personnes ne sont pas dans tes amis. Elles ne savent pas si tu as lu leur message tant que tu n'as pas accepté.</p>
    <ul>
      {#each requests as r (r.id)}
        {@const u = core.dmOther(r)}
        {@const p = preview(r.id)}
        <li class="row">
          <button class="main" type="button" onclick={() => nav.openDm(r.id)}>
            <Avatar src={avatarOf(u)} decor={u?.style} size={40} status={u?.status} />
            <span class="txt">
              <span class="name">{core.dmTitle(r)} <span class="un"><UserTag username={u?.username} tag={u?.tag} /></span><HomonymMark user={u} size={14} /></span>
              <span class="msg ellipsis">{p ? p.text : "…"}</span>
            </span>
            {#if p}<span class="when">{messageTimestamp(p.at)}</span>{/if}
          </button>
          <div class="acts">
            <Button size="sm" variant="secondary" onclick={() => core.backend.declineMessageRequest({ dmId: r.id })}><X size={16} /> Ignorer</Button>
            <Button size="sm" onclick={() => core.backend.acceptMessageRequest({ dmId: r.id })}><Check size={16} /> Accepter</Button>
          </div>
        </li>
      {/each}
    </ul>
  {/if}
</div>

<style>
  .hdr {
    flex: none;
    height: calc(var(--header-h) + 1px);
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 0 16px 0 24px;
    border-bottom: 1px solid var(--line);
  }
  .title {
    display: flex;
    align-items: center;
    gap: 8px;
    color: var(--interactive-normal);
  }
  h1 {
    font-size: var(--fs-16);
    font-weight: 600;
    color: var(--text-strong);
  }
  .dot {
    width: 4px;
    height: 4px;
    border-radius: 50%;
    background: var(--interactive-muted);
    margin: 0 8px 0 4px;
  }
  .body {
    flex: 1;
    display: flex;
    flex-direction: column;
    padding: 16px 24px;
  }
  .intro {
    font-size: var(--fs-14);
    color: var(--text-muted);
    margin-bottom: 8px;
  }
  .row {
    display: flex;
    align-items: center;
    gap: 12px;
    height: 72px;
    padding: 0 10px;
    margin: 0 -10px;
    border-radius: var(--r-8);
    border-top: 1px solid var(--line);
  }
  .row:hover {
    background: var(--bg-hover);
  }
  .main {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 12px;
    height: 100%;
    text-align: left;
  }
  .txt {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
  }
  .name {
    font-size: var(--fs-16);
    font-weight: 600;
    color: var(--text-normal);
  }
  .un {
    font-weight: 400;
    font-size: var(--fs-14);
    color: var(--text-muted);
  }
  .msg {
    font-size: var(--fs-14);
    color: var(--text-muted);
  }
  .when {
    font-size: var(--fs-12);
    color: var(--text-faint);
  }
  .acts {
    display: flex;
    gap: 8px;
  }
</style>
