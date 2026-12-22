<!-- Coffre verrouillé : mot de passe, clé USB absente, attente après des erreurs. -->
<script lang="ts">
  import { core, errorText } from "../../state/core.svelte";
  import { clock } from "../../util/format";
  import AuthShell from "./AuthShell.svelte";
  import Button from "../ui/Button.svelte";
  import PasswordInput from "../ui/PasswordInput.svelte";
  import { HardDrive } from "../../icons";

  let password = $state("");
  let error = $state<string | null>(null);
  let busy = $state(false);
  let help = $state(false);
  let erase = $state<"no" | "ask" | "busy">("no");
  let form = $state<HTMLFormElement>();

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
    <PasswordInput label="Mot de passe" bind:value={password} {error} autocomplete="current-password" autofocus disabled={busy || wait > 0} />
    <Button type="submit" size="lg" full loading={busy} disabled={!password || wait > 0}>{wait ? `Réessaie dans ${clock(wait + 999)}` : "Déverrouiller"}</Button>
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
