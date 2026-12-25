<script lang="ts">
  import { words } from "../../util/words";
  import { ui } from "../../state/ui.svelte";
  import Modal from "../ui/Modal.svelte";
  import Button from "../ui/Button.svelte";
  import BackupForm from "../auth/BackupForm.svelte";
  let { onclose }: { onclose: () => void } = $props();
  function done(path: string) {
    ui.toast("success", `Fichier de secours créé : ${path.split(/[\\/]/).pop()}`, 6000);
    onclose();
  }
</script>

<Modal title="Créer un fichier de secours" subtitle="Range-le ailleurs que sur {words.here} : clé USB, disque externe, autre machine." size="md" {onclose}>
  <BackupForm ondone={done}>
    {#snippet secondary()}<Button variant="secondary" size="lg" onclick={onclose}>Annuler</Button>{/snippet}
  </BackupForm>
</Modal>
