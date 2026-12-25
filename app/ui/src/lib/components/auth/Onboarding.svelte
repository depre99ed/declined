<!-- Premier lancement : présentation, création de l'identité, fichier de secours, restauration, ou ajout de cet
     appareil à un compte qui existe déjà. -->
<script lang="ts">
  import { vp } from "../../state/viewport.svelte";
  import { words } from "../../util/words";
  import { core, errorText } from "../../state/core.svelte";
  import { onboarding } from "../../state/onboarding.svelte";
  import { MIN_PASSWORD, strength } from "../../util/password";
  import { NAMES_HELP, normalizeUsername, usernameError } from "../../util/username";
  import { describePath } from "../../util/files";
  import { UserX, Network, KeyRound, FolderOpen } from "../../icons";
  import AuthShell from "./AuthShell.svelte";
  import PasswordStrength from "./PasswordStrength.svelte";
  import BackupForm from "./BackupForm.svelte";
  import JoinAccount from "./JoinAccount.svelte";
  import Button from "../ui/Button.svelte";
  import TextInput from "../ui/TextInput.svelte";
  import PasswordInput from "../ui/PasswordInput.svelte";
  import Notice from "../ui/Notice.svelte";
  import PrivacySetup from "../privacy/PrivacySetup.svelte";
  import CommunityStep from "./CommunityStep.svelte";

  let step = $state<"welcome" | "firewall" | "create" | "backup" | "privacy" | "relay" | "restore" | "join">(core.ready ? "backup" : "welcome"); // coffre déjà créé : on reprend où ça s'était arrêté
  let displayName = $state("");
  let username = $state("");
  let usernameTouched = $state(false);
  let password = $state("");
  let again = $state("");
  let busy = $state(false);
  let submitted = $state(false);
  let error = $state<string | null>(null);

  // Pare-feu : demandé avant la création, car c'est elle qui démarre le réseau. Sinon Windows affiche son
  // propre message, et le fermer sans accepter bloque l'appli.
  let after = $state<"create" | "restore" | "join">("create");
  async function begin(next: typeof after) {
    after = next;
    go(vp.mobile || (await core.backend.firewallStatus().catch(() => "allowed")) === "allowed" ? next : "firewall");
  }
  async function allowFirewall() {
    busy = true;
    error = null;
    try {
      if (await core.backend.firewallAllow()) go(after);
      else error = "Demande refusée. Tu pourras le faire plus tard dans Paramètres, Relais et réseau.";
    } catch (e) {
      error = errorText(e);
    } finally {
      busy = false;
    }
  }

  // Restauration
  let file = $state<string | null>(null);
  let backupPassword = $state("");

  $effect(() => {
    if (!usernameTouched) username = normalizeUsername(displayName);
  });

  const nameError = $derived(submitted && !displayName.trim() ? "Choisis un nom d'affichage." : null);
  const userError = $derived(submitted || (usernameTouched && username.length > 0) ? usernameError(username) : null);
  const pwError = $derived(
    !submitted ? null : password.length < MIN_PASSWORD ? `Il faut au moins ${MIN_PASSWORD} caractères.` : strength(password).level === 0 ? "Ce mot de passe est trop facile à deviner." : null,
  );
  const againError = $derived(submitted && !pwError && again !== password ? "Les deux mots de passe sont différents." : null);

  function go(s: typeof step) {
    core.wiped = false;
    step = s;
    submitted = false;
    error = null;
    password = again = backupPassword = "";
  }

  async function create(e: SubmitEvent) {
    e.preventDefault();
    submitted = true;
    if (nameError || userError || pwError || againError) return;
    busy = true;
    error = null;
    onboarding.active = true;
    try {
      await core.backend.createIdentity({ username, displayName: displayName.trim(), password });
      if (core.appState) core.appState.phase = "unlocked";
      await core.load();
      await core.setSettings({ setupDone: false });
      go("backup");
    } catch (err) {
      onboarding.active = false;
      error = errorText(err);
    } finally {
      busy = false;
    }
  }

  async function pick() {
    const [p] = await core.backend.pickFiles({ multiple: false });
    if (p) file = p;
  }

  async function restore(e: SubmitEvent) {
    e.preventDefault();
    submitted = true;
    if (!file || !backupPassword || pwError || againError) return;
    busy = true;
    error = null;
    try {
      await core.backend.importBackup({ path: file, backupPassword, newPassword: password });
      if (core.appState) core.appState.phase = "unlocked";
      await core.load();
    } catch (err) {
      error = err instanceof Error && err.message === "wrong_password" ? "Mot de passe du fichier incorrect." : String(err) === "wrong_password" ? "Mot de passe du fichier incorrect." : errorText(err);
    } finally {
      busy = false;
    }
  }

  // Après la confidentialité (un préréglage choisit aussi Tor, dont ce relais a besoin), ou sur un nouvel appareil :
  // chacun a sa propre boîte aux lettres.
  async function relay() {
    const c = await core.backend.getCommunityRelay({}).catch(() => null);
    if (c?.available && c.state === "off" && !core.settings?.relays.length) go("relay");
    else finish();
  }
  const finish = () => {
    onboarding.active = false;
    void core.setSettings({ setupDone: true });
  };
</script>

{#if step === "welcome"}
  <AuthShell title="Bienvenue dans Declined" text="Une messagerie chiffrée, {words.across}.">
    {#if core.wiped}<div class="wiped"><Notice tone="warning">Trop de mots de passe faux : tout a été effacé de {words.here}. Avec un fichier de secours, tu peux retrouver ton identité.</Notice></div>{/if}
    <ul class="facts">
      <li>
        <span class="fi"><UserX size={20} /></span>
        <div><strong>Pas de compte.</strong> Ni e-mail, ni numéro de téléphone : ton identité est une clé créée ici.</div>
      </li>
      <li>
        <span class="fi"><Network size={20} /></span>
        <div><strong>Pas de serveur central.</strong> Tes messages vont {words.across}. Un relais que tu choisis peut garder, chiffrés, ceux des absents.</div>
      </li>
      <li>
        <span class="fi"><KeyRound size={20} /></span>
        <div><strong>Tes clés restent sur {words.here}.</strong> Personne ne peut les retrouver à ta place.</div>
      </li>
    </ul>
    <div class="stack">
      <Button size="lg" full onclick={() => begin("create")} data-autofocus>Créer mon identité</Button>
      <Button size="lg" full variant="secondary" onclick={() => begin("restore")}>Restaurer un fichier de secours</Button>
      <Button size="lg" full variant="secondary" onclick={() => begin("join")}>J'utilise déjà Declined sur un autre appareil</Button>
    </div>
  </AuthShell>
{:else if step === "firewall"}
  <AuthShell title="Autoriser Declined dans Windows" text="Ton PC pourra parler directement à celui de tes amis : appels, gros fichiers, même réseau." back={() => go("welcome")}>
    <div class="stack airy">
      <Notice>Windows va demander une confirmation d'administrateur, une seule fois. Elle ne concerne que Declined : rien d'autre ne change sur ton PC.</Notice>
      {#if error}<p class="err" role="alert">{error}</p>{/if}
      <Button size="lg" full loading={busy} onclick={allowFirewall} data-autofocus>Autoriser</Button>
      <Button size="lg" full variant="secondary" disabled={busy} onclick={() => go(after)}>Plus tard</Button>
    </div>
  </AuthShell>
{:else if step === "create"}
  <AuthShell title="Créer mon identité" text="Tu pourras changer ces deux noms plus tard." back={() => go("welcome")}>
    <form onsubmit={create} novalidate>
      <TextInput label="Nom d'affichage" hint="Celui que tes amis voient partout. Majuscules, accents et espaces acceptés." bind:value={displayName} maxlength={32} error={nameError} autocomplete="off" data-autofocus disabled={busy} />
      <TextInput
        label="Nom de compte"
        hint={"2 à 32 caractères : lettres, chiffres, point et tiret bas. " + NAMES_HELP}
        bind:value={username}
        maxlength={32}
        error={userError}
        autocomplete="off"
        spellcheck="false"
        disabled={busy}
        oninput={() => {
          usernameTouched = true;
          username = normalizeUsername(username);
        }}
      />
      <PasswordInput label="Mot de passe" bind:value={password} error={pwError} hint="Demandé à chaque ouverture de l'appli sur {words.here}." disabled={busy} />
      <PasswordStrength {password} />
      <PasswordInput label="Confirmer le mot de passe" bind:value={again} error={againError} disabled={busy} />
      <Notice tone="warning">Un mot de passe oublié ne se récupère pas. Le seul recours est un fichier de secours, proposé à l'étape suivante.</Notice>
      {#if error}<p class="err" role="alert">{error}</p>{/if}
      <Button type="submit" size="lg" full loading={busy}>Créer mon identité</Button>
    </form>
  </AuthShell>
{:else if step === "backup"}
  <AuthShell title="Créer un fichier de secours" text="Il permet de retrouver ton identité sur {words.another}, ou si celui-ci tombe en panne. Range-le ailleurs que sur {words.here}.">
    <div class="pad">
      <BackupForm ondone={() => go("privacy")}>
        {#snippet secondary()}<Button variant="secondary" size="lg" onclick={() => go("privacy")}>Plus tard</Button>{/snippet}
      </BackupForm>
      <p class="later">Tu pourras le créer plus tard dans Paramètres, Compte.</p>
    </div>
  </AuthShell>
{:else if step === "privacy"}
  <PrivacySetup ondone={relay} />
{:else if step === "relay"}
  <CommunityStep ondone={finish} />
{:else if step === "join"}
  <JoinAccount back={() => go("welcome")} ondone={relay} />
{:else}
  <AuthShell title="Restaurer un fichier de secours" text="Ton identité et tes contacts seront recréés sur {words.here}." back={() => go("welcome")}>
    <form onsubmit={restore} novalidate>
      <div class="file">
        <span class="lab">Fichier de secours</span>
        <button type="button" class="pick" class:invalid={submitted && !file} onclick={pick} data-autofocus disabled={busy}>
          <FolderOpen size={18} />
          <span class="ellipsis">{file ? describePath(file).name : "Choisir un fichier .declined"}</span>
        </button>
        {#if submitted && !file}<p class="err">Choisis d'abord ton fichier de secours.</p>{/if}
      </div>
      <PasswordInput label="Mot de passe du fichier" bind:value={backupPassword} error={submitted && !backupPassword ? "Saisis le mot de passe choisi à la création du fichier." : error} autocomplete="current-password" disabled={busy} />
      <div class="line"></div>
      <PasswordInput label="Nouveau mot de passe de l'appli" bind:value={password} error={pwError} hint="Demandé à chaque ouverture sur {words.here}." disabled={busy} />
      <PasswordStrength {password} />
      <PasswordInput label="Confirmer le nouveau mot de passe" bind:value={again} error={againError} disabled={busy} />
      <Button type="submit" size="lg" full loading={busy}>Restaurer</Button>
    </form>
  </AuthShell>
{/if}

<style>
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
  .wiped {
    margin-top: 24px;
  }
  .stack {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .airy {
    margin-top: 24px;
  }
  .airy > :global(.notice) {
    margin-bottom: 16px;
  }
  form {
    display: flex;
    flex-direction: column;
    gap: 16px;
    margin-top: 24px;
  }
  form :global(.label) {
    font-size: var(--fs-16);
  }
  .pad {
    margin-top: 24px;
  }
  .later {
    margin-top: 16px;
    font-size: var(--fs-14);
    color: var(--text-muted);
    text-align: right;
  }
  .lab {
    font-size: var(--fs-16);
    font-weight: 500;
  }
  .file {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .pick {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 40px;
    padding: 0 12px;
    border-radius: var(--r-8);
    border: 1px solid var(--line-button);
    background: var(--bg-button-secondary);
    font-size: var(--fs-16);
    color: var(--text-normal);
  }
  .pick:hover:not(:disabled) {
    background: var(--bg-button-secondary-hover);
  }
  .pick.invalid {
    border-color: var(--danger);
  }
  .pick :global(svg) {
    flex: none;
    color: var(--interactive-normal);
  }
  .line {
    height: 1px;
    background: var(--line);
    margin: 8px 0;
  }
  .err {
    font-size: var(--fs-14);
    line-height: calc(18px * var(--font-scale));
    color: var(--danger-text);
  }
</style>
