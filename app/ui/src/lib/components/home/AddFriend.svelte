<!--
  Onglet « Ajouter » (capture 13), adapté : on colle un code d'invitation (pas de recherche par nom),
  puis les mots de vérification sont obligatoires avant d'envoyer la demande.
-->
<script lang="ts">
  import { words } from "../../util/words";
  import { core } from "../../state/core.svelte";
  import { ui } from "../../state/ui.svelte";
  import { KeyRound, ChevronRight } from "../../icons";
  import VerifyModal from "../verify/VerifyModal.svelte";
  import FriendInviteModal from "../verify/FriendInviteModal.svelte";
  import Button from "../ui/Button.svelte";
  import Notice from "../ui/Notice.svelte";

  let code = $state("");
  let error = $state<string | null>(null);
  let input = $state<HTMLInputElement>();
  const valid = $derived(/^dcl1[a-z0-9]{12,}$/i.test(code.replace(/[\s-]/g, "")));

  function submit(e: SubmitEvent) {
    e.preventDefault();
    if (!code.trim()) return;
    if (!valid) {
      error = "Ce code ne ressemble pas à un code d'invitation Declined : il commence par dcl1. Vérifie que tu l'as copié en entier.";
      return;
    }
    error = null;
    ui.openModal(VerifyModal, {
      mode: "send",
      code: code.trim(),
      ondone: () => (code = ""),
    });
  }
</script>

<div class="add">
  <header>
    <h2>Ajouter</h2>
    <p>Colle le code d'invitation que ton ami t'a transmis. Vous comparerez ensuite des mots de vérification avant l'envoi de la demande.</p>
  </header>
  {#if !core.isMain}
    <div class="main-only"><Notice>Ajoute tes amis depuis ton appareil principal : c'est lui qu'ils vérifient avec les mots. Ils apparaissent ici aussitôt.</Notice></div>
  {/if}
  <form class="field" class:invalid={!!error} class:ok={valid} onsubmit={submit}>
    <input
      bind:this={input}
      bind:value={code}
      oninput={() => (error = null)}
      placeholder="Colle un code d'invitation : dcl1…"
      aria-label="Code d'invitation"
      aria-invalid={!!error}
      autocomplete="off"
      spellcheck="false"
    />
    <Button type="submit" size="sm" disabled={!code.trim() || !core.isMain}>Envoyer une demande d'ami</Button>
  </form>
  {#if error}
    <p class="err" role="alert">{error}</p>
  {:else}
    <p class="hint">Le code ne dit pas qui tu es. Il contient l'adresse de ton relais ou, si tu n'en as pas, celle de {words.yours} sur ton réseau. Une demande d'ami doit ensuite être acceptée par l'autre personne.</p>
  {/if}

  <div class="sep"></div>

  <section>
    <h2>Ton code d'invitation</h2>
    <p>Pour qu'un ami t'ajoute, crée un code et transmets-le-lui hors de l'appli. Tu choisis combien de fois il peut servir et quand il expire.</p>
    <button class="card" type="button" onclick={() => ui.openModal(FriendInviteModal, {})}>
      <span class="ic"><KeyRound size={22} /></span>
      <span class="ct">Créer mon code d'invitation</span>
      <ChevronRight size={20} />
    </button>
  </section>
</div>

<style>
  .main-only {
    margin-top: 16px;
  }
  .add {
    padding: 20px 30px;
    overflow-y: auto;
  }
  header h2,
  section h2 {
    font-size: var(--fs-20);
    font-weight: 600;
    line-height: calc(24px * var(--font-scale));
    color: var(--text-strong);
    margin-bottom: 8px;
  }
  header p,
  section p {
    font-size: var(--fs-14);
    line-height: calc(20px * var(--font-scale));
    color: var(--text-normal);
  }
  .field {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-top: 16px;
    height: 52px;
    padding: 0 10px 0 12px;
    border-radius: var(--r-8);
    border: 1px solid var(--line);
    background: var(--bg-input-alt);
  }
  .field:focus-within {
    border-color: var(--accent);
  }
  .field.invalid {
    border-color: var(--danger);
  }
  .field.ok {
    border-color: var(--status-online);
  }
  input {
    flex: 1;
    min-width: 0;
    background: none;
    border: 0;
    outline: none;
    font-size: var(--fs-16);
    letter-spacing: 0.02em;
  }
  input::placeholder {
    color: var(--text-placeholder);
    letter-spacing: 0;
  }
  .err,
  .hint {
    margin-top: 8px;
    font-size: var(--fs-14);
    line-height: calc(18px * var(--font-scale));
  }
  .err {
    color: var(--danger-text);
  }
  .hint {
    color: var(--text-muted);
  }
  .sep {
    height: 1px;
    background: var(--line);
    margin: 32px -30px 24px;
  }
  .card {
    display: inline-flex;
    align-items: center;
    gap: 12px;
    margin-top: 16px;
    height: 56px;
    padding: 0 16px 0 12px;
    border-radius: var(--r-8);
    border: 1px solid var(--line);
    background: var(--bg-card);
    color: var(--interactive-normal);
  }
  .card:hover {
    background: var(--bg-hover);
    color: var(--interactive-hover);
  }
  .ic {
    width: 36px;
    height: 36px;
    border-radius: var(--r-8);
    background: var(--accent);
    color: var(--white);
    display: flex;
    align-items: center;
    justify-content: center;
  }
  .ct {
    font-size: var(--fs-16);
    font-weight: 500;
    color: var(--text-normal);
  }
</style>
