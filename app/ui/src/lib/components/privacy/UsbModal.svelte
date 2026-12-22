<!-- Clé USB demandée en plus du mot de passe : choix de la clé, ou arrêt. La liste suit les clés branchées. -->
<script lang="ts">
  import type { UsbDrive } from "../../api/types";
  import { core, errorText } from "../../state/core.svelte";
  import { ui } from "../../state/ui.svelte";
  import { HardDrive } from "../../icons";
  import Modal from "../ui/Modal.svelte";
  import Button from "../ui/Button.svelte";
  import Notice from "../ui/Notice.svelte";
  import Spinner from "../ui/Spinner.svelte";
  import EmptyState from "../ui/EmptyState.svelte";
  import PasswordInput from "../ui/PasswordInput.svelte";
  import RadioRow from "../settings/RadioRow.svelte";

  let { remove = false, onclose }: { remove?: boolean; onclose: () => void } = $props();
  let drives = $state<UsbDrive[] | null>(null);
  let listError = $state<string | null>(null);
  let drive = $state<string | null>(null);
  let password = $state("");
  let error = $state<string | null>(null);
  let busy = $state(false);
  const noBackup = $derived(core.security?.lastBackupAt === null);

  const free = (mb: number) => (mb >= 1024 ? `${(mb / 1024).toLocaleString("fr-FR", { maximumFractionDigits: 0 })} Go libres` : `${mb} Mo libres`);

  async function list() {
    try {
      drives = await core.backend.listUsbDrives();
      listError = null;
      if (!drives.some((d) => d.path === drive)) drive = drives.length === 1 ? drives[0].path : null;
    } catch (e) {
      listError = errorText(e);
    }
  }
  $effect(() => {
    if (remove) return;
    void list();
    const t = setInterval(() => !busy && void list(), 2000);
    return () => clearInterval(t);
  });

  async function save(e: SubmitEvent) {
    e.preventDefault();
    if (busy || !password || (!remove && !drive)) return;
    busy = true;
    error = null;
    try {
      if (remove) await core.backend.disableUsbKey({ password });
      else await core.backend.enableUsbKey({ password, drive: drive! });
      await core.refreshProtection();
      ui.toast("success", remove ? "La clé USB n'est plus demandée." : "La clé USB est maintenant demandée à chaque ouverture.");
      onclose();
    } catch (err) {
      error = errorText(err);
    } finally {
      busy = false;
    }
  }
</script>

<Modal title={remove ? "Ne plus utiliser la clé USB" : "Utiliser une clé USB"} subtitle={remove ? "Ton mot de passe suffira de nouveau pour ouvrir Declined." : "Declined y range un petit fichier secret. Il faudra la clé et ton mot de passe pour ouvrir tes conversations."} size="md" {onclose}>
  <form id="usb" onsubmit={save}>
    {#if !remove}
      {#if listError}
        <EmptyState tone="error" text={listError}><Button size="sm" variant="secondary" onclick={list}>Réessayer</Button></EmptyState>
      {:else if drives === null}
        <div class="center"><Spinner /></div>
      {:else if !drives.length}
        <EmptyState icon={HardDrive} title="Aucune clé USB" text="Branche une clé : elle apparaîtra ici toute seule." />
      {:else}
        <RadioRow label="Clé USB" value={drive} options={drives.map((d) => ({ value: d.path as string | null, label: `${d.label || "Clé sans nom"} (${d.path.replace(/\\$/, "")})`, text: free(d.freeMb) }))} onchange={(v) => (drive = v)} disabled={busy} />
      {/if}
      {#if drives?.length}<Notice tone="warning">Clé perdue ou cassée : ton coffre ne s'ouvre plus, même avec le bon mot de passe. {noBackup ? "Tu n'as pas encore de fichier de secours : crées-en un d'abord, dans Paramètres, Compte." : "Garde ton fichier de secours à jour, ailleurs que sur cette clé."}</Notice>{/if}
    {/if}
    {#if remove || drives?.length}<PasswordInput label="Ton mot de passe" bind:value={password} {error} autocomplete="current-password" autofocus={remove} disabled={busy} />{/if}
  </form>
  {#snippet footer()}
    <Button variant="secondary" size="lg" onclick={onclose}>Annuler</Button>
    <Button type="submit" form="usb" size="lg" variant={remove ? "danger" : "primary"} loading={busy} disabled={!password || (!remove && !drive)}>{remove ? "Ne plus l'utiliser" : "Utiliser cette clé"}</Button>
  {/snippet}
</Modal>

<style>
  form {
    display: flex;
    flex-direction: column;
    gap: 24px;
  }
  .center {
    display: flex;
    justify-content: center;
    padding: 24px 0;
  }
</style>
