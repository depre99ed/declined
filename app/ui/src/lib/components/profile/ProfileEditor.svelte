<!--
  Éditeur de profil (capture 36) : fenêtre de 1200 × 800, navigation à gauche, aperçu en direct au centre,
  réglages à droite. Rien n'est envoyé avant « Enregistrer ».
-->
<script lang="ts">
  import ProfileEffect from "../../decor/ProfileEffect.svelte";
  import StyledName from "../../decor/StyledName.svelte";
  import type { Component } from "svelte";
  import type { DecorationKind, ProfileStyle } from "../../api/types";
  import { core, errorText } from "../../state/core.svelte";
  import { ui } from "../../state/ui.svelte";
  import { Draft, Guard } from "../../state/draft.svelte";
  import { pushLayer } from "../../state/layers";
  import { trapFocus } from "../../actions/trapFocus";
  import { describePath } from "../../util/files";
  import { avatarOf, colorFor } from "../../util/avatar";
  import { Check, Palette, Pencil, Sparkles, UserRound, X } from "../../icons";
  import { vp } from "../../state/viewport.svelte";
  import Page from "../mobile/Page.svelte";
  import TabStrip from "../mobile/TabStrip.svelte";
  import Button from "../ui/Button.svelte";
  import TextInput from "../ui/TextInput.svelte";
  import TextArea from "../ui/TextArea.svelte";
  import UnsavedBar from "../ui/UnsavedBar.svelte";
  import Spinner from "../ui/Spinner.svelte";
  import UserTag from "../user/UserTag.svelte";
  import Markdown from "../chat/Markdown.svelte";
  import ProfileHeader from "./ProfileHeader.svelte";
  import LookPanel from "./LookPanel.svelte";
  import { themeStyle } from "./theme";
  import { STYLE_KEY, type DecorPickerProps, type EditorPanel } from "./editor";

  let { panel = "info", onclose }: { panel?: EditorPanel; onclose: () => void } = $props();
  // svelte-ignore state_referenced_locally
  let page = $state<EditorPanel>(panel);
  const me = $derived(core.me!);

  // Image : KEEP = actuelle, null = aucune, autre = chemin d'une nouvelle image.
  const KEEP = "keep";
  const styleOf = (s: ProfileStyle) => ({ avatarFrame: s.avatarFrame ?? null, profileEffect: s.profileEffect ?? null, nameplate: s.nameplate ?? null, nameStyle: s.nameStyle ?? null, banner: s.banner ?? null, nameLook: s.nameLook ?? null, theme: s.theme ?? null });
  type V = { displayName: string; pronouns: string; bio: string; bannerColor: string | null; avatarPath: string | null; bannerPath: string | null; style: ReturnType<typeof styleOf> };
  const draft = new Draft<V>(() => ({
    displayName: me.displayName,
    pronouns: me.pronouns,
    bio: me.bio,
    bannerColor: me.bannerColor ?? null,
    avatarPath: me.avatar ? KEEP : null,
    bannerPath: me.banner ? KEEP : null,
    style: styleOf(me.style),
  }));
  const v = $derived(draft.value);
  const url = (path: string | null, current?: string) => (path === KEEP ? current : path ? (describePath(path).previewUrl ?? path) : undefined);
  const avatar = $derived(url(v.avatarPath, me.avatar?.url));
  const shown = $derived(avatar ?? avatarOf({ username: me.username, displayName: v.displayName || me.displayName }));
  const banner = $derived(url(v.bannerPath, me.banner?.url));
  const nameError = $derived(v.displayName.trim() ? null : "Il faut un nom d'affichage.");
  /** Style du brouillon, avec les images déjà connues de mon profil. */
  const style = $derived<ProfileStyle>({
    avatarFrame: v.style.avatarFrame ?? undefined,
    profileEffect: v.style.profileEffect ?? undefined,
    nameplate: v.style.nameplate ?? undefined,
    nameStyle: v.style.nameStyle ?? undefined,
    banner: v.style.banner ?? undefined,
    nameLook: v.style.nameLook ?? undefined,
    theme: v.style.theme ?? undefined,
    custom: me.style.custom,
  });

  const guard = new Guard();
  const sent = (path: string | null, has: boolean) => (path === KEEP || (!path && !has) ? undefined : path);
  async function save() {
    draft.saving = true;
    try {
      core.me = await core.backend.updateProfile({
        displayName: v.displayName.trim(),
        pronouns: v.pronouns.trim(),
        bio: v.bio.trim(),
        bannerColor: v.bannerColor,
        avatarPath: sent(v.avatarPath, !!me.avatar),
        bannerPath: sent(v.bannerPath, !!me.banner),
        style: $state.snapshot(v.style),
      });
      draft.reset();
      ui.toast("success", "Profil enregistré.");
    } catch (e) {
      ui.toast("error", errorText(e));
    } finally {
      draft.saving = false;
    }
  }
  guard.use(draft, save, () => nameError);
  const leave = () => {
    if (guard.canLeave()) onclose();
  };
  $effect(() => (vp.mobile ? undefined : pushLayer(leave)));
  /** Téléphone : la barre du bas ne vient que si l'on part sans enregistrer. */
  let nudged = $state(false);
  $effect(() => {
    if (guard.nudge) nudged = true;
  });
  $effect(() => {
    if (!draft.dirty) nudged = false;
  });

  async function pick(k: "avatarPath" | "bannerPath") {
    const [p] = await core.backend.pickFiles({ multiple: false, images: true });
    if (p) draft.value[k] = p;
  }
  const COLORS = ["#1f3b73", "#1c5d5a", "#2f5d34", "#7a5a1c", "#8a3b24", "#7b2740", "#4e3a78", "#46505c", "#23272e", "#8c8f96"];
  let picker = $state<HTMLInputElement>();
  const customColor = $derived(v.bannerColor && !COLORS.includes(v.bannerColor) ? v.bannerColor : null);

  // Le catalogue est chargé à la demande.
  const pickers = import.meta.glob<{ default: Component<DecorPickerProps> }>("../../decor/DecorPicker.svelte");
  const loadPicker: (() => Promise<{ default: Component<DecorPickerProps> }>) | undefined = Object.values(pickers).at(0);
  const onpick = (kind: DecorationKind, value: string | null) => {
    draft.value.style[STYLE_KEY[kind]] = value;
    if (kind === "name_style" && value) draft.value.style.nameLook = null; // l'un remplace l'autre
  };
</script>

{#snippet card()}
  <div class="card" style={themeStyle(style.theme)} class:themed={!!style.theme} style:--card-bg="var(--bg-elevated)" aria-label="Aperçu du profil">
    <ProfileEffect decor={style} />
    <ProfileHeader seed={me.username} avatar={shown} {banner} bannerColor={v.bannerColor ?? style.theme?.[0]} status={me.status === "invisible" ? "offline" : me.status} customStatus={me.customStatus} decor={style} bannerH={vp.mobile ? 105 : 140} avatarSize={vp.mobile ? 80 : 120} />
    <div class="cb">
      <div class="dn"><StyledName name={v.displayName || "Sans nom"} decor={style} play="always" /></div>
      <p class="un"><UserTag username={me.username} tag={me.tag} />{#if v.pronouns.trim()}{" · " + v.pronouns}{/if}</p>
      {#if v.bio.trim()}
        <div class="bio"><h2>Bio</h2><Markdown content={v.bio} /></div>
      {/if}
    </div>
  </div>
{/snippet}

{#snippet body()}
  {#if page === "look"}
    <LookPanel name={v.displayName || me.displayName} {style} avatar={shown} onlook={(l) => ((draft.value.style.nameLook = l), l && (draft.value.style.nameStyle = null))} ontheme={(t) => (draft.value.style.theme = t)} />
  {:else if page === "decor" && loadPicker}
    {#await loadPicker()}
      <div class="load"><Spinner /></div>
    {:then m}
      {@const DecorPicker = m.default}
      <DecorPicker {style} {onpick} />
    {:catch}
      <p class="err">Impossible d'ouvrir le catalogue. {vp.mobile ? "Ferme cet écran et réessaie." : "Ferme cette fenêtre et réessaie."}</p>
    {/await}
  {:else}
    <div class="form">
      <TextInput label="Nom d'affichage" bind:value={draft.value.displayName} maxlength={32} error={nameError} autocomplete="off" />
      <TextInput label="Pronoms" bind:value={draft.value.pronouns} maxlength={40} placeholder="Ajoute tes pronoms" autocomplete="off" />
      <TextArea label="Bio" hint="Markdown et liens acceptés." bind:value={draft.value.bio} maxlength={190} rows={4} />
      <div class="sep"></div>
      <div>
        <div class="l">Avatar</div>
        <div class="btns">
          <Button size="sm" onclick={() => pick("avatarPath")}>{avatar ? "Changer l'avatar" : "Choisir un avatar"}</Button>
          {#if avatar}<Button size="sm" variant="ghost" onclick={() => (draft.value.avatarPath = null)}>Supprimer l'avatar</Button>{/if}
        </div>
      </div>
      <div>
        <div class="l">Bannière</div>
        <p>Une image, ou à défaut une couleur unie.</p>
        <div class="btns">
          <Button size="sm" variant="secondary" onclick={() => pick("bannerPath")}>{banner ? "Changer l'image" : "Choisir une image"}</Button>
          {#if banner}<Button size="sm" variant="ghost" onclick={() => (draft.value.bannerPath = null)}>Supprimer l'image</Button>{/if}
        </div>
      </div>
      <div class={{ off: banner }}>
        <div class="l">Couleur de bannière</div>
        {#if banner}<p>Masquée par l'image.</p>{/if}
        <div class="colors">
          <button type="button" class="big" aria-label="Couleur personnalisée" style:background={customColor ?? v.bannerColor ?? colorFor(me.username)} onclick={() => picker?.click()}>
            {#if customColor}<Check size={20} />{/if}<span class="pen"><Pencil size={12} /></span>
          </button>
          <input class="pick" type="color" bind:this={picker} value={v.bannerColor ?? "#1f3b73"} tabindex="-1" aria-hidden="true" oninput={(e) => (draft.value.bannerColor = e.currentTarget.value)} />
          <div class="sw">
            {#each COLORS as c (c)}
              <button type="button" aria-label="Couleur {c}" aria-pressed={v.bannerColor === c} style:background={c} onclick={() => (draft.value.bannerColor = c)}>{#if v.bannerColor === c}<Check size={14} strokeWidth={3} />{/if}</button>
            {/each}
          </div>
        </div>
      </div>
    </div>
  {/if}
{/snippet}

{#snippet action()}<button type="button" disabled={!draft.dirty || draft.saving || !!nameError} onclick={save}>Enregistrer</button>{/snippet}

{#if vp.mobile}
  <Page title="Modifier le profil" panel line={false} onclose={leave} {action}>
    <TabStrip
      label="Éditeur de profil"
      bind:value={page}
      tabs={[{ value: "info", label: "Informations" }, { value: "look", label: "Pseudo et thème" }, ...(loadPicker ? [{ value: "decor" as const, label: "Décorations" }] : [])]}
    />
    <div class="m-edit scroll">
      {@render card()}
      {@render body()}
    </div>
    {#if nudged}<div class="m-bar"><UnsavedBar {guard} /></div>{/if}
  </Page>
{:else}
<div class="layer">
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
  <div class="overlay" onclick={leave}></div>
  <div class="win" role="dialog" aria-modal="true" aria-label="Modifier le profil" use:trapFocus>
    <nav aria-label="Éditeur de profil">
      <h1>Mon profil</h1>
      <div class="items">
        <button type="button" class={["item", { on: page === "info" }]} aria-current={page === "info" ? "page" : undefined} onclick={() => (page = "info")}><UserRound size={18} /> Informations</button>
        <button type="button" class={["item", { on: page === "look" }]} aria-current={page === "look" ? "page" : undefined} onclick={() => (page = "look")}><Palette size={18} /> Pseudo et thème</button>
        {#if loadPicker}
          <button type="button" class={["item", { on: page === "decor" }]} aria-current={page === "decor" ? "page" : undefined} onclick={() => (page = "decor")}><Sparkles size={18} /> Décorations</button>
        {/if}
      </div>
    </nav>
    <div class="mid scroll">
      {@render card()}
    </div>
    <div class="side">
      <button type="button" class="x" aria-label="Fermer" onclick={leave}><X size={18} /></button>
      <div class="scroller scroll">
        {@render body()}
      </div>
    </div>
    <div class="bar"><UnsavedBar {guard} /></div>
  </div>
</div>
{/if}

<style>
  .m-edit {
    flex: 1;
    min-height: 0;
    padding: 16px 16px calc(24px + var(--safe-b));
  }
  .m-edit:has(+ .m-bar) {
    padding-bottom: calc(140px + var(--safe-b));
  }
  .m-bar {
    position: absolute;
    left: 12px;
    right: 12px;
    bottom: calc(12px + var(--safe-b));
    z-index: 5;
  }
  .m-edit .card {
    width: 100%;
    min-height: 0;
    margin-bottom: 24px;
  }
  .m-edit .cb {
    padding: 0 16px 16px;
  }
  .m-edit .bio {
    margin-top: 12px;
  }
  .m-edit .btns {
    flex-wrap: wrap;
  }
  .m-edit .btns > :global(.btn) {
    height: 40px;
  }
  .m-edit .sw {
    flex: 1;
    grid-template-columns: repeat(5, 1fr);
    gap: 8px;
  }
  .m-edit .sw button {
    width: 100%;
    height: 28px;
  }
  .layer {
    position: fixed;
    inset: 0;
    z-index: 200;
    display: flex;
    align-items: center;
    justify-content: center;
  }
  .overlay {
    position: absolute;
    inset: 0;
    background: var(--bg-overlay);
    animation: fade var(--t-mid) var(--ease);
  }
  .win {
    position: relative;
    display: flex;
    width: min(1200px, calc(100vw - 64px));
    height: min(800px, calc(100vh - 64px));
    background: var(--wash, none) var(--bg-chat);
    border: 1px solid var(--line-input);
    border-radius: 16px;
    box-shadow: var(--shadow-high);
    overflow: hidden;
    animation: pop var(--t-mid) var(--ease);
  }
  nav {
    flex: none;
    width: 241px;
    background: var(--bg-modal);
    border-right: 1px solid var(--line-input);
  }
  h1 {
    display: flex;
    align-items: center;
    height: 49px;
    padding: 0 16px;
    border-bottom: 1px solid var(--line-input);
    font-size: var(--fs-16);
    font-weight: 500;
  }
  .items {
    padding: 12px 8px;
  }
  .item {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    min-height: 36px;
    margin-bottom: 4px;
    padding: 8px;
    border-radius: var(--r-8);
    font-size: var(--fs-16);
    font-weight: 500;
    line-height: calc(20px * var(--font-scale));
    color: var(--text-muted);
  }
  .item:hover {
    background: var(--bg-nav-hover);
    color: var(--interactive-hover);
  }
  .item.on {
    background: var(--bg-nav-selected);
    color: var(--text-normal);
  }
  .mid {
    flex: none;
    width: 464px;
    padding: 48px 16px 88px 48px;
  }
  .card {
    position: relative;
    width: 400px;
    min-height: 560px;
    border: 1px solid var(--line-input);
    border-radius: 16px;
    background: var(--bg-elevated);
    overflow: hidden;
  }
  .cb {
    position: relative;
    z-index: 1;
    padding: 0 24px 24px;
  }
  .dn {
    font-size: var(--fs-24);
    font-weight: 600;
    line-height: calc(30px * var(--font-scale));
    color: var(--text-strong);
    overflow-wrap: anywhere;
  }
  .un {
    font-size: var(--fs-14);
    line-height: calc(20px * var(--font-scale));
  }
  .bio {
    margin-top: 24px;
  }
  .bio :global(.md) {
    font-size: var(--fs-14);
    line-height: calc(18px * var(--font-scale));
  }
  h2 {
    margin-bottom: 8px;
    font-size: var(--fs-12);
    font-weight: 500;
    color: var(--interactive-normal);
  }
  .side {
    position: relative;
    flex: 1;
    min-width: 0;
    display: flex;
  }
  .scroller {
    flex: 1;
    min-width: 0;
    padding: 56px 48px 88px 16px;
  }
  .x {
    position: absolute;
    z-index: 2;
    top: 8px;
    right: 8px;
    width: 32px;
    height: 32px;
    display: flex;
    align-items: center;
    justify-content: center;
    border: 1px solid var(--line-button);
    border-radius: var(--r-8);
    background: var(--bg-tab-selected);
  }
  .x:hover {
    background: var(--interactive-muted);
  }
  .form {
    display: flex;
    flex-direction: column;
    gap: 24px;
  }
  .form :global(.label),
  .l {
    font-size: var(--fs-16);
    font-weight: 500;
    line-height: calc(20px * var(--font-scale));
  }
  .form p {
    margin-top: 4px;
    font-size: var(--fs-14);
    line-height: calc(18px * var(--font-scale));
    color: var(--interactive-normal);
  }
  .sep {
    height: 1px;
    background: var(--line-input);
  }
  .btns {
    display: flex;
    gap: 8px;
    margin-top: 8px;
  }
  .off .colors {
    opacity: 0.5;
  }
  .colors {
    position: relative;
    display: flex;
    gap: 12px;
    margin-top: 8px;
  }
  .big {
    position: relative;
    flex: none;
    width: 66px;
    height: 50px;
    display: flex;
    align-items: center;
    justify-content: center;
    border: 1px solid var(--line-button);
    border-radius: var(--r-4);
    color: var(--white);
  }
  .pen {
    position: absolute;
    top: 4px;
    right: 4px;
  }
  .pick {
    position: absolute;
    left: 0;
    bottom: 0;
    width: 66px;
    height: 1px;
    opacity: 0;
    pointer-events: none;
  }
  .sw {
    display: grid;
    grid-template-columns: repeat(5, 32px);
    gap: 6px;
  }
  .sw button {
    width: 32px;
    height: 22px;
    display: flex;
    align-items: center;
    justify-content: center;
    border-radius: 6px;
    color: var(--white);
  }
  .load {
    display: flex;
    justify-content: center;
    padding: 64px;
  }
  .err {
    font-size: var(--fs-14);
    color: var(--danger-text);
  }
  .bar {
    position: absolute;
    left: 50%;
    bottom: 16px;
    width: min(720px, calc(100% - 32px));
    transform: translateX(-50%);
  }
  @keyframes fade {
    from {
      opacity: 0;
    }
  }
  @keyframes pop {
    from {
      opacity: 0;
      transform: scale(0.98);
    }
  }
  @media (max-width: 1180px) {
    .mid {
      width: 370px;
      padding-left: 16px;
    }
    .card {
      width: 330px;
    }
    nav {
      width: 180px;
    }
  }
</style>
