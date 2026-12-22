<!-- Permissions d'un salon : accès privé, puis exceptions par rôle ou par membre (contrôle à trois états). -->
<script lang="ts">
  import type { Channel, Permission, PermissionOverwrite, Server } from "../../../api/types";
  import { core, errorText } from "../../../state/core.svelte";
  import { ui } from "../../../state/ui.svelte";
  import { Draft, getGuard } from "../../../state/draft.svelte";
  import { canGrant, PERMISSION_GROUPS, rankedRoles } from "../../../util/permissions";
  import { tooltip } from "../../../actions/tooltip";
  import { Lock, Plus, Trash2 } from "../../../icons";
  import Avatar from "../../ui/Avatar.svelte";
  import Toggle from "../../ui/Toggle.svelte";
  import TriState from "../../ui/TriState.svelte";
  import Row from "../../settings/Row.svelte";
  import PageHead from "./PageHead.svelte";

  let { server, channel }: { server: Server; channel: Channel } = $props();
  const norm = (o: PermissionOverwrite[]): PermissionOverwrite[] =>
    o
      .map((x) => ({ targetId: x.targetId, targetKind: x.targetKind, allow: [...x.allow].sort(), deny: [...x.deny].sort() }))
      .sort((a, b) => (a.targetKind + a.targetId).localeCompare(b.targetKind + b.targetId));
  // Un salon privé refuse « Voir » à @everyone (règle du cœur) : on le montre même si la liste reçue ne le dit pas.
  const source = () => (channel.private && !channel.overwrites.some((o) => o.targetId === server.id) ? [...channel.overwrites, { targetId: server.id, targetKind: "role" as const, allow: [], deny: ["VIEW_CHANNEL" as const] }] : channel.overwrites);
  const draft = new Draft<{ list: PermissionOverwrite[] }>(() => ({ list: norm(source()) }));
  const list = $derived(draft.value.list);
  // svelte-ignore state_referenced_locally
  let selected = $state<string>(server.id);

  const isPrivate = $derived(!!list.find((o) => o.targetId === server.id)?.deny.includes("VIEW_CHANNEL"));
  const roles = $derived([...rankedRoles(server).filter((r) => list.some((o) => o.targetId === r.id)), ...server.roles.filter((r) => r.id === server.id)]);
  const members = $derived(list.filter((o) => o.targetKind === "member"));
  const current = $derived(list.find((o) => o.targetId === selected));
  const kind = $derived(current?.targetKind ?? "role");

  function set(id: string, k: "role" | "member", p: Permission, s: "deny" | "inherit" | "allow") {
    const old = list.find((o) => o.targetId === id) ?? { allow: [], deny: [] };
    const next: PermissionOverwrite = { targetId: id, targetKind: k, allow: old.allow.filter((x) => x !== p), deny: old.deny.filter((x) => x !== p) };
    if (s === "allow") next.allow.push(p);
    if (s === "deny") next.deny.push(p);
    const rest = list.filter((o) => o.targetId !== id);
    // @everyone sans aucune exception n'a pas besoin d'exister ; les autres restent visibles dans la liste.
    draft.value.list = norm(id === server.id && !next.allow.length && !next.deny.length ? rest : [...rest, next]);
  }
  const stateOf = (p: Permission) => (current?.allow.includes(p) ? "allow" : current?.deny.includes(p) ? "deny" : "inherit");

  function add(e: MouseEvent) {
    const put = (id: string, k: "role" | "member") => {
      draft.value.list = norm([...list, { targetId: id, targetKind: k, allow: isPrivate ? ["VIEW_CHANNEL"] : [], deny: [] }]);
      selected = id;
    };
    const freeRoles = rankedRoles(server).filter((x) => !list.some((o) => o.targetId === x.id));
    const freeMembers = server.members.filter((m) => !list.some((o) => o.targetId === m.userId));
    ui.openMenuAt(
      (e.currentTarget as HTMLElement).getBoundingClientRect(),
      [
        ...freeRoles.map((x) => ({ label: x.name, color: x.color, onclick: () => put(x.id, "role") })),
        ...(freeRoles.length && freeMembers.length ? [{ kind: "separator" as const }] : []),
        ...freeMembers.map((m) => ({ label: core.displayName(m.userId, server.id), onclick: () => put(m.userId, "member") })),
      ],
      "Ajouter un rôle ou un membre",
    );
  }
  function drop(id: string) {
    draft.value.list = norm(list.filter((o) => o.targetId !== id));
    selected = server.id;
  }
  async function save() {
    draft.saving = true;
    try {
      await core.backend.updateChannel({ channelId: channel.id, overwrites: $state.snapshot(draft.value.list) as PermissionOverwrite[], private: isPrivate });
      draft.reset();
    } catch (e) {
      ui.toast("error", errorText(e));
    } finally {
      draft.saving = false;
    }
  }
  getGuard().use(draft, save);

  const groups = $derived(
    PERMISSION_GROUPS.map((g, i) => ({ title: i === 0 ? "Permissions générales de salon" : g.title, perms: g.perms.filter((p) => p.scope === "both" || p.scope === (channel.kind === "voice" ? "voice" : "text")) })).filter((g) => g.perms.length),
  );
</script>

<PageHead title="Permissions du salon" text="Choisis qui peut accéder à ce salon et ce que chacun peut y faire." />
<div class="priv">
  <Row label="Salon privé" text="Seuls les rôles et les membres ajoutés ci-dessous voient ce salon.">
    {#snippet control()}<Toggle label="Salon privé" checked={isPrivate} onchange={(v) => set(server.id, "role", "VIEW_CHANNEL", v ? "deny" : "inherit")} />{/snippet}
  </Row>
  {#if isPrivate}<p class="foot"><Lock size={14} /> Les administrateurs voient toujours ce salon.</p>{/if}
</div>
<div class="split">
  <div class="who">
    <div class="wh"><span>Rôles et membres</span><button type="button" aria-label="Ajouter un rôle ou un membre" use:tooltip={"Ajouter"} data-menu-trigger onclick={add}><Plus size={16} /></button></div>
    {#each roles as r (r.id)}
      <button type="button" class={["t", { on: selected === r.id }]} onclick={() => (selected = r.id)}><i style:background={r.color ?? "var(--text-faint)"}></i><span class="ellipsis">{r.name}</span></button>
    {/each}
    {#each members as m (m.targetId)}
      <button type="button" class={["t", { on: selected === m.targetId }]} onclick={() => (selected = m.targetId)}><Avatar src={core.avatarUrl(m.targetId)} size={20} alt="" /><span class="ellipsis">{core.displayName(m.targetId, server.id)}</span></button>
    {/each}
  </div>
  <div class="perms">
    {#each groups as g (g.title)}
      <h2>{g.title}</h2>
      {#each g.perms as p (p.id)}
        <div class="perm">
          <div>
            <div class="l">{p.label}</div>
            <p>{p.channelText ?? p.text}</p>
          </div>
          <TriState label={p.label} value={stateOf(p.id)} disabled={!canGrant(server, p.id)} onchange={(s) => set(selected, kind, p.id, s)} />
        </div>
      {/each}
    {/each}
    {#if selected !== server.id}
      <button type="button" class="rm" onclick={() => drop(selected)}><Trash2 size={16} /> Retirer {kind === "role" ? server.roles.find((r) => r.id === selected)?.name : core.displayName(selected, server.id)} de ce salon</button>
    {/if}
  </div>
</div>

<style>
  .priv {
    padding-bottom: 32px;
    border-bottom: 1px solid var(--line-input);
  }
  .split {
    display: flex;
    gap: 24px;
    margin-top: 32px;
  }
  .who {
    flex: none;
    width: 190px;
  }
  .wh {
    display: flex;
    align-items: center;
    justify-content: space-between;
    height: 24px;
    margin-bottom: 8px;
    font-size: var(--fs-14);
    font-weight: 500;
    color: var(--text-muted);
  }
  .wh button {
    display: flex;
    border-radius: var(--r-4);
    color: var(--interactive-normal);
  }
  .wh button:hover {
    color: var(--interactive-hover);
  }
  .t {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    min-height: 34px;
    margin-bottom: 4px;
    padding: 0 10px;
    border-radius: var(--r-8);
    font-size: var(--fs-14);
    font-weight: 500;
  }
  .t:hover {
    background: var(--bg-nav-hover);
  }
  .t.on {
    background: var(--bg-tab-selected);
  }
  .t i {
    flex: none;
    width: 12px;
    height: 12px;
    margin: 0 4px;
    border-radius: 50%;
  }
  .perms {
    flex: 1;
    min-width: 0;
  }
  h2 {
    margin-bottom: 16px;
    font-size: var(--fs-20);
    font-weight: 500;
    line-height: calc(24px * var(--font-scale));
  }
  .perm {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 24px;
    padding-bottom: 20px;
    margin-bottom: 20px;
    border-bottom: 1px solid var(--line-input);
  }
  .l {
    font-size: var(--fs-16);
    font-weight: 500;
    line-height: calc(20px * var(--font-scale));
  }
  .perm p {
    margin-top: 4px;
    font-size: var(--fs-14);
    line-height: calc(18px * var(--font-scale));
    color: var(--interactive-normal);
  }
  .rm,
  .foot {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: var(--fs-14);
    border-radius: var(--r-4);
  }
  .rm {
    color: var(--danger-text);
    font-weight: 500;
  }
  .rm:hover {
    text-decoration: underline;
  }
  .foot {
    margin-top: 12px;
    color: var(--interactive-normal);
  }
</style>
