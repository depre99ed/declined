<!-- Paramètres > Appareils. Vue de l'appareil principal (ajouter, retirer) ou d'un appareil ajouté (partir). -->
<script lang="ts">
  import { isPhone } from "../../util/platform";
  import { core, errorText } from "../../state/core.svelte";
  import { ui } from "../../state/ui.svelte";
  import { messageTimestamp } from "../../util/format";
  import type { DeviceView } from "../../api/types";
  import { Monitor, Smartphone } from "../../icons";
  import Button from "../ui/Button.svelte";
  import ConfirmModal from "../ui/ConfirmModal.svelte";
  import Notice from "../ui/Notice.svelte";
  import Spinner from "../ui/Spinner.svelte";
  import Section from "./Section.svelte";
  import Row from "./Row.svelte";
  import AddDeviceModal from "./AddDeviceModal.svelte";
  import LeaveAccountModal from "./LeaveAccountModal.svelte";
  import RenameDeviceModal from "./RenameDeviceModal.svelte";

  const MAX = 5;
  const list = $derived(core.devices);
  const detached = $derived(list.some((d) => d.this && d.detached));
  const others = $derived(list.filter((d) => !d.this));
  let error = $state<string | null>(null);

  $effect(() => {
    core.backend.listDevices().then(
      (d) => {
        core.devices = d;
        error = null;
      },
      (e) => (error = errorText(e)),
    );
  });

  const title = (d: DeviceView) => d.name || (d.main ? "Appareil principal" : "Appareil");
  function status(d: DeviceView): string {
    if (d.this) return d.detached ? "Cet appareil, détaché du compte" : "Cet appareil";
    if (d.pending) return "Pas encore connecté";
    if (d.online) return "En ligne";
    return d.lastSeen ? `Vu pour la dernière fois : ${messageTimestamp(d.lastSeen, core.now)}` : "Jamais vu en ligne";
  }

  function remove(d: DeviceView) {
    ui.openModal(ConfirmModal, {
      title: `Retirer « ${title(d)} »`,
      text: "Tes amis cessent aussitôt de lui envoyer tes messages, et tout s'efface de cet appareil dès qu'il se connecte. S'il reste éteint ou hors ligne, ce qu'il contient y reste, protégé par son mot de passe.",
      confirm: "Retirer",
      danger: true,
      onconfirm: () => core.backend.removeDevice({ deviceId: d.id }),
    });
  }
</script>

<Section id="appareils" title="Mes appareils" text={core.isMain ? "Le même compte, avec les mêmes conversations, sur cinq appareils au plus. Chacun a ses propres clés." : "Cet appareil a été ajouté depuis ton appareil principal."}>
  {#if error}
    <Notice tone="danger">{error}</Notice>
  {:else if !list.length}
    <div class="load"><Spinner /></div>
  {:else}
    <ul>
      {#each list as d (d.id)}
        {@const Icon = d.main ? Monitor : Smartphone}
        <li>
          <span class="ic"><Icon size={24} /></span>
          <div class="who">
            <div class="name ellipsis">{title(d)}</div>
            <div class="sub">{status(d)}{d.main && d.name && d.name !== "Appareil principal" ? " · Appareil principal" : ""}</div>
          </div>
          {#if d.this && list.length > 1}
            <Button variant="secondary" size="lg" onclick={() => ui.openModal(RenameDeviceModal, { name: d.name })}>Renommer</Button>
          {:else if core.isMain && !d.this}
            <Button variant="danger-outline" size="lg" aria-label="Retirer {title(d)}" onclick={() => remove(d)}>Retirer</Button>
          {/if}
        </li>
      {/each}
    </ul>
  {/if}
  {#if core.isMain}
    <Row label={isPhone ? "Ajouter un PC ou un autre téléphone" : "Ajouter un téléphone ou un autre PC"} text={list.length >= MAX ? "Tu as déjà cinq appareils. Retires-en un pour en ajouter un autre." : "Tu montres un QR code ici, tu le lis avec l'autre appareil, puis tu compares trois mots."} center>
      {#snippet control()}<Button size="lg" disabled={list.length >= MAX} onclick={() => ui.openModal(AddDeviceModal, {})}>Ajouter un appareil</Button>{/snippet}
    </Row>
  {:else}
    {#if detached}
      <Notice tone="danger">Ton appareil principal ne reconnaît plus celui-ci, sans doute parce qu'il a été restauré. Rien ne part d'ici et rien n'arrive. Quitte ce compte, puis ajoute de nouveau cet appareil.</Notice>
    {/if}
    <Notice>
      Pour ajouter un ami, rejoindre un serveur ou créer un fichier de secours, utilise ton appareil principal : c'est lui que tes amis vérifient avec les mots.
    </Notice>
    <Row label="Quitter ce compte" text="Tout s'efface de cet appareil seulement. Tes conversations restent sur les autres." center>
      {#snippet control()}<Button variant="danger-outline" size="lg" onclick={() => ui.openModal(LeaveAccountModal, {})}>Quitter</Button>{/snippet}
    </Row>
  {/if}
  {#if others.length}
    <div class="what">
      <ul class="dots">
        <li>Les amis qui n'ont pas encore la version 1.1 de Declined ne connaissent que ton appareil principal. Il transmet leurs messages dans les deux sens dès qu'il est allumé ; les appels avec eux se font depuis lui.</li>
        <li>Une capsule temporelle s'ouvre depuis l'appareil où tu l'as créée.</li>
        <li>L'effacement d'urgence, sur n'importe lequel, efface aussi les autres.</li>
      </ul>
    </div>
  {/if}
</Section>

<Section id="vol" title="Appareil perdu ou volé" text="Retire-le tout de suite depuis ton appareil principal. Il ne peut plus lire la suite, ni se remettre dans la liste, ni ouvrir une conversation avec tes amis à jour.">
  <div class="what">
    <p>
      S'il était <strong>déverrouillé</strong> quand on te l'a pris, ça ne suffit pas : la personne a pu copier la clé de ton identité, qui sert à signer tes messages. Pour t'en débarrasser tout à fait, il faut changer d'identité : préviens tes amis, puis utilise l'effacement d'urgence dans Sécurité et crée
      une identité neuve.
    </p>
  </div>
</Section>

<style>
  ul {
    display: flex;
    flex-direction: column;
  }
  li {
    display: flex;
    align-items: center;
    gap: 16px;
    padding: 12px 0;
  }
  li:not(:last-child) {
    border-bottom: 1px solid var(--line);
  }
  .ic {
    flex: none;
    color: var(--interactive-normal);
  }
  .who {
    min-width: 0;
    flex: 1;
  }
  .name {
    font-size: var(--fs-16);
    font-weight: 500;
    line-height: calc(20px * var(--font-scale));
    color: var(--text-normal);
  }
  .sub {
    margin-top: 4px;
    font-size: var(--fs-14);
    line-height: calc(18px * var(--font-scale));
    color: var(--interactive-normal);
  }
  .load {
    display: flex;
    justify-content: center;
    padding: 24px;
  }
  .what {
    font-size: var(--fs-14);
    line-height: calc(20px * var(--font-scale));
    color: var(--interactive-normal);
  }
  .what strong {
    font-weight: 500;
    color: var(--text-normal);
  }
  .dots {
    display: block;
    list-style: disc;
    padding-left: 16px;
  }
  .dots li {
    display: list-item;
    padding: 0;
    border: 0;
  }
  .dots li + li {
    margin-top: 4px;
  }
</style>
