<script lang="ts">
  import { isPhone } from "../../util/platform";
  import { words } from "../../util/words";
  import { vp } from "../../state/viewport.svelte";
  import { core, errorText } from "../../state/core.svelte";
  import { ui } from "../../state/ui.svelte";
  import type { FirewallState, RelayConfig } from "../../api/types";
  import Button from "../ui/Button.svelte";
  import Toggle from "../ui/Toggle.svelte";
  import BridgesModal from "../privacy/BridgesModal.svelte";
  import TextInput from "../ui/TextInput.svelte";
  import ConfirmModal from "../ui/ConfirmModal.svelte";
  import Section from "./Section.svelte";
  import Notice from "../ui/Notice.svelte";
  import Row from "./Row.svelte";
  import CommunityRelay from "./CommunityRelay.svelte";
  import { getGoto } from "./settingsNav";

  const s = $derived(core.settings!);
  const goto = getGoto();
  let ticket = $state("");
  let label = $state("");
  let adding = $state(false);
  let torNeeded = $state(false);
  let activating = $state(false);
  let form = $state<HTMLFormElement>();
  async function useTor() {
    activating = true;
    await core.setSettings({ torEnabled: true, ...(s.ghostMode ? {} : { hideTor: false }) });
    activating = false;
    if (core.settings?.torEnabled) form?.requestSubmit();
  }
  let addError = $state<string | null>(null);
  let testing = $state<Record<string, boolean>>({});
  let results = $state<Record<string, { ok: boolean; text: string }>>({});

  const mb = (n: number) => (n >= 2 ** 30 ? `${(n / 2 ** 30).toLocaleString("fr-FR", { maximumFractionDigits: 1 })} Go` : `${Math.round(n / 2 ** 20)} Mo`);

  let firewall = $state<FirewallState | null>(null);
  let allowing = $state(false);
  const readFirewall = async () => void (firewall = await core.backend.firewallStatus());
  $effect(() => void readFirewall());
  async function allowFirewall() {
    allowing = true;
    try {
      if (await core.backend.firewallAllow()) ui.toast("success", "Declined est autorisé dans le pare-feu.");
      else ui.toast("warning", "Demande refusée : rien n'a changé.");
    } catch (e) {
      ui.toast("error", errorText(e));
    } finally {
      await readFirewall();
      allowing = false;
    }
  }

  async function refresh() {
    core.settings = await core.backend.getSettings();
  }

  async function add(e: SubmitEvent) {
    e.preventDefault();
    addError = null;
    if (!ticket.trim().startsWith("declined-relais:")) return void (addError = "Un ticket commence par « declined-relais: ». Copie la ligne entière affichée par le relais.");
    // Relais sans adresse publique : il ne répond qu'à travers Tor.
    const hidden = /^declined-relais:https?:\/\/[a-z2-7]{56}\.onion/i.test(ticket.trim());
    if (hidden && !s.torEnabled) return void (torNeeded = true);
    torNeeded = false;
    adding = true;
    try {
      // Tout juste activé, il lui faut quelques secondes.
      for (let n = 0; hidden && n < 120 && core.tor.status === "connecting"; n++) await new Promise((r) => setTimeout(r, 500));
      await core.backend.addRelay({ ticket: ticket.trim(), label: label.trim() });
      ticket = label = "";
      await refresh();
      ui.toast("success", "Relais ajouté.");
    } catch (err) {
      addError = errorText(err);
    } finally {
      adding = false;
    }
  }

  async function test(r: RelayConfig) {
    testing[r.url] = true;
    delete results[r.url];
    try {
      const t = await core.backend.testRelay({ url: r.url });
      results[r.url] = { ok: t.ok, text: t.ok ? `Répond en ${t.latencyMs ?? "?"} ms` : (t.error ?? "Pas de réponse") };
    } catch (e) {
      results[r.url] = { ok: false, text: errorText(e) };
    } finally {
      testing[r.url] = false;
    }
  }

  function remove(r: RelayConfig) {
    ui.openModal(ConfirmModal, {
      title: `Retirer « ${r.label} »`,
      text: r.isMine ? "C'est ici qu'attendent les messages reçus pendant ton absence. Sans relais, tes amis devront être en ligne en même temps que toi." : "L'appli ne se connectera plus à ce relais.",
      confirm: "Retirer",
      danger: true,
      onconfirm: async () => {
        await core.backend.removeRelay({ url: r.url });
        await refresh();
      },
    });
  }
</script>

<Section id="relais" title="Relais" text="Un relais garde tes messages chiffrés pendant ton absence et aide deux {words.devices} à se trouver. Il ne peut pas les lire, mais il voit ton adresse IP et l'heure de tes connexions.">
  {#if s.relays.length}
    <ul>
      {#each s.relays as r (r.url)}
        <li>
          <div class="top">
            <div class="id">
              <div class="name">{r.label}{#if r.isMine}<span class="mine">Ma boîte aux lettres</span>{/if}</div>
              <div class="url selectable">{r.url}</div>
            </div>
            <span class={["st", r.online === true ? "on" : r.online === false ? "off" : ""]}>{r.online === true ? "Connecté" : r.online === false ? "Injoignable" : "État inconnu"}</span>
            <Button variant="secondary" size="lg" loading={testing[r.url]} onclick={() => test(r)}>Tester</Button>
            {#if !r.community}<Button variant="danger-outline" size="lg" onclick={() => remove(r)}>Retirer</Button>{/if}
          </div>
          {#if r.mailbox}
            <div class="use">
              <div class="bar" role="meter" aria-label="Occupation" aria-valuemin="0" aria-valuemax={r.mailbox.quotaBytes} aria-valuenow={r.mailbox.usedBytes}><span style:width="{Math.min(100, (r.mailbox.usedBytes / Math.max(1, r.mailbox.quotaBytes)) * 100)}%"></span></div>
              <span class="tabular">{mb(r.mailbox.usedBytes)} sur {mb(r.mailbox.quotaBytes)} · {r.mailbox.waiting === 0 ? "aucun message en attente" : r.mailbox.waiting === 1 ? "1 message en attente" : `${r.mailbox.waiting} messages en attente`}</span>
            </div>
          {/if}
          {#if results[r.url]}<p class={["res", { bad: !results[r.url].ok }]} role="status">{results[r.url].text}</p>{/if}
        </li>
      {/each}
    </ul>
  {:else}
    <p class="empty">Aucun relais. Tes messages ne partent que si ton correspondant est en ligne en même temps que toi.</p>
  {/if}
  <form bind:this={form} onsubmit={add}>
    <div class="f1"><TextInput label="Ticket du relais" bind:value={ticket} placeholder="declined-relais:…" error={addError} hint="La commande d'appairage du relais affiche cette ligne." spellcheck="false" autocomplete="off" /></div>
    <div class="f2"><TextInput label="Nom" bind:value={label} placeholder="Maison" maxlength={32} autocomplete="off" /></div>
    <Button type="submit" size="lg" loading={adding} disabled={!ticket.trim()}>Ajouter</Button>
  </form>
  {#if torNeeded}
    <div class="tor">
      <Notice>Ce relais est caché dans le réseau Tor : il faut l'activer pour le joindre. Il sert à trouver tes amis, puis vos {words.devices} se parlent en direct quand c'est possible.</Notice>
      <Button size="lg" loading={activating || adding} onclick={useTor}>Activer Tor et ajouter</Button>
    </div>
  {/if}
  <CommunityRelay />
</Section>

<Section id="heberger" title="Héberger mon relais" text="Un seul relais suffit pour tout un groupe d'amis. Il tourne sur une machine Linux ou un Raspberry Pi, et tu choisis comment on le joint : un port sur ta box, un tunnel, ou Tor.">
  <Row label="Guide pas à pas" text="Comparer les options, installer, relier ton appli, et quoi faire si ça ne marche pas." center>
    {#snippet control()}<Button variant="secondary" size="lg" onclick={() => (ui.pendingLink = "https://github.com/depre99ed/declined/blob/main/docs/RELAY.md")}>Ouvrir le guide</Button>{/snippet}
  </Row>
</Section>

<Section id="partage" title="Prêter mon relais">
  <Row label="Une boîte aux lettres pour mes amis" text="Si tu as installé ton propre relais, tes amis et les membres de tes serveurs y reçoivent une boîte automatiquement : leurs messages les attendent, chiffrés, quand leur {words.device} est éteint. Le relais voit leurs heures de connexion, jamais ce qu'ils disent.">
    {#snippet control()}<Toggle label="Une boîte aux lettres pour mes amis" checked={s.shareRelay} onchange={(v) => core.setSettings({ shareRelay: v })} />{/snippet}
  </Row>
</Section>

{#if !(vp.mobile || isPhone)}
<Section id="parefeu" title="Pare-feu Windows" text="Pour les liaisons directes entre PC, les plus rapides : appels, fichiers et messages.">
  <Row
    label={firewall === "allowed" ? "Declined est autorisé" : firewall === "blocked" ? "Windows bloque Declined" : firewall === "unset" ? "Declined n'est pas encore autorisé" : "Vérification…"}
    text={firewall === "allowed" ? "Rien d'autre à accepter." : "Windows demandera une confirmation d'administrateur, une seule fois. Seul Declined est autorisé, rien d'autre ne change sur ton PC."}
    center
  >
    {#snippet control()}{#if firewall === "blocked" || firewall === "unset"}<Button size="lg" loading={allowing} onclick={allowFirewall}>Autoriser</Button>{/if}{/snippet}
  </Row>
</Section>
{/if}

<Section id="tor" title="Tor" text="Tor cache ton adresse IP à ton relais. Pour la cacher aussi à tes amis et aux membres de tes serveurs, active « Cacher ton adresse IP aux autres » dans Données et confidentialité.">
  <Row label={{ off: "Tor est coupé", connecting: "Connexion à Tor…", ready: "Tes messages passent par Tor", failed: "Tor ne répond pas" }[core.tor.status]} text={core.tor.error ?? (core.tor.status === "connecting" ? "Tu peux déjà lire et écrire : tes messages partiront dès que c'est prêt." : undefined)} center>
    {#snippet control()}<Button variant="secondary" size="lg" onclick={() => goto("privacy", "reseau")}>{s.torEnabled ? "Régler" : "Activer"}</Button>{/snippet}
  </Row>
  <Row label="Ponts Tor" text="Des entrées discrètes vers Tor, pour que ton fournisseur d'accès ne le reconnaisse pas. Declined a les siens ; tu peux en mettre d'autres.">
    {#snippet control()}<Button variant="secondary" size="lg" onclick={() => ui.openModal(BridgesModal, {})}>Configurer</Button>{/snippet}
  </Row>
</Section>

<style>
  .tor {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 12px;
    margin-top: 16px;
  }
  li {
    padding: 16px 0;
    border-bottom: 1px solid var(--line);
  }
  li:first-child {
    padding-top: 0;
  }
  .top {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .id {
    flex: 1;
    min-width: 0;
  }
  .name {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: var(--fs-16);
    font-weight: 500;
    line-height: calc(20px * var(--font-scale));
  }
  .mine {
    padding: 0 6px;
    border-radius: var(--r-4);
    background: var(--bg-nav-selected);
    font-size: var(--fs-12);
    line-height: calc(18px * var(--font-scale));
  }
  .url {
    margin-top: 4px;
    font-size: var(--fs-14);
    color: var(--interactive-normal);
    overflow-wrap: anywhere;
  }
  .st {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    margin-right: 8px;
    font-size: var(--fs-14);
    color: var(--interactive-normal);
  }
  .st::before {
    content: "";
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--status-offline);
  }
  .on::before {
    background: var(--status-online);
  }
  .off::before {
    background: var(--danger);
  }
  .use {
    display: flex;
    align-items: center;
    gap: 12px;
    margin-top: 12px;
    font-size: var(--fs-14);
    color: var(--interactive-normal);
  }
  .bar {
    width: 200px;
    height: 4px;
    border-radius: 2px;
    background: var(--interactive-muted);
    overflow: hidden;
  }
  .bar span {
    display: block;
    height: 100%;
    min-width: 2px;
    background: var(--interactive-hover);
  }
  .res {
    margin-top: 8px;
    font-size: var(--fs-14);
    color: var(--text-normal);
  }
  .res.bad {
    color: var(--danger-text);
  }
  .empty {
    font-size: var(--fs-14);
    line-height: calc(20px * var(--font-scale));
    color: var(--interactive-normal);
  }
  form {
    display: flex;
    align-items: flex-start;
    gap: 8px;
  }
  form :global(.label) {
    font-size: var(--fs-16);
    line-height: calc(20px * var(--font-scale));
  }
  form :global(button.btn) {
    margin-top: calc(20px * var(--font-scale) + 8px);
  }
  .f1 {
    flex: 1;
    min-width: 0;
  }
  .f2 {
    width: 160px;
  }
</style>
