<!-- Avertissements de l'appel, sans bloquer : liaison impossible, voix à travers Tor, enregistrement détecté, micro indisponible. -->
<script lang="ts">
  import { core } from "../../state/core.svelte";
  import { call } from "../../call/call.svelte";
  import { CloudOff, CircleDot, MicOff, X } from "../../icons";

  // Gardés le temps de l'appel, même si l'écran d'appel se referme et se rouvre.
  const closed = $derived(call.closedNotices);
  const names = (ids: string[]) => {
    const n = ids.map((id) => core.displayName(id, call.server?.id));
    return n.length < 2 ? n.join("") : `${n.slice(0, -1).join(", ")} et ${n[n.length - 1]}`;
  };
  const others = $derived(call.participants.filter((s) => !core.isMe(s.userId)));
  const list = $derived.by(() => {
    const cut = others.filter((s) => s.directUnavailable).map((s) => s.userId);
    const relayed = call.link?.peers.filter((p) => p.relay && cut.includes(p.userId)).map((p) => p.userId) ?? [];
    const plain = cut.filter((id) => !relayed.includes(id));
    const slow = call.link?.peers.filter((p) => p.tor && !cut.includes(p.userId)).map((p) => p.userId) ?? [];
    const rec = others.filter((s) => core.user(s.userId)?.recordingDetected).map((s) => s.userId);
    const out: { key: string; icon: typeof X; tone: "warn" | "rec"; text: string }[] = [];
    if (call.micError) out.push({ key: `mic:${call.micError}`, icon: MicOff, tone: "rec", text: call.micError });
    if (plain.length) out.push({ key: `cut:${plain.join()}`, icon: CloudOff, tone: "warn", text: `Connexion directe impossible avec ${names(plain)}, vous ne vous entendez pas.` });
    if (relayed.length) out.push({ key: `relay:${relayed.join()}`, icon: CloudOff, tone: "warn", text: `Le relais ne répond pas avec ${names(relayed)}, vous ne vous entendez pas. L'appel ne passe pas en direct, pour ne montrer aucune adresse IP.` });
    if (slow.length) out.push({ key: `tor:${slow.join()}`, icon: CloudOff, tone: "warn", text: `La liaison avec ${names(slow)} traverse Tor : la voix arrive avec du retard et peut couper.` });
    if (rec.length) out.push({ key: `rec:${rec.join()}`, icon: CircleDot, tone: "rec", text: `Logiciel d'enregistrement détecté chez ${names(rec)}. L'appel peut être enregistré.` });
    return out.filter((n) => !closed.includes(n.key));
  });
</script>

<div class="list" role="status">
  {#each list as n (n.key)}
    {@const Icon = n.icon}
    <div class="notice {n.tone}">
      <Icon size={16} />
      <span>{n.text}</span>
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
  button {
    flex: none;
    display: flex;
    margin-top: 1px;
    border-radius: var(--r-4);
    color: var(--interactive-normal);
  }
  button:hover {
    color: var(--interactive-hover);
  }
  @keyframes fade {
    from {
      opacity: 0;
    }
  }
</style>
