<!--
  Cacher une conversation. La fenêtre est la même la première fois et les suivantes : elle ne dit donc pas
  s'il existe déjà des conversations cachées. Un code déjà choisi est vérifié sans rien rouvrir.
-->
<script lang="ts">
  import { vp } from "../../state/viewport.svelte";
  import { core, errorText } from "../../state/core.svelte";
  import { ui } from "../../state/ui.svelte";
  import { hiddenCodeError } from "../../privacy/code";
  import Modal from "../ui/Modal.svelte";
  import Button from "../ui/Button.svelte";
  import PasswordInput from "../ui/PasswordInput.svelte";

  let { id, name, onclose }: { id: string; name: string; onclose: () => void } = $props();
  const open = $derived(!!core.protection?.hiddenOpen);
  let code = $state("");
  let again = $state("");
  let errs = $state<{ code?: string; again?: string }>({});
  let busy = $state(false);

  async function save(e: SubmitEvent) {
    e.preventDefault();
    errs = {};
    if (!open) {
      const bad = hiddenCodeError(code);
      if (bad) return void (errs.code = bad);
      if (again !== code) return void (errs.again = "Les deux codes sont différents.");
    }
    const closed = !open;
    busy = true;
    try {
      await core.backend.hideConversation({ id, hidden: true, code: closed ? code : undefined });
      // Elle quitte l'écran tout de suite, avec les autres si elles étaient ouvertes.
      if (!closed) await core.backend.closeHidden();
      onclose();
      ui.toast("success", vp.mobile ? "Conversation cachée. Pour la revoir : recherche, ton code, puis valide." : "Conversation cachée. Pour la revoir : Ctrl+K, ton code, puis Entrée.", 8000);
    } catch (err) {
      errs.code = errorText(err);
    } finally {
      busy = false;
    }
  }
</script>

<Modal title="Cacher « {name} »" subtitle={vp.mobile ? "Elle disparaît des listes, de la recherche et des notifications. Pour la revoir, tape ton code dans la recherche, puis valide sur le clavier." : "Elle disparaît des listes, de la recherche et des notifications. Pour la revoir, tape ton code dans la recherche rapide (Ctrl+K), puis Entrée."} {onclose}>
  <form id="hide" onsubmit={save}>
    {#if !open}
      <PasswordInput label="Code" bind:value={code} error={errs.code} hint="La première fois, tu le choisis. Ensuite, redonne toujours le même." autofocus disabled={busy} />
      <PasswordInput label="Confirmer le code" bind:value={again} error={errs.again} disabled={busy} />
      <p>Retiens-le bien : l'appli ne peut pas te le rappeler, ni te dire qu'une conversation est cachée.</p>
    {:else}
      <p>Elle rejoint celles que tu as déjà cachées, avec le même code. Toutes se referment maintenant.</p>
      {#if errs.code}<p class="err" role="alert">{errs.code}</p>{/if}
    {/if}
  </form>
  {#snippet footer()}
    <Button variant="secondary" size="lg" onclick={onclose}>Annuler</Button>
    <Button type="submit" form="hide" size="lg" loading={busy} disabled={!open && (!code || !again)}>Cacher</Button>
  {/snippet}
</Modal>

<style>
  form {
    display: flex;
    flex-direction: column;
    gap: 16px;
  }
  p {
    font-size: var(--fs-14);
    line-height: calc(20px * var(--font-scale));
    color: var(--text-muted);
  }
  .err {
    color: var(--danger-text);
  }
</style>
