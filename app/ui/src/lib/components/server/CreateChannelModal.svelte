<!-- Créer un salon (capture 31) : texte, vocal ou forum, nom, privé. -->
<script lang="ts">
  import type { ChannelKind } from "../../api/types";
  import { core, errorText } from "../../state/core.svelte";
  import { nav } from "../../state/nav.svelte";
  import { channelName } from "../../util/channel";
  import { Hash, Lock, MessagesSquare, Volume2 } from "../../icons";
  import Modal from "../ui/Modal.svelte";
  import Button from "../ui/Button.svelte";
  import Toggle from "../ui/Toggle.svelte";

  let { serverId, categoryId = null, kind: initial = "text", onclose }: { serverId: string; categoryId?: string | null; kind?: ChannelKind; onclose: () => void } = $props();
  // svelte-ignore state_referenced_locally
  let choice = $state<ChannelKind | "forum">(initial);
  /** Un forum est un salon texte pour le cœur et pour les versions plus anciennes. */
  const kind = $derived<ChannelKind>(choice === "voice" ? "voice" : "text");
  let name = $state("");
  let priv = $state(false);
  let busy = $state(false);
  let error = $state<string | null>(null);
  const category = $derived(core.server(serverId)?.categories.find((k) => k.id === categoryId));
  const types = [
    { id: "text" as const, label: "Texte", icon: Hash, text: "Messages, images, fichiers, émojis et fils" },
    { id: "voice" as const, label: "Vocal", icon: Volume2, text: "Parle en vocal, en vidéo et avec le partage d'écran" },
    { id: "forum" as const, label: "Forum", icon: MessagesSquare, text: "Un espace pour des discussions organisées en sujets" },
  ];
  async function create(e: SubmitEvent) {
    e.preventDefault();
    if (!name.trim()) return;
    busy = true;
    error = null;
    try {
      const c = await core.backend.createChannel({ serverId, name: name.trim(), kind, categoryId, private: priv, forum: choice === "forum" });
      onclose();
      if (kind === "text") nav.openChannel(serverId, c.id);
    } catch (err) {
      error = errorText(err);
    } finally {
      busy = false;
    }
  }
</script>

<Modal title="Créer un salon" subtitle={category ? `Dans ${category.name}` : undefined} size="cc" {onclose}>
  <form id="create-channel" onsubmit={create}>
    <div>
      <div class="l">Type de salon</div>
      <div role="radiogroup" aria-label="Type de salon">
        {#each types as t (t.id)}
          <label class="type">
            <input type="radio" name="ctype" checked={choice === t.id} onchange={() => (choice = t.id)} />
            <span class="dot" aria-hidden="true"></span>
            <span><span class="tl"><t.icon size={18} />{t.label}</span><span class="d">{t.text}</span></span>
          </label>
        {/each}
      </div>
    </div>
    <div>
      <label class="l" for="cc-name">Nom du salon</label>
      <div class="box">
        {#if choice === "forum"}<MessagesSquare size={16} />{:else if kind === "text"}<Hash size={16} />{:else}<Volume2 size={16} />{/if}
        <input
          id="cc-name"
          bind:value={name}
          maxlength="100"
          placeholder={kind === "text" ? "nouveau-salon" : "Nouveau salon"}
          autocomplete="off"
          data-autofocus
          oninput={() => {
            if (kind === "text") name = channelName(name);
          }}
        />
      </div>
      {#if error}<p class="err" role="alert">{error}</p>{/if}
    </div>
    <div class="priv">
      <div><div class="tl"><Lock size={16} />Salon privé</div><p class="d">Seuls toi, les administrateurs et les rôles ou membres que tu ajouteras verront ce salon.</p></div>
      <Toggle label="Salon privé" bind:checked={priv} />
    </div>
    <div class="btns">
      <Button full size="lg" variant="secondary" onclick={onclose}>Annuler</Button>
      <Button full size="lg" type="submit" disabled={!name.trim()} loading={busy}>Créer un salon</Button>
    </div>
  </form>
</Modal>

<style>
  form {
    display: flex;
    flex-direction: column;
    gap: 24px;
    padding-top: 8px;
  }
  .l {
    display: block;
    margin-bottom: 8px;
    font-size: var(--fs-16);
    font-weight: 500;
    line-height: calc(20px * var(--font-scale));
  }
  .type {
    position: relative;
    display: flex;
    gap: 12px;
    padding: 8px 0;
    cursor: pointer;
  }
  .type input {
    position: absolute;
    opacity: 0;
  }
  .dot {
    flex: none;
    width: 20px;
    height: 20px;
    border: 1px solid var(--text-faint);
    border-radius: 50%;
  }
  input:checked + .dot {
    border: 6px solid var(--accent);
    background: var(--white);
  }
  input:focus-visible + .dot {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }
  .tl {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: var(--fs-16);
    font-weight: 500;
    line-height: calc(20px * var(--font-scale));
  }
  .d {
    display: block;
    margin-top: 4px;
    font-size: var(--fs-14);
    line-height: calc(18px * var(--font-scale));
    color: var(--interactive-normal);
  }
  .box {
    display: flex;
    align-items: center;
    gap: 10px;
    height: 40px;
    padding: 0 12px;
    border: 1px solid var(--line-field);
    border-radius: var(--r-8);
    background: var(--bg-input-alt);
  }
  .box:focus-within {
    border-color: var(--accent);
    box-shadow: inset 0 0 0 1px var(--accent);
  }
  .box input {
    flex: 1;
    min-width: 0;
    height: 100%;
    border: 0;
    background: none;
    font-size: var(--fs-16);
  }
  .box input:focus-visible {
    outline: none;
  }
  .box input::placeholder {
    color: var(--text-placeholder);
  }
  .priv {
    display: flex;
    justify-content: space-between;
    gap: 48px;
  }
  .btns {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 8px;
  }
  .err {
    margin-top: 8px;
    font-size: var(--fs-14);
    color: var(--danger-text);
  }
</style>
