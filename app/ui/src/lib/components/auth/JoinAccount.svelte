<!--
  Nouvel appareil d'un compte existant : code lu ou collé, mot de passe d'ici, trois mots à comparer, réception.
  Rien n'est enregistré avant la fin. `code` peut être fourni par une caméra (appli Android).
-->
<script lang="ts">
  import { untrack } from "svelte";
  import { core, errorText } from "../../state/core.svelte";
  import { onboarding } from "../../state/onboarding.svelte";
  import { MIN_PASSWORD, strength } from "../../util/password";
  import AuthShell from "./AuthShell.svelte";
  import PasswordStrength from "./PasswordStrength.svelte";
  import Button from "../ui/Button.svelte";
  import TextInput from "../ui/TextInput.svelte";
  import PasswordInput from "../ui/PasswordInput.svelte";
  import Notice from "../ui/Notice.svelte";
  import Spinner from "../ui/Spinner.svelte";
  import LinkWords from "../settings/LinkWords.svelte";
  import QrScanner from "../mobile/QrScanner.svelte";
  import { QrCode } from "../../icons";
  import { isPhone } from "../../util/platform";

  let { back, ondone, code: scanned = "" }: { back: () => void; ondone: () => void; code?: string } = $props();
  let code = $state(untrack(() => scanned));
  let deviceName = $state(isPhone ? "Téléphone" : "");
  let scanning = $state(false);
  const CODE = /^dcla[a-z2-7]{100,}$/i;
  let password = $state("");
  let again = $state("");
  let submitted = $state(false);
  let busy = $state(false);
  let error = $state<string | null>(null);

  const link = $derived(busy ? core.link : null);
  const codeError = $derived(!submitted ? null : CODE.test(code.replace(/[\s-]/g, "")) ? null : "Ce n'est pas un code d'ajout d'appareil, ou il est incomplet. Il commence par DCLA.");
  const nameError = $derived(submitted && !deviceName.trim() ? "Donne un nom à cet appareil." : null);
  const pwError = $derived(
    !submitted ? null : password.length < MIN_PASSWORD ? `Il faut au moins ${MIN_PASSWORD} caractères.` : strength(password).level === 0 ? "Ce mot de passe est trop facile à deviner." : null,
  );
  const againError = $derived(submitted && !pwError && again !== password ? "Les deux mots de passe sont différents." : null);

  async function join(e: SubmitEvent) {
    e.preventDefault();
    submitted = true;
    if (codeError || nameError || pwError || againError) return;
    core.link = null;
    busy = true;
    error = null;
    onboarding.active = true; // reste ici une fois le compte ouvert, le temps de la dernière question
    try {
      await core.backend.joinAccount({ code, deviceName: deviceName.trim(), password });
      if (core.appState) core.appState.phase = "unlocked";
      await core.load();
      ondone();
    } catch (err) {
      onboarding.active = false;
      const text = errorText(err);
      if (busy) error = text;
      code = ""; // il ne ressert pas
      submitted = false;
    } finally {
      busy = false;
      core.link = null;
    }
  }

  function cancel() {
    void core.backend.cancelJoin();
    busy = false;
  }
</script>

{#if scanning}
  <QrScanner title="Code de ton appareil principal" hint="Sur l'autre appareil : Paramètres, Appareils, Ajouter un appareil." accept={(t) => CODE.test(t.trim())} onread={(t) => { code = t.trim(); scanning = false; }} onclose={() => (scanning = false)} />
{/if}
{#if link && (link.phase === "confirm" || link.phase === "sending")}
  <AuthShell title={link.phase === "confirm" ? "Compare les mots" : "Réception de ton compte"} text={link.phase === "confirm" ? "Ton appareil principal doit montrer les mêmes. Confirme là-bas, pas ici." : "Garde les deux appareils allumés, Declined ouvert."}>
    <div class="col">
      {#if link.phase === "confirm"}
        <LinkWords words={link.words} />
        <Notice tone="warning">Si l'autre écran montre d'autres mots, choisis « Non, refuser » là-bas.</Notice>
      {:else}
        <div class="bar" role="progressbar" aria-valuemin="0" aria-valuemax="100" aria-valuenow={Math.round(link.progress * 100)} aria-label="Réception"><div style:transform="scaleX({link.progress})"></div></div>
      {/if}
      <Button size="lg" full variant="secondary" onclick={cancel}>Annuler</Button>
    </div>
  </AuthShell>
{:else}
  <AuthShell title="Ajouter cet appareil" text="Sur ton appareil principal : Paramètres, Appareils, Ajouter un appareil." back={busy ? undefined : back}>
    <form onsubmit={join} novalidate>
      {#if isPhone}<Button type="button" size="lg" full variant={code ? "secondary" : "primary"} disabled={busy} onclick={() => (scanning = true)}><QrCode size={18} /> Scanner le QR code</Button>{/if}
      <TextInput label="Code de ton appareil principal" hint="Le bouton « Copier le code », à côté du QR code, le donne en texte. Il sert une fois, pendant deux minutes." bind:value={code} error={codeError} autocomplete="off" spellcheck="false" placeholder="DCLA…" data-autofocus disabled={busy} />
      <TextInput label="Nom de cet appareil" hint="Seuls tes propres appareils le voient." bind:value={deviceName} maxlength={40} error={nameError} autocomplete="off" disabled={busy} />
      <PasswordInput label="Mot de passe de cet appareil" bind:value={password} error={pwError} hint="Demandé à chaque ouverture ici. Il peut être différent de celui de ton appareil principal." disabled={busy} />
      <PasswordStrength {password} />
      <PasswordInput label="Confirmer le mot de passe" bind:value={again} error={againError} disabled={busy} />
      {#if error}<Notice tone="danger">{error}</Notice>{/if}
      {#if busy}
        <div class="wait" role="status"><Spinner size={20} /> Recherche de ton appareil principal…</div>
        <p class="tor">Si ton compte passe par Tor, compte une minute.</p>
        <Button type="button" size="lg" full variant="secondary" onclick={cancel}>Annuler</Button>
      {:else}
        <Button type="submit" size="lg" full>Rejoindre mon compte</Button>
      {/if}
    </form>
  </AuthShell>
{/if}

<style>
  form,
  .col {
    display: flex;
    flex-direction: column;
    gap: 16px;
    margin-top: 24px;
  }
  form :global(.label) {
    font-size: var(--fs-16);
  }
  .wait {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 8px;
    font-size: var(--fs-14);
    color: var(--text-muted);
  }
  .tor {
    font-size: var(--fs-14);
    text-align: center;
    color: var(--text-muted);
  }
  .bar {
    height: 8px;
    border-radius: 4px;
    overflow: hidden;
    background: var(--bg-button-secondary);
  }
  .bar div {
    height: 100%;
    background: var(--accent);
    transform-origin: left;
    transition: transform var(--t-mid) var(--ease);
  }
</style>
