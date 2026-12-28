<!-- Détails de la liaison : ping (courbe des dernières mesures), pertes, retard de lecture, débit. Mesures réelles seulement. -->
<script lang="ts">
  import { untrack } from "svelte";
  import { core } from "../../state/core.svelte";
  import { call } from "../../call/call.svelte";
  import { explain } from "../../call/diagnose";

  const pings = $derived(call.pings);
  const why = $derived(call.trouble ? explain(call.trouble, call.trouble.ids.map((id) => core.displayName(id, call.server?.id)).join(", "), !!call.camera || !!call.screen).text : "");
  const link = $derived(call.link);
  /** Une ligne par personne, dès qu'il y en a plusieurs : on voit tout de suite de qui vient le problème. */
  const people = $derived(link && link.peers.length > 1 ? link.peers : []);
  let delay = $state<number | null>(null);
  let up = $state<number | null>(null);
  let down = $state<number | null>(null);
  let last: { out: number; in: number; at: number } | null = null;

  function sample() {
    const s = call.engine?.stats();
    if (!s) return;
    const rx = Object.values(s.audio.receivers);
    delay = rx.length ? Math.max(...rx.map((r) => r.delay)) : null;
    const now = performance.now();
    if (last) {
      const dt = (now - last.at) / 1000;
      up = ((s.bytesOut - last.out) * 8) / dt / 1e6;
      down = ((s.bytesIn - last.in) * 8) / dt / 1e6;
    }
    last = { out: s.bytesOut, in: s.bytesIn, at: now };
  }
  $effect(() => {
    untrack(sample);
    const t = setInterval(sample, 1000);
    return () => clearInterval(t);
  });

  const max = $derived(Math.max(60, ...pings) * 1.15);
  const line = $derived(pings.map((p, i) => `${(i / (pings.length - 1)) * 232},${48 - (p / max) * 46}`).join(" "));
  const path = $derived.by(() => {
    const l = link?.peers ?? [];
    if (l.some((p) => p.tor)) return "Liaison par un relais et par Tor, plus lente";
    if (l.length && l.every((p) => p.relay)) return core.settings?.relayCalls ? "Liaison par un relais, adresses IP cachées" : "Liaison par un relais, faute de chemin direct";
    return l.some((p) => p.relay) ? "Liaison directe, ou par un relais pour ceux qui cachent leur adresse IP" : "Liaison directe entre les participants";
  });
  const QUALITY = { good: "Bonne", medium: "Moyenne", bad: "Mauvaise" };
  const num = (v: number, d = 1) => v.toLocaleString("fr-FR", { maximumFractionDigits: d });
  const rows = $derived([
    ["Qualité", link ? QUALITY[link.quality] : "—"],
    ["Ping", link?.ping == null ? "—" : `${link.ping} ms`],
    ["Paquets perdus", link?.ping == null ? "—" : `${num(link.loss * 100)} %`],
    ["Retard de lecture", delay === null ? "—" : `${delay} ms`],
    ["Envoi", up === null ? "—" : `${num(up, 2)} Mbit/s`],
    ["Réception", down === null ? "—" : `${num(down, 2)} Mbit/s`],
  ]);
</script>

<div class="card">
  <h2>Détails de la liaison</h2>
  {#if pings.length > 1}
    <svg viewBox="0 0 232 48" width="232" height="48" aria-hidden="true"><polyline points={line} fill="none" stroke="currentColor" stroke-width="1.5" stroke-linejoin="round" /></svg>
  {/if}
  <dl>
    {#each rows as [k, v] (k)}<div><dt>{k}</dt><dd class="tabular">{v}</dd></div>{/each}
  </dl>
  {#if people.length}
    <dl class="people">
      {#each people as p (p.userId)}
        <div>
          <dt class="ellipsis">{core.displayName(p.userId, call.server?.id)}</dt>
          <dd class="tabular">{!p.direct ? (p.relay ? "relais injoignable" : "pas de liaison directe") : p.stalled ? "reconnexion…" : `${p.rtt} ms, ${num(Math.max(p.lossIn, p.lossOut) * 100)} %`}</dd>
        </div>
      {/each}
    </dl>
  {/if}
  {#if why}<p class="why">{why}</p>{/if}
  <p>{path}, chiffrée de bout en bout.</p>
</div>

<style>
  .card {
    width: 264px;
    padding: 16px;
    border-radius: var(--r-8);
    border: 1px solid var(--line-menu);
    background: var(--bg-elevated);
    box-shadow: var(--shadow-pop);
  }
  h2 {
    font-size: var(--fs-16);
    font-weight: 600;
    color: var(--text-strong);
  }
  svg {
    margin-top: 12px;
    color: var(--interactive-normal);
  }
  dl {
    margin: 12px 0;
    display: flex;
    flex-direction: column;
    gap: 6px;
    font-size: var(--fs-14);
    line-height: 18px;
  }
  .why {
    margin-bottom: 8px;
    color: var(--text-normal);
  }
  .people {
    max-height: 160px;
    overflow-y: auto;
    padding-top: 12px;
    border-top: 1px solid var(--line-soft);
  }
  dl div {
    display: flex;
    justify-content: space-between;
    gap: 12px;
  }
  dt {
    color: var(--text-muted);
  }
  dd {
    margin: 0;
    color: var(--text-normal);
  }
  p {
    font-size: var(--fs-12);
    line-height: 16px;
    color: var(--text-muted);
  }
</style>
