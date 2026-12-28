<!-- Un fichier de secours qu'on n'a jamais rouvert n'est qu'un espoir : on l'ouvre pour de vrai, sans rien restaurer. -->
<script lang="ts">
  import type { BackupCheck } from "../../api/types";
  import { core, errorText } from "../../state/core.svelte";
  import Button from "../ui/Button.svelte";
  import Modal from "../ui/Modal.svelte";
  import Notice from "../ui/Notice.svelte";
  import PasswordInput from "../ui/PasswordInput.svelte";

  let { onclose }: { onclose: () => void } = $props();
  let path = $state("");
  let password = $state("");
  let busy = $state(false);
  let error = $state<string | null>(null);
  let found = $state.raw<BackupCheck | null>(null);

  const name = $derived(path.split(/[\\/]/).pop());
  const n = (count: number, one: string, many = one + "s") => `${count} ${count > 1 ? many : one}`;
  const missing = $derived(found ? [found.newFriends && n(found.newFriends, "ami"), found.newServers && n(found.newServers, "serveur")].filter(Boolean).join(" et ") : "");
  const several = $derived(!!found && found.newFriends + found.newServers > 1);

  async function pick() {
    const [p] = await core.backend.pickFiles({ multiple: false }).catch(() => []);
    if (p) [path, found, error] = [p, null, null];
  }
  async function submit(e: SubmitEvent) {
    e.preventDefault();
    if (!path || !password || busy) return;
    busy = true;
    [error, found] = [null, null];
    try {
      found = await core.backend.checkBackup({ path, backupPassword: password });
      password = "";
    } catch (err) {
      error = errorText(err);
      if (/wrong_password/.test(String((err as Error)?.message ?? err))) error = "Mot de passe incorrect, ou ce fichier est abîmé ou n'est pas un fichier de secours.";
    } finally {
      busy = false;
    }
  }
</script>

<Modal title="Vérifier un fichier de secours" size="cc" {onclose}>
  <form id="check-backup" onsubmit={submit}>
    <div class="file">
      <span class={["ellipsis", { none: !path }]}>{name || "Aucun fichier choisi"}</span>
      <Button variant="secondary" onclick={pick} disabled={busy}>{path ? "Changer" : "Choisir le fichier"}</Button>
    </div>
    {#if found}
      <Notice tone={found.mine ? undefined : "warning"}>
        {found.mine ? "Ce fichier marche : il s'ouvre et contient bien ton compte." : `Ce fichier s'ouvre, mais il contient un autre compte : ${found.username}.`}
      </Notice>
      <dl>
        <div><dt>Compte</dt><dd class="ellipsis">{found.username}</dd></div>
        <div><dt>Amis</dt><dd class="tabular">{found.friends}</dd></div>
        <div><dt>Serveurs</dt><dd class="tabular">{found.servers}</dd></div>
        <div><dt>Messages</dt><dd class="tabular">{found.messages ? found.messages.toLocaleString("fr-FR") : "non inclus"}</dd></div>
      </dl>
      {#if missing}<Notice tone="warning">{missing} {several ? "ajoutés depuis n'y sont" : "ajouté depuis n'y est"} pas. Crée un nouveau fichier pour {several ? "les" : "le"} garder.</Notice>{/if}
    {:else}
      <PasswordInput label="Mot de passe du fichier" bind:value={password} {error} disabled={busy} />
    {/if}
  </form>
  {#snippet footer()}
    <Button variant="secondary" onclick={onclose}>{found ? "Fermer" : "Annuler"}</Button>
    {#if !found}<Button type="submit" form="check-backup" loading={busy} disabled={!path || !password}>Vérifier</Button>{/if}
  {/snippet}
</Modal>

<style>
  form {
    display: flex;
    flex-direction: column;
    gap: 16px;
  }
  .file {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    font-size: var(--fs-16);
  }
  .none {
    color: var(--text-muted);
  }
  dl {
    display: flex;
    flex-direction: column;
    gap: 8px;
    font-size: var(--fs-14);
  }
  dl div {
    display: flex;
    justify-content: space-between;
    gap: 16px;
  }
  dt {
    color: var(--text-muted);
  }
  dd {
    color: var(--text-normal);
  }
</style>
