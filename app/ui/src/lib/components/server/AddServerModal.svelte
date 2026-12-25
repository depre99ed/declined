<!-- Créer un serveur (capture 37) : modèle, puis nom et icône ; ou rejoindre avec un code et des mots de vérification. -->
<script module lang="ts">
  import { vp } from "../../state/viewport.svelte";
  import { Gamepad, Heart, BookOpen, GraduationCap } from "../../icons";
  export type Tpl = "own" | "gaming" | "friends" | "study" | "club";
  export const MODELS: { id: Tpl; label: string; icon: typeof Gamepad; text: string }[] = [
    { id: "gaming", label: "Jeux", icon: Gamepad, text: "Un quartier général pour s'organiser, se parler et partager ses parties." },
    { id: "friends", label: "Amis", icon: Heart, text: "Un espace privé pour toi et tes proches, sans thème imposé." },
    { id: "study", label: "Groupe d'étude", icon: BookOpen, text: "Des salons pour les cours, les questions et les révisions." },
    { id: "club", label: "Club ou association", icon: GraduationCap, text: "Annonces, réunions et discussions au même endroit." },
  ];
</script>

<script lang="ts">
  import { untrack } from "svelte";
  import { core, errorText } from "../../state/core.svelte";
  import { nav } from "../../state/nav.svelte";
  import { ui } from "../../state/ui.svelte";
  import { describePath } from "../../util/files";
  import { ChevronRight, Hash, Camera } from "../../icons";
  import Modal from "../ui/Modal.svelte";
  import Button from "../ui/Button.svelte";
  import TextInput from "../ui/TextInput.svelte";
  import VerifyModal from "../verify/VerifyModal.svelte";
  import Notice from "../ui/Notice.svelte";
  import IdentityFields from "../privacy/IdentityFields.svelte";
  import { IdentityDraft } from "../../privacy/identity.svelte";

  let { step: first = "template", template: chosen = "own", onclose }: { step?: "template" | "custom" | "join"; template?: Tpl; onclose: () => void } = $props();
  // svelte-ignore state_referenced_locally
  let step = $state(first);
  // svelte-ignore state_referenced_locally
  let template = $state<Tpl>(chosen);
  /** Retour à la première étape, ou fermeture si l'on est entré directement ici. */
  const back = () => (first === "template" ? (step = "template") : onclose());
  let name = $state(`Serveur de ${core.me?.displayName ?? ""}`.trim());
  let icon = $state<string | null>(null);
  let code = $state("");
  let busy = $state(false);
  let error = $state<string | null>(null);
  const identity = new IdentityDraft();
  // Le nom proposé cite le mien : avec une identité séparée, il me trahirait.
  // svelte-ignore state_referenced_locally
  const proposed = name;
  // Seulement quand la case change : le champ doit pouvoir rester vide.
  let separate = false;
  $effect(() => {
    if (identity.on === separate) return;
    separate = identity.on;
    untrack(() => {
      if (separate && name === proposed) name = "";
      else if (!separate && !name) name = proposed;
    });
  });

  const preview = $derived(icon ? (describePath(icon).previewUrl ?? icon) : null);

  function choose(t: Tpl) {
    template = t;
    step = "custom";
  }
  async function create(e: SubmitEvent) {
    e.preventDefault();
    if (!name.trim()) return void (error = "Donne un nom à ton serveur.");
    identity.shown = true;
    if (identity.invalid) return;
    busy = true;
    error = null;
    try {
      const s = await core.backend.createServer({ name: name.trim(), template, iconPath: icon ?? undefined, separateIdentity: identity.value() });
      if (!core.server(s.id)) core.servers.push(s);
      onclose();
      nav.openServer(s.id);
    } catch (err) {
      error = errorText(err);
    } finally {
      busy = false;
    }
  }
  function join(e: SubmitEvent) {
    e.preventDefault();
    if (!code.trim()) return;
    identity.shown = true;
    if (identity.invalid) return;
    onclose();
    ui.openModal(VerifyModal, { mode: "join", code: code.trim(), identity });
  }
</script>

{#if step === "template"}
  <Modal title="Crée ton serveur" subtitle={vp.mobile ? "Un serveur regroupe des salons pour un même groupe de personnes. Il vit sur les appareils de ses membres." : "Un serveur regroupe des salons pour un même groupe de personnes. Il vit sur les PC de ses membres."} center {onclose}>
    <div class="list">
      <button type="button" class="m" onclick={() => choose("own")}><Hash size={22} /><span>Créer le mien</span><ChevronRight size={20} /></button>
      <h3>Commencer à partir d'un modèle</h3>
      {#each MODELS as m (m.id)}
        <button type="button" class="m" onclick={() => choose(m.id)}><m.icon size={22} /><span>{m.label}</span><ChevronRight size={20} /></button>
      {/each}
    </div>
    {#snippet footer()}
      <div class="foot">
        <h3 class="have">Tu as déjà une invitation ?</h3>
        <Button full size="lg" variant="secondary" onclick={() => (step = "join")}>Rejoindre un serveur</Button>
      </div>
    {/snippet}
  </Modal>
{:else if step === "custom"}
  <Modal title="Personnalise ton serveur" subtitle="Un nom et une icône. Tu pourras les changer dans les paramètres du serveur." center {onclose}>
    <form id="create-server" onsubmit={create}>
      <button
        type="button"
        class={["up", { has: preview }]}
        aria-label="Choisir une icône"
        onclick={async () => {
          const [p] = await core.backend.pickFiles({ multiple: false, images: true });
          if (p) icon = p;
        }}
      >
        {#if preview}<img src={preview} alt="" />{:else}<Camera size={22} /><span>Icône</span>{/if}
      </button>
      <TextInput label="Nom du serveur" bind:value={name} maxlength={100} {error} data-autofocus data-select />
      <IdentityFields draft={identity} disabled={busy} />
    </form>
    {#snippet footer()}
      <Button variant="ghost" size="lg" onclick={back}>Retour</Button>
      <span class="grow"></span>
      <Button type="submit" form="create-server" size="lg" loading={busy} disabled={!name.trim()}>Créer</Button>
    {/snippet}
  </Modal>
{:else}
  <Modal title="Rejoindre un serveur" subtitle="Colle le code qu'on t'a donné. Tu compareras ensuite des mots de vérification avec la personne qui t'invite." center {onclose}>
    <form id="join-server" onsubmit={join}>
      {#if !core.isMain}<Notice>Rejoins ce serveur depuis ton appareil principal : c'est lui que l'autre personne vérifie avec les mots. Il apparaîtra ici aussitôt.</Notice>{/if}
      <TextInput label="Code d'invitation" bind:value={code} placeholder="dcl1…" spellcheck="false" autocomplete="off" data-autofocus />
      <IdentityFields draft={identity} />
    </form>
    {#snippet footer()}
      <Button variant="ghost" size="lg" onclick={back}>Retour</Button>
      <span class="grow"></span>
      <Button type="submit" form="join-server" size="lg" disabled={!code.trim() || !core.isMain}>Continuer</Button>
    {/snippet}
  </Modal>
{/if}

<style>
  .list {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding-top: 8px;
  }
  .m {
    display: flex;
    align-items: center;
    gap: 14px;
    height: 54px;
    flex: none;
    padding: 0 16px;
    border: 1px solid var(--line-button);
    border-radius: var(--r-8);
    background: rgba(151, 151, 159, 0.08);
    font-size: var(--fs-16);
    font-weight: 500;
    color: var(--text-normal);
  }
  .m:hover {
    background: var(--bg-button-secondary-hover);
  }
  .m span {
    flex: 1;
  }
  .m :global(svg) {
    color: var(--interactive-normal);
  }
  h3 {
    margin-top: 8px;
    font-size: var(--fs-14);
    font-weight: 500;
    line-height: calc(18px * var(--font-scale));
  }
  .foot {
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .have {
    margin: 0;
    font-size: var(--fs-20);
    font-weight: 600;
    line-height: calc(24px * var(--font-scale));
    text-align: center;
  }
  form {
    display: flex;
    flex-direction: column;
    gap: 24px;
  }
  form :global(.label) {
    font-size: var(--fs-16);
  }
  .up {
    align-self: center;
    width: 80px;
    height: 80px;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 2px;
    border: 2px dashed var(--interactive-normal);
    border-radius: 50%;
    font-size: var(--fs-12);
    font-weight: 500;
    color: var(--interactive-normal);
    overflow: hidden;
  }
  .up:hover {
    color: var(--interactive-hover);
    border-color: var(--interactive-hover);
  }
  .up.has {
    border: 0;
    border-radius: 24px;
  }
  .up img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .grow {
    flex: 1;
  }
</style>
