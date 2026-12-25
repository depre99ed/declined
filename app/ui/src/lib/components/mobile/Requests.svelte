<!-- Demandes de message sur téléphone : personnes qui ne sont pas amies. -->
<script lang="ts">
  import { core } from "../../state/core.svelte";
  import { nav } from "../../state/nav.svelte";
  import { goBack } from "../../state/viewport.svelte";
  import { avatarOf } from "../../util/avatar";
  import { shortAgo } from "../../util/format";
  import { lastLine } from "./preview";
  import { MailOpen } from "../../icons";
  import Avatar from "../ui/Avatar.svelte";
  import Button from "../ui/Button.svelte";
  import EmptyState from "../ui/EmptyState.svelte";
  import HomonymMark from "../user/HomonymMark.svelte";
  import UserTag from "../user/UserTag.svelte";
  import PageBar from "./PageBar.svelte";
  const requests = $derived(core.dms.filter((d) => d.isRequest));
  $effect(() => {
    for (const r of requests) void core.loadMessages(r.id);
  });
</script>

<PageBar title="Demandes de message" line={false} onback={() => goBack()} />
<div class="body scroll">
  {#each requests as r (r.id)}
    {@const u = core.dmOther(r)}
    {@const last = core.channels[r.id]?.messages.at(-1)}
    <div class="m-group">
      <button type="button" class="m-row" onclick={() => nav.openDm(r.id)}>
        <Avatar src={avatarOf(u)} decor={u?.style} size={40} status={u?.status} alt="" />
        <span class="t">
          <span class="n"><span class="ellipsis">{core.dmTitle(r)}</span><HomonymMark user={u} size={14} />{#if last}<span class="at">{shortAgo(last.createdAt, core.now)}</span>{/if}</span>
          <span class="u"><UserTag username={u?.username} tag={u?.tag} /></span>
          <span class="m ellipsis">{last ? lastLine(last) : "…"}</span>
        </span>
      </button>
      <div class="acts">
        <Button variant="secondary" onclick={() => core.backend.declineMessageRequest({ dmId: r.id })}>Ignorer</Button>
        <Button onclick={() => core.backend.acceptMessageRequest({ dmId: r.id })}>Accepter</Button>
      </div>
    </div>
  {:else}
    <EmptyState icon={MailOpen} text="Il n'y a aucune demande de message en attente." />
  {/each}
  {#if requests.length}<p>Ces personnes ne sont pas dans tes amis. Elles ne savent pas si tu as lu leur message tant que tu n'as pas accepté.</p>{/if}
</div>

<style>
  .body {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 6px 16px calc(24px + var(--safe-b));
    --m-card: var(--m-page-card);
  }
  .m-group {
    flex: none;
    background: var(--m-page-card);
  }
  .m-row {
    gap: 12px;
    padding: 12px 12px 8px;
  }
  .t {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
  }
  .n {
    display: flex;
    align-items: center;
    gap: 4px;
    font-weight: 500;
  }
  .at {
    margin-left: auto;
    font-size: var(--fs-12);
    font-weight: 400;
    color: var(--text-muted);
  }
  .u {
    font-size: var(--fs-12);
    line-height: calc(16px * var(--font-scale));
    color: var(--text-muted);
  }
  .m {
    margin-top: 2px;
    font-size: var(--fs-14);
    line-height: calc(18px * var(--font-scale));
    color: var(--interactive-normal);
  }
  .acts {
    display: flex;
    gap: 8px;
    padding: 0 12px 12px;
  }
  .acts > :global(.btn) {
    flex: 1;
    height: 40px;
  }
  p {
    padding: 0 12px;
    font-size: var(--fs-14);
    line-height: calc(18px * var(--font-scale));
    color: var(--interactive-normal);
  }
</style>
