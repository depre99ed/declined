<!-- Dernière étape du premier lancement : une boîte aux lettres sur le relais de la communauté, ou rien. -->
<script lang="ts">
  import { vp } from "../../state/viewport.svelte";
  import { words } from "../../util/words";
  import { acceptCommunity } from "../../privacy/community";
  import { openUserSettings } from "../../open";
  import { Clock, EyeOff, Network } from "../../icons";
  import { core } from "../../state/core.svelte";
  import Button from "../ui/Button.svelte";
  import Toggle from "../ui/Toggle.svelte";
  import AuthShell from "./AuthShell.svelte";

  let { ondone }: { ondone: () => void } = $props();
  let busy = $state(false);

  async function accept() {
    busy = true;
    await acceptCommunity();
    busy = false;
    ondone();
  }
  function own() {
    ondone();
    openUserSettings("network", "heberger");
  }
</script>

<AuthShell title="Relais de la communauté" text="Un relais aide deux {words.devices} à se trouver et garde tes messages, chiffrés, quand {words.yours} est éteint. Tu n'en as pas encore ici : celui-ci est ouvert à tous.">
  <ul class="facts">
    <li>
      <span class="fi"><EyeOff size={20} /></span>
      <div><strong>Il ne lit rien.</strong> La personne qui l'héberge voit des heures et des volumes, mais ni tes messages, ni ton adresse IP.</div>
    </li>
    <li>
      <span class="fi"><Network size={20} /></span>
      <div><strong>Il passe par Tor.</strong> Tor cache ton adresse au relais, et sera activé. Les messages mettent quelques secondes ; un appel passe en direct quand c'est possible.</div>
    </li>
    <li>
      <span class="fi"><Clock size={20} /></span>
      <div><strong>Il est petit.</strong> 40 Mo, messages gardés 7 jours. Un relais à toi, ou prêté par un ami, le remplacera tout seul.</div>
    </li>
  </ul>
  {#if core.settings}
    <div class="hide">
      <div>
        <strong>Cacher que j'utilise Tor</strong>
        <p>{!core.canHideTor ? "Cette copie de Declined ne sait pas encore le faire. Ton fournisseur d'accès peut voir que tu utilises Tor, jamais ce que tu y fais." : core.settings.hideTor ? "Ton fournisseur d'accès ne reconnaît pas Tor, mais tout est plus lent : une à deux minutes au démarrage, et parfois autant pour ajouter un ami." : "Ton fournisseur d'accès peut voir que tu utilises Tor, jamais ce que tu y fais. La boîte est prête en une quinzaine de secondes."}</p>
      </div>
      <Toggle label="Cacher que j'utilise Tor" checked={core.hidesTor} disabled={busy || !core.canHideTor} onchange={(v) => core.setSettings({ hideTor: v })} />
    </div>
  {/if}
  <div class="stack">
    <Button size="lg" full loading={busy} onclick={accept} data-autofocus>Utiliser ce relais</Button>
    <Button size="lg" full variant="secondary" disabled={busy} onclick={ondone}>Pas maintenant</Button>
  </div>
  <p class="own">{#if !vp.mobile}Tu peux aussi <button type="button" disabled={busy} onclick={own}>héberger le tien</button>.{" "}{/if}Tout se change dans Paramètres, Relais et réseau.</p>
</AuthShell>

<style>
  .hide {
    display: flex;
    align-items: center;
    gap: 16px;
    margin-bottom: 32px;
    padding-top: 16px;
    border-top: 1px solid var(--line-soft);
  }
  .hide > div {
    flex: 1;
  }
  .hide strong {
    font-weight: 500;
    color: var(--text-normal);
  }
  .hide p {
    margin-top: 4px;
    font-size: var(--fs-14);
    line-height: calc(20px * var(--font-scale));
    color: var(--text-muted);
  }
  .facts {
    display: flex;
    flex-direction: column;
    gap: 16px;
    margin: 32px 0;
  }
  .facts li {
    display: flex;
    gap: 16px;
    font-size: var(--fs-16);
    line-height: calc(22px * var(--font-scale));
    color: var(--text-muted);
  }
  .facts strong {
    font-weight: 500;
    color: var(--text-normal);
  }
  .fi {
    flex: none;
    margin-top: 1px;
    color: var(--interactive-normal);
  }
  .stack {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .own {
    margin-top: 16px;
    font-size: var(--fs-14);
    line-height: calc(18px * var(--font-scale));
    color: var(--text-muted);
  }
  .own button {
    color: var(--link);
  }
  .own button:hover {
    text-decoration: underline;
  }
</style>
