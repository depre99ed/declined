<!-- Avertissements de l'appel, sans bloquer : liaison impossible, voix à travers Tor, enregistrement détecté, micro indisponible. -->
<script lang="ts">
  import { core } from "../../state/core.svelte";
  import { call } from "../../call/call.svelte";
  import { vp } from "../../state/viewport.svelte";
  import { explain } from "../../call/diagnose";
  import { CloudOff, CircleDot, MicOff, WifiOff, X } from "../../icons";

  // Gardés le temps de l'appel, même si l'écran d'appel se referme et se rouvre.
  const closed = $derived(call.closedNotices);
  const names = (ids: string[]) => {
    const n = ids.map((id) => core.displayName(id, call.server?.id));
    return n.length < 2 ? n.join("") : `${n.slice(0, -1).join(", ")} et ${n[n.length - 1]}`;
  };
  /** Personnes entendues à travers Tor. Les premières secondes, c'est normal : l'appel commence toujours ainsi. */
  const slow = $derived(call.link?.peers.filter((p) => p.tor && !call.participants.some((s) => s.userId === p.userId && s.directUnavailable)).map((p) => p.userId) ?? []);
  const viaTor = $derived(slow.length > 0);
  let settled = $state(false);
  $effect(() => {
    settled = false;
    if (!viaTor) return;
    const t = setTimeout(() => (settled = true), 10_000);
    return () => clearTimeout(t);
  });
  /** Pourquoi pas en direct, d'après ce qu'on sait vraiment. */
  const why = $derived.by(() => {
    if (core.settings?.relayCalls) return " Tu caches ton adresse IP : l'appel ne passe jamais en direct.";
    if (!settled) return "";
    const p = core.call?.passage;
    if (p === "asking") return " Declined demande à ta box d'ouvrir un passage…";
    if (p === "open") return " Ta box a ouvert un passage, mais la liaison directe n'aboutit pas : l'autre personne cache peut-être son adresse IP.";
    if (p === "shared") return " Pas de liaison directe : ton opérateur partage ton adresse entre plusieurs clients, ta box ne peut pas ouvrir de passage.";
    if (p === "refused") return " Pas de liaison directe : ta box n'a pas voulu ouvrir de passage.";
    return " Vos deux box n'ont pas trouvé de chemin direct, ou l'autre personne cache son adresse IP.";
  });
  const canOpen = $derived(settled && !vp.mobile &&!!core.settings && !core.settings.openPort && !core.settings.relayCalls && !core.settings.ghostMode);
  const others = $derived(call.participants.filter((s) => !core.isMe(s.userId)));
  const list = $derived.by(() => {
    const cut = others.filter((s) => s.directUnavailable).map((s) => s.userId);
    const relayed = call.link?.peers.filter((p) => p.relay && cut.includes(p.userId)).map((p) => p.userId) ?? [];
    const plain = cut.filter((id) => !relayed.includes(id));
    const rec = others.filter((s) => core.user(s.userId)?.recordingDetected).map((s) => s.userId);
    const out: { key: string; icon: typeof X; tone: "warn" | "rec"; text: string; open?: boolean }[] = [];
    if (call.micError) out.push({ key: `mic:${call.micError}`, icon: MicOff, tone: "rec", text: call.micError });
    if (plain.length) out.push({ key: `cut:${plain.join()}`, icon: CloudOff, tone: "warn", text: `Connexion directe impossible avec ${names(plain)}, vous ne vous entendez pas.` });
    if (relayed.length) out.push({ key: `relay:${relayed.join()}`, icon: CloudOff, tone: "warn", text: `Le relais ne répond pas avec ${names(relayed)}, vous ne vous entendez pas. L'appel ne passe pas en direct, pour ne montrer aucune adresse IP.` });
    if (slow.length) out.push({ key: `tor:${slow.join()}`, icon: CloudOff, tone: "warn", text: `La liaison avec ${names(slow)} traverse Tor : la voix arrive avec du retard et peut couper.${why}`, open: canOpen });
    const t = call.trouble;
    if (t) out.push({ key: `link:${t.who}:${t.ids.join()}`, icon: WifiOff, tone: "warn", text: explain(t, names(t.ids), !!call.camera || !!call.screen).text });
    if (rec.length) out.push({ key: `rec:${rec.join()}`, icon: CircleDot, tone: "rec", text: `Logiciel d'enregistrement détecté chez ${names(rec)}. L'appel peut être enregistré.` });
    return out.filter((n) => !closed.includes(n.key));
  });
</script>

<div class="list" role="status">
  {#each list as n (n.key)}
    {@const Icon = n.icon}
    <div class="notice {n.tone}">
      <Icon size={16} />
      <span>{n.text}{#if n.open}{" "}<button type="button" class="lnk" onclick={() => core.setSettings({ openPort: true })}>Ouvrir un passage sur ma box</button>{/if}</span>
      <button type="button" aria-label="Masquer cet avertissement" onclick={() => call.closedNotices.push(n.key)}><X size={16} /></button>
    </div>
  {/each}
</div>

<style>
  .list {
    display: flex;
    flex-direction: column;
    align-items: flex-end;
    gap: 8px;
  }
  .notice {
    max-width: 420px;
    display: flex;
    align-items: flex-start;
    gap: 8px;
    padding: 8px 10px 8px 12px;
    border-radius: var(--r-8);
    border: 1px solid var(--line-menu);
    background: var(--bg-elevated);
    box-shadow: var(--shadow-pop);
    font-size: var(--fs-14);
    line-height: 18px;
    color: var(--text-normal);
    pointer-events: auto;
    animation: fade var(--t-mid) var(--ease);
  }
  .notice > :global(svg) {
    flex: none;
    margin-top: 1px;
  }
  .warn > :global(svg) {
    color: var(--warning);
  }
  .rec > :global(svg) {
    color: var(--danger);
  }
  .lnk {
    display: inline;
    margin: 0;
    color: var(--link);
  }
  .lnk:hover {
    color: var(--link);
    text-decoration: underline;
  }
  button:not(.lnk) {
    flex: none;
    display: flex;
    margin-top: 1px;
    border-radius: var(--r-4);
    color: var(--interactive-normal);
  }
  button:not(.lnk):hover {
    color: var(--interactive-hover);
  }
  @keyframes fade {
    from {
      opacity: 0;
    }
  }
</style>
