<script lang="ts">
  import { words } from "../../util/words";
  import { core } from "../../state/core.svelte";
  import { ui } from "../../state/ui.svelte";
  import { copyText } from "../../util/clipboard";
  import { dayLabel } from "../../util/format";
  import Button from "../ui/Button.svelte";
  import Notice from "../ui/Notice.svelte";
  import UserTag from "../user/UserTag.svelte";
  import { NAMES_HELP } from "../../util/username";
  import Section from "./Section.svelte";
  import Row from "./Row.svelte";
  import EditNameModal from "./EditNameModal.svelte";
  import ChangePasswordModal from "./ChangePasswordModal.svelte";
  import BackupModal from "./BackupModal.svelte";
  import CheckBackupModal from "./CheckBackupModal.svelte";

  const me = $derived(core.me!);
  const last = $derived(core.security?.lastBackupAt ?? null);
  const old = $derived(last !== null && core.now - last > 90 * 86_400_000);
</script>

<Section id="infos" title="Infos du compte">
  <Row label="Nom d'affichage" text="Celui que tes amis voient partout." center>
    {#snippet control()}<span class="v selectable">{me.displayName}</span><Button variant="secondary" size="lg" onclick={() => ui.openModal(EditNameModal, { field: "displayName" })}>Modifier</Button>{/snippet}
  </Row>
  <Row label="Nom de compte" text={NAMES_HELP} center>
    {#snippet control()}<span class="v"><UserTag username={me.username} tag={me.tag} copy /></span><Button variant="secondary" size="lg" onclick={() => ui.openModal(EditNameModal, { field: "username" })}>Modifier</Button>{/snippet}
  </Row>
  <Row label="Empreinte de ton identité" text="Elle change seulement si ton identité est recréée." center>
    {#snippet control()}
      <code class="selectable">{me.fingerprint}</code>
      <Button
        variant="secondary"
        size="lg"
        onclick={async () => {
          await copyText(me.fingerprint);
          ui.toast("success", "Empreinte copiée.");
        }}>Copier</Button
      >
    {/snippet}
  </Row>
</Section>

<Section id="motdepasse" title="Mot de passe">
  <Row label="Mot de passe de l'appli" text="Il ouvre le coffre de {words.here}. Oublié, il ne se récupère pas." center>
    {#snippet control()}<Button variant="secondary" size="lg" onclick={() => ui.openModal(ChangePasswordModal, {})}>Modifier</Button>{/snippet}
  </Row>
</Section>

<Section id="secours" title="Fichier de secours">
  {#if !core.isMain}
    <Notice>Le fichier de secours se crée sur ton appareil principal : lui seul a la clé qui autorise tes autres appareils.</Notice>
  {:else if last === null}
    <Notice tone="warning">Aucun fichier de secours. Si {words.here} tombe en panne ou si tu oublies ton mot de passe, ton identité est perdue.</Notice>
  {:else if old}
    <Notice tone="warning">Ton dernier fichier de secours a plus de trois mois : les amis et serveurs ajoutés depuis n'y sont pas.</Notice>
  {/if}
  <Row label="Dernière création" text="Le fichier contient ton identité, tes amis et tes serveurs, chiffrés par un mot de passe à part." center>
    {#snippet control()}<span class="v">{last === null ? "Jamais" : dayLabel(last)}</span><Button variant="secondary" size="lg" disabled={!core.isMain} onclick={() => ui.openModal(BackupModal, {})}>Créer</Button>{/snippet}
  </Row>
  <Row label="Vérifier un fichier" text="Ouvre un fichier de secours en mémoire pour savoir s'il marche et ce qu'il contient. Ton compte ne change pas." center>
    {#snippet control()}<Button variant="secondary" size="lg" onclick={() => ui.openModal(CheckBackupModal, {})}>Vérifier</Button>{/snippet}
  </Row>
</Section>

<style>
  .v {
    font-size: var(--fs-16);
    color: var(--text-normal);
    overflow: hidden;
    text-overflow: ellipsis;
  }
  code {
    font-family: var(--font-code);
    font-size: var(--fs-16);
    color: var(--text-normal);
  }
</style>
