<!-- Mon profil dans un seul serveur : pseudo, avatar, bannière, bio, thème. Vide : mon profil habituel. -->
<script lang="ts">
  import { core, errorText } from "../../state/core.svelte";
  import { describePath } from "../../util/files";
  import { colorFor } from "../../util/avatar";
  import Avatar from "../ui/Avatar.svelte";
  import Button from "../ui/Button.svelte";
  import Modal from "../ui/Modal.svelte";
  import TextArea from "../ui/TextArea.svelte";
  import TextInput from "../ui/TextInput.svelte";
  import ColorSlots from "../profile/ColorSlots.svelte";
  import { themeStyle } from "../profile/theme";

  let { serverId, onclose }: { serverId: string; onclose: () => void } = $props();
  const server = $derived(core.server(serverId));
  const persona = $derived(!!server?.separateIdentity);
  // svelte-ignore state_referenced_locally
  const start = core.member(serverId, core.me!.userId);
  let nick = $state(start?.nickname ?? "");
  let bio = $state(start?.bio ?? "");
  let theme = $state<[string, string] | null>(start?.theme ? [start.theme[0], start.theme[1]] : null);
  // undefined : inchangé ; null : retiré ; sinon un fichier choisi.
  let avatarPath = $state<string | null | undefined>(undefined);
  let bannerPath = $state<string | null | undefined>(undefined);
  let busy = $state(false);
  let error = $state<string | null>(null);

  const shown = (path: string | null | undefined, current?: string) => (path === undefined ? current : path ? (describePath(path).previewUrl ?? path) : undefined);
  const avatar = $derived(shown(avatarPath, start?.avatar?.url));
  const banner = $derived(shown(bannerPath, start?.banner?.url));
  const fallback = $derived(persona ? core.avatarUrl(core.me!.userId, serverId) : (core.me?.avatar?.url ?? core.avatarUrl(core.me!.userId)));

  async function pick(which: "avatar" | "banner") {
    const [p] = await core.backend.pickFiles({ multiple: false, images: true });
    if (!p) return;
    if (which === "avatar") avatarPath = p;
    else bannerPath = p;
  }
  async function save(e: SubmitEvent) {
    e.preventDefault();
    busy = true;
    error = null;
    try {
      await core.backend.setServerProfile({ serverId, nickname: nick.trim() || null, bio: bio.trim() || null, theme: theme ? [theme[0], theme[1]] : null, avatarPath, bannerPath });
      onclose();
    } catch (err) {
      error = errorText(err);
    } finally {
      busy = false;
    }
  }
</script>

<Modal title="Mon profil sur ce serveur" subtitle="Visible sur {server?.name} seulement. Ce que tu laisses vide reprend ton profil habituel. Les membres restés sur une version plus ancienne ne voient que le pseudo." {onclose}>
  <form id="server-profile" onsubmit={save}>
    <div class="preview" class:themed={!!theme} style={themeStyle(theme)}>
      <div class="banner" style:background={theme?.[0] ?? colorFor(core.me!.username)}>{#if banner}<img src={banner} alt="" />{/if}</div>
      <div class="who">
        <Avatar src={avatar ?? fallback} size={64} alt="" />
        <span class="ellipsis">{nick.trim() || core.me?.displayName}</span>
      </div>
    </div>
    <TextInput label="Pseudo" bind:value={nick} maxlength={32} placeholder={core.me?.displayName} data-autofocus autocomplete="off" />
    <div class="btns">
      <Button size="sm" onclick={() => pick("avatar")}>Choisir un avatar</Button>
      {#if avatar}<Button size="sm" variant="ghost" onclick={() => (avatarPath = null)}>Retirer l'avatar</Button>{/if}
      <Button size="sm" variant="secondary" onclick={() => pick("banner")}>Choisir une bannière</Button>
      {#if banner}<Button size="sm" variant="ghost" onclick={() => (bannerPath = null)}>Retirer la bannière</Button>{/if}
    </div>
    <TextArea label="Bio" bind:value={bio} maxlength={190} rows={3} />
    <div class="theme">
      <span class="l">Thème</span>
      {#if theme}
        <ColorSlots colors={theme} labels={["Principale", "Accent"]} onchange={(c) => (theme = [c[0], c[1]])} />
        <div><Button size="sm" variant="ghost" onclick={() => (theme = null)}>Retirer le thème</Button></div>
      {:else}
        <div><Button size="sm" variant="secondary" onclick={() => (theme = ["#1f3b73", "#6cb6ff"])}>Choisir deux couleurs</Button></div>
      {/if}
    </div>
    {#if error}<p class="err" role="alert">{error}</p>{/if}
  </form>
  {#snippet footer()}
    <Button variant="secondary" size="lg" onclick={onclose}>Annuler</Button>
    <Button type="submit" form="server-profile" size="lg" loading={busy}>Enregistrer</Button>
  {/snippet}
</Modal>

<style>
  form,
  .theme {
    display: flex;
    flex-direction: column;
    gap: 16px;
  }
  .theme {
    gap: 8px;
  }
  .preview {
    border: 1px solid var(--line-field);
    border-radius: var(--r-8);
    overflow: hidden;
  }
  .banner {
    height: 72px;
  }
  .banner img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .who {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 12px;
    font-size: var(--fs-16);
    font-weight: 600;
    min-width: 0;
  }
  .btns {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
  .l {
    font-size: var(--fs-14);
    font-weight: 500;
  }
  .err {
    font-size: var(--fs-14);
    color: var(--danger-text);
  }
</style>
