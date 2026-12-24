<!-- Éditeur de rôle (captures 26 et 27) : colonne des rôles, onglets Affichage / Permissions / Gérer les membres. -->
<script lang="ts">
  import { avatarOf } from "../../../util/avatar";
  import type { Permission, Role, Server } from "../../../api/types";
  import { core, errorText } from "../../../state/core.svelte";
  import { ui } from "../../../state/ui.svelte";
  import { Draft, getGuard } from "../../../state/draft.svelte";
  import { canGrant, canManageRole, PERMISSION_GROUPS, rankedRoles } from "../../../util/permissions";
  import { tooltip } from "../../../actions/tooltip";
  import { ArrowLeft, Check, CircleX, Ellipsis, Pencil, Plus, Search } from "../../../icons";
  import Avatar from "../../ui/Avatar.svelte";
  import Button from "../../ui/Button.svelte";
  import Notice from "../../ui/Notice.svelte";
  import TextInput from "../../ui/TextInput.svelte";
  import Toggle from "../../ui/Toggle.svelte";
  import UserTag from "../../user/UserTag.svelte";
  import StyledName from "../../../decor/StyledName.svelte";
  import AddRoleMembersModal from "../AddRoleMembersModal.svelte";

  let { server, roleId = $bindable(), oncreate, onmenu, busy }: { server: Server; roleId: string | null; oncreate: () => void; onmenu: (e: MouseEvent, r: Role) => void; busy: boolean } = $props();
  const guard = getGuard();
  const role = $derived(server.roles.find((r) => r.id === roleId) ?? server.roles[0]);
  const everyone = $derived(role.id === server.id);
  const editable = $derived(canManageRole(server, role));
  const list = $derived([...rankedRoles(server), ...server.roles.filter((r) => r.id === server.id)]);
  let tab = $state<"display" | "perms" | "members">("display");
  const shownTab = $derived(everyone ? "perms" : tab);
  let permQuery = $state("");
  let memberQuery = $state("");

  const COLORS = ["#1abc9c", "#2ecc71", "#3498db", "#9b59b6", "#e91e63", "#f1c40f", "#e67e22", "#e74c3c", "#95a5a6", "#607d8b", "#11806a", "#1f8b4c", "#206694", "#71368a", "#ad1457", "#c27c0e", "#a84300", "#992d22", "#979c9f", "#546e7a"];

  type V = { name: string; color: string | null; color2: string | null; hoist: boolean; mentionable: boolean; permissions: Permission[] };
  const draft = new Draft<V>(() => ({ name: role.name, color: role.color, color2: role.color2 ?? null, hoist: role.hoist, mentionable: role.mentionable, permissions: [...role.permissions].sort() }));
  const v = $derived(draft.value);
  const nameError = $derived(v.name.trim() ? null : "Le rôle doit avoir un nom.");

  async function save() {
    draft.saving = true;
    try {
      await core.backend.updateRole({
        serverId: server.id,
        roleId: role.id,
        ...(everyone ? {} : { name: v.name.trim(), color: v.color, hoist: v.hoist, mentionable: v.mentionable }),
        // La seconde couleur suit toute couleur envoyée : sans elle, le cœur revient à l'uni.
        ...(!everyone && (v.color2 || role.color2) ? { color2: v.color ? v.color2 : null } : {}),
        permissions: $state.snapshot(v.permissions) as Permission[],
      });
      draft.reset();
    } catch (e) {
      ui.toast("error", errorText(e));
    } finally {
      draft.saving = false;
    }
  }
  guard.use(draft, save, () => nameError);

  function setPerm(p: Permission, on: boolean) {
    draft.value.permissions = (on ? [...v.permissions, p] : v.permissions.filter((x) => x !== p)).sort();
  }
  const groups = $derived(
    PERMISSION_GROUPS.map((g) => ({ ...g, perms: g.perms.filter((p) => !(everyone && p.id === "ADMINISTRATOR") && (p.label + " " + p.text).toLowerCase().includes(permQuery.trim().toLowerCase())) })).filter((g) => g.perms.length),
  );
  const members = $derived(server.members.filter((m) => m.roleIds.includes(role.id)));
  const shownMembers = $derived(members.filter((m) => core.displayName(m.userId, server.id).toLowerCase().includes(memberQuery.trim().toLowerCase())));

  async function removeMember(userId: string) {
    const m = server.members.find((x) => x.userId === userId);
    if (!m) return;
    try {
      await core.backend.setMemberRoles({ serverId: server.id, userId, roleIds: m.roleIds.filter((x) => x !== role.id) });
    } catch (e) {
      ui.toast("error", errorText(e));
    }
  }
  const go = (id: string | null) => {
    if (id !== roleId && guard.canLeave()) roleId = id;
  };
  let picker = $state<HTMLInputElement>();
  const custom = $derived(v.color && !COLORS.includes(v.color) ? v.color : null);
  const tabs = $derived(
    everyone
      ? ([["perms", "Permissions"]] as const)
      : ([
          ["display", "Affichage"],
          ["perms", "Permissions"],
          ["members", `Gérer les membres (${members.length})`],
        ] as const),
  );
</script>

<div class="col">
  <div class="back">
    <button type="button" class="b" onclick={() => go(null)}><ArrowLeft size={20} /> Retour</button>
    <button type="button" class="p" aria-label="Créer un rôle" use:tooltip={"Créer un rôle"} disabled={busy} onclick={() => guard.canLeave() && oncreate()}><Plus size={18} /></button>
  </div>
  <div class="rl scroll-thin">
    {#each list as r (r.id)}
      <button type="button" class={["ri", { on: r.id === role.id }]} aria-current={r.id === role.id ? "true" : undefined} onclick={() => go(r.id)}>
        <i style:background={(r.id === role.id ? v.color : r.color) ?? "var(--text-faint)"}></i>
        <span class="ellipsis">{r.id === role.id && !everyone ? v.name || "Sans nom" : r.name}</span>
      </button>
    {/each}
  </div>
</div>
<div class="ed scroll">
  <div class="in">
    <header>
      <h1 class="ellipsis">{everyone ? "Permissions par défaut" : `Modifier le rôle — ${role.name}`}</h1>
      {#if !everyone}<button type="button" class="more" aria-label="Actions sur ce rôle" onclick={(e) => onmenu(e, role)}><Ellipsis size={20} /></button>{/if}
    </header>
    {#if !editable}
      <div class="note"><Notice>Ce rôle est au même niveau que le tien ou au-dessus : tu peux le consulter, pas le modifier.</Notice></div>
    {:else if everyone}
      <div class="note"><Notice>Ces permissions valent pour tous les membres. Un rôle peut en ajouter, pas en retirer.</Notice></div>
    {/if}
    <div class="tabs" role="tablist" aria-label="Réglages du rôle">
      {#each tabs as [id, label] (id)}
        <button type="button" role="tab" aria-selected={shownTab === id} class={{ on: shownTab === id }} onclick={() => (tab = id)}>{label}</button>
      {/each}
    </div>

    {#if shownTab === "display"}
      <fieldset disabled={!editable}>
        <TextInput label="Nom du rôle" bind:value={draft.value.name} maxlength={100} error={nameError} disabled={!editable} />
        <div class="sep"></div>
        <div class="l">Couleur du rôle</div>
        <p class="d">Les membres prennent la couleur de leur rôle coloré le plus haut.</p>
        <div class="colors">
          <button type="button" class="big none" aria-label="Aucune couleur" aria-pressed={!v.color} use:tooltip={"Par défaut"} onclick={() => (draft.value.color = null)}>{#if !v.color}<Check size={22} />{/if}</button>
          <button type="button" class="big" aria-label="Couleur personnalisée" use:tooltip={"Couleur personnalisée"} style:background={custom ?? "transparent"} onclick={() => picker?.click()}>
            {#if custom}<Check size={22} />{/if}<span class="pen"><Pencil size={12} /></span>
          </button>
          <input class="pick" bind:this={picker} type="color" value={v.color ?? "#99aab5"} tabindex="-1" aria-hidden="true" oninput={(e) => (draft.value.color = e.currentTarget.value)} />
          <div class="sw">
            {#each COLORS as c (c)}
              <button type="button" aria-label="Couleur {c}" aria-pressed={v.color === c} style:background={c} onclick={() => (draft.value.color = c)}>{#if v.color === c}<Check size={14} strokeWidth={3} />{/if}</button>
            {/each}
          </div>
        </div>
        <div class="row grad">
          <div><div class="l">Dégradé</div><p class="d">Le nom passe d'une couleur à l'autre. Les membres restés sur une version plus ancienne voient la première.</p></div>
          {#if v.color2}<input class="second" type="color" aria-label="Seconde couleur du dégradé" value={v.color2} oninput={(e) => (draft.value.color2 = e.currentTarget.value)} />{/if}
          <Toggle label="Couleur en dégradé" checked={!!v.color2 && !!v.color} disabled={!editable || !v.color} onchange={(on) => (draft.value.color2 = on ? "#c297ff" : null)} />
        </div>
        <div class="prev" aria-label="Aperçu">
          <Avatar src={avatarOf(core.me)} size={40} alt="" />
          <div><span class="pn"><StyledName name={core.me?.displayName ?? ""} color={v.color} color2={v.color ? v.color2 : null} /></span><p>Voilà à quoi ressemblera ton nom.</p></div>
        </div>
        <div class="sep"></div>
        <div class="row">
          <div><div class="l">Afficher séparément les membres ayant ce rôle</div><p class="d">Le rôle a son propre groupe dans la liste des membres en ligne.</p></div>
          <Toggle label="Afficher séparément" bind:checked={draft.value.hoist} disabled={!editable} />
        </div>
        <div class="sep"></div>
        <div class="row">
          <div><div class="l">Permettre à tout le monde de @mentionner ce rôle</div><p class="d">Les membres qui ont la permission de mentionner tous les rôles peuvent toujours le faire.</p></div>
          <Toggle label="Mentionnable" bind:checked={draft.value.mentionable} disabled={!editable} />
        </div>
      </fieldset>
    {:else if shownTab === "perms"}
      <div class="ps"><TextInput icon={Search} bind:value={permQuery} placeholder="Rechercher des permissions" aria-label="Rechercher des permissions" /></div>
      {#each groups as g, gi (g.title)}
        <div class="gh">
          <h2>{g.title}</h2>
          {#if gi === 0 && !permQuery && editable && v.permissions.length}<button type="button" class="clear" onclick={() => (draft.value.permissions = v.permissions.filter((p) => !canGrant(server, p)))}>Tout retirer</button>{/if}
        </div>
        {#each g.perms as p (p.id)}
          {@const admin = v.permissions.includes("ADMINISTRATOR") && p.id !== "ADMINISTRATOR"}
          {@const grant = canGrant(server, p.id)}
          <div class="perm">
            <div><div class="l">{p.label}</div><p class="d">{p.text}{#if admin}{" "}Déjà donnée par Administrateur.{:else if editable && !grant}{" "}Tu n'as pas cette permission, tu ne peux donc pas la donner.{/if}</p></div>
            <Toggle label={p.label} checked={v.permissions.includes(p.id)} disabled={!editable || !grant || admin} onchange={(on) => setPerm(p.id, on)} />
          </div>
        {/each}
      {:else}
        <p class="d">Aucune permission ne correspond à « {permQuery} ».</p>
      {/each}
    {:else}
      <div class="mt">
        <div class="ms"><TextInput icon={Search} bind:value={memberQuery} placeholder="Rechercher des membres" aria-label="Rechercher des membres" /></div>
        <Button size="lg" disabled={!editable} onclick={() => ui.openModal(AddRoleMembersModal, { serverId: server.id, roleId: role.id })}>Ajouter</Button>
      </div>
      <ul>
        {#each shownMembers as m (m.userId)}
          {@const p = core.isMe(m.userId) ? core.me : core.user(m.userId)}
          <li>
            <Avatar src={core.avatarUrl(m.userId)} size={24} alt="" />
            <span class="mn ellipsis">{core.displayName(m.userId, server.id)}</span>
            <span class="mu ellipsis"><UserTag username={p?.username} tag={p?.tag} /></span>
            {#if editable}<button type="button" aria-label="Retirer {core.displayName(m.userId, server.id)}" use:tooltip={"Retirer du rôle"} onclick={() => removeMember(m.userId)}><CircleX size={20} /></button>{/if}
          </li>
        {:else}
          <li class="none">{members.length ? `Aucun membre ne correspond à « ${memberQuery} ».` : "Personne n'a encore ce rôle."}</li>
        {/each}
      </ul>
    {/if}
  </div>
</div>

<style>
  .grad {
    margin-bottom: 16px;
  }
  .second {
    flex: none;
    width: 44px;
    height: 32px;
    padding: 0;
    border: 1px solid var(--line-button);
    border-radius: var(--r-4);
    background: none;
    cursor: pointer;
  }
  .col {
    flex: none;
    width: 235px;
    display: flex;
    flex-direction: column;
    margin-top: var(--titlebar-h);
    padding: 60px 24px 0 38px;
    border-right: 1px solid var(--line);
  }
  .back {
    display: flex;
    align-items: center;
    justify-content: space-between;
    height: 24px;
    margin: 0 0 24px -2px;
  }
  .b {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: var(--fs-16);
    font-weight: 500;
    border-radius: var(--r-4);
  }
  .p {
    display: flex;
    margin-right: -4px;
    color: var(--interactive-normal);
    border-radius: var(--r-4);
  }
  .p:hover {
    color: var(--interactive-hover);
  }
  .rl {
    flex: 1;
    min-height: 0;
    padding-bottom: 80px;
  }
  .ri {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    min-height: 34px;
    margin-bottom: 4px;
    padding: 0 12px;
    border-radius: var(--r-8);
    font-size: var(--fs-14);
    font-weight: 500;
    color: var(--text-normal);
  }
  .ri:hover {
    background: var(--bg-nav-hover);
  }
  .ri.on {
    background: var(--bg-tab-selected);
  }
  .ri i {
    flex: none;
    width: 12px;
    height: 12px;
    border-radius: 50%;
  }
  .ed {
    flex: 1;
    min-width: 0;
    margin-top: var(--titlebar-h);
  }
  .in {
    width: 100%;
    max-width: 491px;
    padding: 56px 24px 120px;
  }
  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    height: 28px;
  }
  h1 {
    font-size: var(--fs-16);
    font-weight: 600;
  }
  .more {
    display: flex;
    color: var(--interactive-normal);
    border-radius: var(--r-4);
  }
  .more:hover {
    color: var(--interactive-hover);
  }
  .note {
    margin-top: 24px;
  }
  .tabs {
    display: flex;
    gap: 40px;
    margin-top: 16px;
    border-bottom: 1px solid var(--line-input);
  }
  .tabs button {
    height: 40px;
    margin-bottom: -1px;
    border-bottom: 2px solid transparent;
    font-size: var(--fs-14);
    font-weight: 600;
    color: var(--interactive-normal);
    white-space: nowrap;
  }
  .tabs button:hover {
    color: var(--interactive-hover);
  }
  .tabs .on {
    color: var(--text-normal);
    border-color: var(--accent);
  }
  fieldset {
    min-width: 0;
    margin: 0;
    padding: 24px 0 0;
    border: 0;
  }
  fieldset :global(.label),
  .l {
    font-size: var(--fs-16);
    font-weight: 500;
    line-height: calc(20px * var(--font-scale));
  }
  .d {
    margin-top: 4px;
    font-size: var(--fs-14);
    line-height: calc(18px * var(--font-scale));
    color: var(--interactive-normal);
  }
  .sep {
    height: 1px;
    margin: 24px 0;
    background: var(--line-input);
  }
  .colors {
    position: relative;
    display: flex;
    gap: 10px;
    margin-top: 8px;
  }
  .big {
    position: relative;
    flex: none;
    width: 66px;
    height: 50px;
    display: flex;
    align-items: center;
    justify-content: center;
    border: 1px solid var(--line-input);
    border-radius: var(--r-4);
    color: var(--white);
  }
  .big.none {
    background: #99aab5;
  }
  .pen {
    position: absolute;
    top: 4px;
    right: 4px;
  }
  .pick {
    position: absolute;
    left: 76px;
    bottom: 0;
    width: 66px;
    height: 1px;
    opacity: 0;
    pointer-events: none;
  }
  .sw {
    display: grid;
    grid-template-columns: repeat(10, 20px);
    gap: 10px;
  }
  .sw button {
    width: 20px;
    height: 20px;
    display: flex;
    align-items: center;
    justify-content: center;
    border-radius: 6px;
    color: var(--white);
  }
  .prev {
    display: flex;
    gap: 16px;
    margin-top: 16px;
    padding: 12px 16px;
    border: 1px solid var(--line-input);
    border-radius: var(--r-8);
  }
  .pn {
    font-size: var(--fs-16);
    font-weight: 600;
    line-height: calc(22px * var(--font-scale));
    color: var(--text-strong);
  }
  .prev p {
    font-size: var(--fs-16);
    line-height: calc(22px * var(--font-scale));
    color: var(--text-message);
  }
  .row,
  .perm {
    display: flex;
    justify-content: space-between;
    gap: 24px;
  }
  .ps {
    margin-top: 16px;
  }
  .gh {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    margin: 32px 0 12px;
  }
  h2 {
    font-size: var(--fs-20);
    font-weight: 500;
    line-height: calc(24px * var(--font-scale));
  }
  .clear {
    font-size: var(--fs-14);
    font-weight: 500;
    color: var(--link);
    border-radius: var(--r-4);
  }
  .clear:hover {
    text-decoration: underline;
  }
  .perm {
    padding-bottom: 24px;
    margin-bottom: 24px;
    border-bottom: 1px solid var(--line-input);
  }
  .mt {
    display: flex;
    gap: 8px;
    margin: 16px 0 8px;
  }
  .ms {
    flex: 1;
  }
  li {
    display: flex;
    align-items: center;
    gap: 10px;
    height: 44px;
    padding: 0 8px;
    border-radius: var(--r-8);
    font-size: var(--fs-16);
  }
  li:hover {
    background: var(--bg-nav-hover);
  }
  .mn {
    font-weight: 500;
  }
  .mu {
    flex: 1;
    font-size: var(--fs-14);
    color: var(--interactive-normal);
  }
  li button {
    display: flex;
    color: var(--interactive-normal);
    border-radius: 50%;
  }
  li button:hover {
    color: var(--interactive-hover);
  }
  li.none {
    padding: 0;
    color: var(--text-muted);
    background: none;
  }
  @media (max-width: 1180px) {
    .in {
      padding-top: 104px;
    }
  }
</style>
