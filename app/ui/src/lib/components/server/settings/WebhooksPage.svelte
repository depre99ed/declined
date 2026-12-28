<!-- Webhooks d'un serveur. Tous ceux qui gèrent le serveur voient la liste ; seul le porteur connaît l'adresse. -->
<script lang="ts">
  import type { Server, Webhook } from "../../../api/types";
  import { core } from "../../../state/core.svelte";
  import { ui } from "../../../state/ui.svelte";
  import { vp } from "../../../state/viewport.svelte";
  import Button from "../../ui/Button.svelte";
  import Notice from "../../ui/Notice.svelte";
  import WebhookList from "../../webhooks/WebhookList.svelte";
  import WebhookModal from "../../webhooks/WebhookModal.svelte";
  import PageHead from "./PageHead.svelte";

  let { server }: { server: Server } = $props();
  const MAX = 30;
  const place = $derived({ serverId: server.id });
  const list = $derived([...server.webhooks].sort((a, b) => a.createdAt - b.createdAt));
  function sub(w: Webhook) {
    const c = server.channels.find((c) => c.id === w.channelId)?.name;
    return `${c ? `#${c}` : "Salon supprimé"} · porté par ${core.isMe(w.ownerId) ? "toi" : core.displayName(w.ownerId, server.id)}`;
  }
</script>

<PageHead title="Webhooks" text="Un webhook laisse un logiciel poster dans un salon : des clips de Rewind, le résultat d'un script, une alerte. Il a son nom et sa photo." />
{#if vp.mobile}
  <Notice>Un webhook se crée sur le PC où tourne le logiciel qui doit poster : son adresse ne marche que là.</Notice>
{:else}
  <Button size="lg" onclick={() => ui.openModal(WebhookModal, { place })} disabled={list.length >= MAX}>Nouveau webhook</Button>
{/if}

{#if list.length}
  <div class="list"><WebhookList {place} {list} {sub} /></div>
{:else}
  <div class="none">
    <h2>Aucun webhook</h2>
    <p>{vp.mobile ? "Ceux créés sur un PC apparaîtront ici." : "Crées-en un, copie son adresse, puis colle-la dans le logiciel qui doit poster."}</p>
  </div>
{/if}
<p class="note">L'adresse marche sur le PC où le webhook a été créé, tant que Declined y est ouvert. Pour un autre PC, ou un site comme GitHub, ajoute une passerelle : un bot à laisser allumé, qui porte le webhook. Qui connaît une adresse peut poster : si elle a fuité, change-la.</p>

<style>
  .list,
  .none {
    margin-top: 32px;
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
  .note {
    margin-top: 24px;
    font-size: var(--fs-14);
    line-height: calc(18px * var(--font-scale));
    color: var(--text-muted);
  }
</style>
