<!-- Journal des actions : qui a changé quoi, du plus récent au plus ancien, avec filtres et détails dépliables. -->
<script lang="ts">
  import type { AuditEntry, Server } from "../../../api/types";
  import { core, errorText } from "../../../state/core.svelte";
  import { fullDate, messageTimestamp } from "../../../util/format";
  import { AUDIT_ACTIONS } from "../../../util/audit";
  import { tooltip } from "../../../actions/tooltip";
  import { ChevronDown, FileText, Pencil } from "../../../icons";
  import Avatar from "../../ui/Avatar.svelte";
  import Button from "../../ui/Button.svelte";
  import EmptyState from "../../ui/EmptyState.svelte";
  import Select from "../../ui/Select.svelte";
  import Spinner from "../../ui/Spinner.svelte";
  import PageHead from "./PageHead.svelte";

  let { server }: { server: Server } = $props();
  const PAGE = 50;
  let user = $state<string | null>(null);
  let action = $state<string | null>(null);
  let entries = $state<AuditEntry[]>([]);
  let more = $state(false);
  let loading = $state(true);
  let error = $state<string | null>(null);
  let open = $state<string | null>(null);
  let turn = 0;

  async function load(next = false) {
    const mine = ++turn;
    loading = true;
    error = null;
    if (!next) entries = [];
    try {
      const page = await core.backend.listAuditLog({ serverId: server.id, userId: user ?? undefined, action: action ?? undefined, before: next ? entries.at(-1)?.id : undefined, limit: PAGE });
      if (mine !== turn) return; // un autre filtre a été choisi entre-temps
      entries = [...entries, ...page.entries];
      more = page.hasMore;
    } catch (e) {
      if (mine === turn) error = errorText(e);
    } finally {
      if (mine === turn) loading = false;
    }
  }
  $effect(() => {
    void [server.id, user, action];
    void load();
  });

  const people = $derived([
    { value: null as string | null, label: "Tout le monde" },
    ...server.members.map((m) => ({ value: m.userId as string | null, label: core.displayName(m.userId, server.id) })).sort((a, b) => a.label.localeCompare(b.label, "fr")),
  ]);
  const actions = [{ value: null as string | null, label: "Toutes les actions" }, ...Object.entries(AUDIT_ACTIONS).map(([value, a]) => ({ value: value as string | null, label: a.label }))];

  const info = (e: AuditEntry) => AUDIT_ACTIONS[e.action] ?? { label: e.action, verb: "a fait une action", icon: Pencil, kind: "edit" as const };
  function sentence(e: AuditEntry): { verb: string; target?: string } {
    const many = e.action === "message_delete" && e.details?.some((d) => /^\d+ messages$/.test(d));
    const verb = many ? "a supprimé des messages de" : info(e).verb;
    if (e.action === "member_nickname" && e.targetId === e.userId) return { verb: "a changé son pseudo" };
    // Une personne que je connais garde le nom qu'elle porte aujourd'hui.
    const known = e.targetId && (core.isMe(e.targetId) || core.user(e.targetId)) ? core.displayName(e.targetId, server.id) : undefined;
    return { verb, target: known ?? e.targetName };
  }
</script>

<PageHead title="Journal des actions" text="Ce que les membres ont changé sur ce serveur. Les salons auxquels tu n'as pas accès n'y figurent pas." />
<div class="filters">
  <div><Select label="Filtrer par personne" bind:value={user} options={people} /></div>
  <div><Select label="Filtrer par action" bind:value={action} options={actions} /></div>
</div>

{#if entries.length}
  <ul aria-label="Actions">
    {#each entries as e (e.id)}
      {@const a = info(e)}
      {@const s = sentence(e)}
      {@const Icon = a.icon}
      {@const details = e.details ?? []}
      <li class={{ on: open === e.id }}>
        <button type="button" class="row" disabled={!details.length} aria-expanded={details.length ? open === e.id : undefined} onclick={() => (open = open === e.id ? null : e.id)}>
          <span class="ic {a.kind}"><Icon size={20} /></span>
          <Avatar src={core.avatarUrl(e.userId, server.id)} size={32} alt="" />
          <span class="t">
            <span class="what"><strong>{core.displayName(e.userId, server.id)}</strong> {s.verb}{#if s.target}{" "}<strong>{s.target}</strong>{/if}</span>
            <time datetime={new Date(e.at).toISOString()} use:tooltip={fullDate(e.at)}>{messageTimestamp(e.at, core.now)}</time>
          </span>
          {#if details.length}<span class="chev"><ChevronDown size={18} /></span>{/if}
        </button>
        {#if open === e.id && details.length}
          <ol>
            {#each details as d, i (i)}<li>{d}</li>{/each}
          </ol>
        {/if}
      </li>
    {/each}
  </ul>
{/if}
{#if loading}
  <div class="load"><Spinner /></div>
{:else if error}
  <p class="err" role="alert">{error} <Button variant="link" onclick={() => load(entries.length > 0)}>Réessayer</Button></p>
{:else if !entries.length}
  <EmptyState icon={FileText} title={user || action ? "Aucun résultat" : "Rien pour le moment"} text={user || action ? "Aucune action ne correspond à ces filtres." : "Les prochains changements faits sur ce serveur apparaîtront ici."} />
{:else if more}
  <div class="load"><Button variant="secondary" onclick={() => load(true)}>Afficher la suite</Button></div>
{/if}

<style>
  .filters {
    display: flex;
    gap: 12px;
    margin-bottom: 16px;
  }
  .filters > div {
    flex: 1;
    min-width: 0;
  }
  ul > li {
    margin-bottom: 8px;
    border: 1px solid var(--line-input);
    border-radius: var(--r-8);
    background: var(--bg-panel);
    overflow: hidden;
  }
  .row {
    display: flex;
    align-items: center;
    gap: 12px;
    width: 100%;
    min-height: 60px;
    padding: 10px 16px;
    text-align: left;
    color: var(--text-normal);
  }
  .row:hover:not(:disabled) {
    background: var(--bg-nav-hover);
  }
  .row:focus-visible {
    outline-offset: -2px;
  }
  .ic {
    display: flex;
    flex: none;
  }
  .ic.add {
    color: var(--status-online);
  }
  .ic.edit {
    color: var(--status-idle);
  }
  .ic.remove {
    color: var(--danger-text);
  }
  .t {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
  }
  .what {
    font-size: var(--fs-16);
    line-height: calc(20px * var(--font-scale));
    color: var(--interactive-normal);
    overflow-wrap: anywhere;
  }
  strong {
    font-weight: 500;
    color: var(--text-strong);
  }
  time {
    align-self: flex-start;
    font-size: var(--fs-12);
    line-height: calc(16px * var(--font-scale));
    color: var(--text-muted);
  }
  .chev {
    display: flex;
    flex: none;
    color: var(--interactive-normal);
    transition: transform var(--t-fast) var(--ease);
  }
  .on .chev {
    transform: rotate(180deg);
  }
  ol {
    padding: 12px 16px 12px 48px;
    border-top: 1px solid var(--line-input);
    list-style: decimal;
    font-size: var(--fs-14);
    line-height: calc(20px * var(--font-scale));
    color: var(--text-normal);
    overflow-wrap: anywhere;
  }
  ol li::marker {
    color: var(--text-muted);
    font-variant-numeric: tabular-nums;
  }
  ol li {
    padding-left: 4px;
  }
  .load {
    display: flex;
    justify-content: center;
    padding: 24px;
  }
  .err {
    font-size: var(--fs-14);
    color: var(--danger-text);
  }
</style>
