<!-- Coffre verrouillé : mot de passe, clé USB absente, attente après des erreurs. -->
<script lang="ts">
  import { haptic } from "../../util/haptics";
  import { core, errorText } from "../../state/core.svelte";
  import { clock } from "../../util/format";
  import AuthShell from "./AuthShell.svelte";
  import Button from "../ui/Button.svelte";
  import PasswordInput from "../ui/PasswordInput.svelte";
  import { HardDrive, Fingerprint } from "../../icons";
  import { isPhone } from "../../util/platform";

  let password = $state("");
  let error = $state<string | null>(null);
  let busy = $state(false);
  let help = $state(false);
  let erase = $state<"no" | "ask" | "busy">("no");
  let form = $state<HTMLFormElement>();

  // Téléphone : empreinte proposée dès que cet écran est devant, puis par le bouton.
  let finger = $state(false);
  let asking = $state(false);
  let due = $state(false);
  async function byFinger() {
    if (asking || busy) return;
    asking = true;
    error = null;
    try {
      await core.backend.autoUnlock();
      if (core.appState) core.appState.phase = "unlocked";
      await core.load();
    } catch {
      // Annulée ou refusée : il reste le mot de passe. Clé perdue (nouvelle empreinte ajoutée au téléphone) : plus de bouton.
      const s = await core.backend.phoneState().catch(() => null);
      finger = s?.openMode === "fingerprint" && !s.fingerprintDue;
    } finally {
      asking = false;
    }
  }
  $effect(() => {
    if (!isPhone) return;
    let asked = false;
    const look = async () => {
      if (document.hidden || asked) return;
      asked = true;
      const s = await core.backend.phoneState().catch(() => null);
      finger = s?.openMode === "fingerprint" && s.fingerprint === "ready" && !s.fingerprintDue;
      due = !!s?.fingerprintDue;
      // Au lancement, `core.init` vient de la demander : pas deux fois de suite.
      if (finger && s?.veiled) void byFinger();
    };
    void look();
    document.addEventListener("visibilitychange", look);
    return () => document.removeEventListener("visibilitychange", look);
  });

  const usb = $derived(core.appState?.usbKey ?? "none");
  const wait = $derived(Math.max(0, (core.appState?.retryAt ?? 0) - core.now));

  // Une clé se branche ou se retire à tout moment : on relit son état tant que cet écran est affiché.
  $effect(() => {
    void core.refreshAppState();
    if (usb === "none") return;
    const t = setInterval(() => void core.refreshAppState(), 2000);
    return () => clearInterval(t);
  });

  /** Mot de passe perdu : on efface ce coffre illisible pour repartir d'un fichier de secours. */
  async function eraseVault() {
    erase = "busy";
    try {
      await core.backend.panic();
      if (core.appState) core.appState.phase = "no_vault";
    } catch (err) {
      error = errorText(err);
      erase = "no";
    }
  }

  async function unlock(e: SubmitEvent) {
    e.preventDefault();
    if (!password || busy || wait) return;
    busy = true;
    error = null;
    try {
      await core.backend.unlock({ password });
      if (core.appState) core.appState.phase = "unlocked";
      await core.load();
    } catch (err) {
      const code = err instanceof Error ? err.message : String(err);
      haptic(code === "wrong_password" ? "motDePasse" : "erreur");
      error = { wrong_password: "Mot de passe incorrect", retry_later: null, usb_missing: "Branche ta clé USB, puis réessaie." }[code] ?? (code === "retry_later" ? null : errorText(err));
      if (code === "wiped" && core.appState) {
        core.wiped = true;
        core.appState.phase = "no_vault";
      } else await core.refreshAppState();
      password = "";
    } finally {
      busy = false;
      if (error && !wait) queueMicrotask(() => form?.querySelector("input")?.focus());
    }
  }
</script>

<AuthShell title="Declined est verrouillé" text="Saisis ton mot de passe pour ouvrir tes conversations." width={400}>
  <form bind:this={form} onsubmit={unlock} aria-busy={busy}>
    {#if usb === "missing"}
      <p class="usb" role="status"><HardDrive size={20} /> Branche ta clé USB</p>
    {/if}
    <PasswordInput label="Mot de passe" bind:value={password} {error} autocomplete="current-password" autofocus={!isPhone} disabled={busy || wait > 0} />
    <Button type="submit" size="lg" full loading={busy} disabled={!password || wait > 0}>{wait ? `Réessaie dans ${clock(wait + 999)}` : "Déverrouiller"}</Button>
    {#if due}<p class="due">Ton mot de passe est redemandé tous les trois jours et après un redémarrage du téléphone. Ton empreinte suffira ensuite.</p>{/if}
    {#if finger}<Button variant="secondary" size="lg" full loading={asking} disabled={busy} onclick={byFinger}><Fingerprint size={18} /> Utiliser mon empreinte</Button>{/if}
  </form>
  <div class="help">
    <button type="button" aria-expanded={help} onclick={() => (help = !help)}>Mot de passe oublié</button>
    {#if help}
      <p>Il n'existe pas de réinitialisation : seul ton mot de passe ouvre ce coffre. Avec un fichier de secours, tu peux effacer ce coffre puis restaurer ton identité.</p>
      {#if erase === "no"}
        <button type="button" onclick={() => (erase = "ask")}>Effacer ce coffre</button>
      {:else}
        <p class="warn">Tout ce que contient ce coffre sera perdu. Sans fichier de secours, tu perds aussi ton identité et tes amis.</p>
        <div class="row">
          <Button variant="secondary" onclick={() => (erase = "no")} disabled={erase === "busy"}>Annuler</Button>
          <Button variant="danger" onclick={eraseVault} loading={erase === "busy"}>Effacer définitivement</Button>
        </div>
      {/if}
    {/if}
  </div>
</AuthShell>

<style>
  form {
    display: flex;
    flex-direction: column;
    gap: 16px;
    margin-top: 24px;
  }
  .usb {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: var(--fs-16);
    font-weight: 500;
    color: var(--text-normal);
  }
  .due {
    font-size: var(--fs-14);
    line-height: calc(20px * var(--font-scale));
    color: var(--text-muted);
  }
  .usb :global(svg) {
    color: var(--interactive-normal);
  }
  .help {
    margin-top: 16px;
    min-height: 96px;
  }
  .help > button {
    margin-top: 8px;
    display: block;
    font-size: var(--fs-14);
    color: var(--link);
    border-radius: var(--r-4);
  }
  .help .warn {
    color: var(--text-strong, var(--text));
  }
  .help .row {
    display: flex;
    gap: 8px;
    margin-top: 12px;
  }
  .help > button:hover {
    text-decoration: underline;
  }
  .help p {
    margin-top: 8px;
    font-size: var(--fs-14);
    line-height: calc(20px * var(--font-scale));
    color: var(--text-muted);
  }
</style>
