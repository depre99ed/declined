<!-- Création et gestion des codes d'invitation (ami ou serveur) : usages, durée, révocation. -->
<script lang="ts">
  import { core, errorText } from "../../state/core.svelte";
  import { ui } from "../../state/ui.svelte";
  import type { Invite } from "../../api/types";
  import { copyText } from "../../util/clipboard";
  import { durationLabel, shortDate, timeOnly } from "../../util/format";
  import { Copy, Check, Trash2 } from "../../icons";
  import Button from "../ui/Button.svelte";
  import Select from "../ui/Select.svelte";
  import Spinner from "../ui/Spinner.svelte";
  import Notice from "../ui/Notice.svelte";
  import { openUserSettings } from "../../open";

  let { kind, serverId, channelId, stamp = 0 }: { kind: "friend" | "server"; serverId?: string; channelId?: string; /** Change quand un code est créé ailleurs. */ stamp?: number } = $props();

  let maxUses = $state(kind === "friend" ? 1 : 0);
  let expires = $state<number | null>(kind === "friend" ? 86400 : 604800);
  let created = $state<Invite | null>(null);
  let list = $state<Invite[]>([]);
  let loading = $state(true);
  let busy = $state(false);
  let copied = $state(false);

  $effect(() => {
    void stamp;
    refresh();
  });

  /** Qui pourra me joindre avec ce code ? */
  const reach = $derived.by(() => {
    const s = core.settings;
    if (!s) return "ok";
    // Le premier passage par Tor prend du temps : un code fait avant ne contiendrait pas mon relais.
    if (!s.relays.length) return s.communityRelay && s.torEnabled ? "soon" : "none";
    if (s.relays.some((r) => !/\.onion\/?$/.test(r.url))) return "ok";
    return s.torEnabled ? "tor" : "tor_off";
  });
  function openRelays() {
    ui.closeModal();
    openUserSettings("network");
  }

  async function refresh() {
    loading = true;
    try {
      list = kind === "friend" ? await core.backend.listFriendInvites() : await core.backend.listServerInvites({ serverId: serverId! });
    } catch (e) {
      ui.toast("error", errorText(e));
    } finally {
      loading = false;
    }
  }

  async function create() {
    busy = true;
    try {
      created =
        kind === "friend"
          ? await core.backend.createFriendInvite({ maxUses, expiresInSeconds: expires })
          : await core.backend.createServerInvite({ serverId: serverId!, channelId, maxUses, expiresInSeconds: expires });
      copied = false;
      await refresh();
    } catch (e) {
      ui.toast("error", errorText(e));
    } finally {
      busy = false;
    }
  }

  async function copy(code: string) {
    if (!(await copyText(code))) return;
    copied = true;
    setTimeout(() => (copied = false), 1500);
  }

  async function revoke(code: string) {
    await core.backend.revokeInvite({ code });
    if (created?.code === code) created = null;
    await refresh();
  }

  const active = $derived(list.filter((i) => !i.revoked && (i.expiresAt === null || i.expiresAt > Date.now()) && (i.maxUses === 0 || i.uses < i.maxUses)));
</script>

{#if !core.isMain}
  <Notice>Les codes d'invitation se créent sur ton appareil principal : les mots de vérification de tes amis portent sur lui.</Notice>
{:else}
<div class="creator">
  {#if reach === "none"}
    <Notice tone="warning">Tu n'as pas de relais : ce code marchera seulement sur ton réseau, pas par Internet. Si ton ami a un relais, demande-lui plutôt son code et colle-le ici, dans Ajouter. <button type="button" class="lnk" onclick={openRelays}>Ajouter un relais</button></Notice>
  {:else if reach === "soon"}
    <Notice tone="warning">Ton relais se prépare à travers Tor : compte une à deux minutes la première fois. Attends que ce message disparaisse, sinon ton code marchera seulement sur ton réseau. <button type="button" class="lnk" onclick={openRelays}>Voir où il en est</button></Notice>
  {:else if reach === "tor_off"}
    <Notice tone="warning">Ton relais n'est joignable que par Tor, qui est coupé ici : personne ne pourra te joindre avec ce code. <button type="button" class="lnk" onclick={openRelays}>Régler Tor</button></Notice>
  {:else if reach === "tor"}
    <Notice>Ton relais est caché dans Tor. L'appli proposera à cette personne d'activer Tor elle aussi.</Notice>
  {/if}
  <div class="opts">
    <div class="opt">
      <span class="lab">Nombre d'utilisations</span>
      <Select
        label="Nombre d'utilisations"
        bind:value={maxUses}
        options={[
          { value: 1, label: "1 utilisation" },
          { value: 5, label: "5 utilisations" },
          { value: 10, label: "10 utilisations" },
          { value: 25, label: "25 utilisations" },
          { value: 0, label: "Illimité" },
        ]}
      />
    </div>
    <div class="opt">
      <span class="lab">Expire après</span>
      <Select
        label="Expire après"
        bind:value={expires}
        options={[1800, 3600, 21600, 43200, 86400, 604800, null].map((v) => ({ value: v, label: durationLabel(v) }))}
      />
    </div>
  </div>
  <Button onclick={create} loading={busy}>Générer un nouveau code</Button>

  {#if created}
    <div class="code" aria-live="polite">
      <code class="selectable">{created.code}</code>
      <Button size="sm" variant={copied ? "success" : "primary"} onclick={() => copy(created!.code)}>
        {#if copied}<Check size={16} /> Copié{:else}<Copy size={16} /> Copier{/if}
      </Button>
    </div>
    <p class="note">Transmets ce code hors de l'appli (en personne, par SMS…). La personne verra des mots de vérification : comparez-les ensemble avant d'accepter.</p>
  {/if}

  <h3>Codes actifs</h3>
  {#if loading}
    <div class="center"><Spinner size={20} /></div>
  {:else if !active.length}
    <p class="empty">Aucun code actif.</p>
  {:else}
    <ul class="list">
      {#each active as inv (inv.code)}
        <li>
          <code class="selectable">{inv.code}</code>
          <span class="meta tabular">{inv.uses}/{inv.maxUses || "∞"} · {inv.expiresAt ? `expire le ${shortDate(inv.expiresAt)} à ${timeOnly(inv.expiresAt)}` : "sans expiration"}</span>
          <button class="rev" type="button" aria-label="Révoquer {inv.code}" onclick={() => revoke(inv.code)}><Trash2 size={16} /> Révoquer</button>
        </li>
      {/each}
    </ul>
  {/if}
</div>
{/if}

<style>
  .lnk {
    color: var(--link);
  }
  .lnk:hover {
    text-decoration: underline;
  }
  .creator {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .opts {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 12px;
  }
  .opt {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .lab,
  h3 {
    font-size: var(--fs-12);
    font-weight: 600;
    color: var(--text-muted);
  }
  h3 {
    margin-top: 8px;
  }
  .code {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 8px 8px 8px 12px;
    border-radius: var(--r-8);
    border: 1px solid var(--line-input);
    background: var(--bg-input-alt);
  }
  code {
    font-family: var(--font-code);
    font-size: var(--fs-14);
    line-height: calc(18px * var(--font-scale));
    overflow-wrap: anywhere;
    color: var(--text-strong);
    flex: 1;
    letter-spacing: 0.04em;
  }
  .note,
  .empty {
    font-size: var(--fs-12);
    color: var(--text-muted);
    line-height: calc(16px * var(--font-scale));
  }
  .center {
    display: flex;
    justify-content: center;
  }
  .list li {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 8px 0;
    border-top: 1px solid var(--line);
  }
  .list code {
    width: 180px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    flex: none;
  }
  .meta {
    flex: 1;
    font-size: var(--fs-12);
    color: var(--text-muted);
  }
  .rev {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    font-size: var(--fs-12);
    font-weight: 500;
    color: var(--danger-text);
    border-radius: var(--r-4);
  }
  .rev:hover {
    text-decoration: underline;
  }
</style>
