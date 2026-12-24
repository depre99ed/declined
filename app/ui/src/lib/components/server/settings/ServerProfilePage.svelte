<!-- Profil du serveur (capture 24) : nom, icône, bannière, description, aperçu de la carte d'invitation. -->
<script lang="ts">
  import type { Server } from "../../../api/types";
  import { core, errorText } from "../../../state/core.svelte";
  import { ui } from "../../../state/ui.svelte";
  import { Draft, getGuard } from "../../../state/draft.svelte";
  import { describePath } from "../../../util/files";
  import { stageFiles } from "../../../util/stage";
  import { initials } from "../../../util/avatar";
  import Button from "../../ui/Button.svelte";
  import TextInput from "../../ui/TextInput.svelte";
  import TextArea from "../../ui/TextArea.svelte";
  import PageHead from "./PageHead.svelte";

  let { server }: { server: Server } = $props();
  // KEEP = image actuelle, null = aucune, autre = chemin d'une nouvelle image.
  const KEEP = "keep";
  type V = { name: string; description: string; iconPath: string | null; bannerPath: string | null };
  const draft = new Draft<V>(() => ({ name: server.name, description: server.description, iconPath: server.icon ? KEEP : null, bannerPath: server.banner ? KEEP : null }));
  const v = $derived(draft.value);
  const url = (path: string | null, current?: string) => (path === KEEP ? current : path ? (describePath(path).previewUrl ?? path) : undefined);
  const icon = $derived(url(v.iconPath, server.icon?.url));
  const banner = $derived(url(v.bannerPath, server.banner?.url));
  const nameError = $derived(v.name.trim() ? null : "Le serveur doit avoir un nom.");
  const sent = (path: string | null, has: boolean) => (path === KEEP || (!path && !has) ? undefined : path);

  async function save() {
    draft.saving = true;
    try {
      await core.backend.updateServer({ serverId: server.id, name: v.name.trim(), description: v.description.trim(), iconPath: sent(v.iconPath, !!server.icon), bannerPath: sent(v.bannerPath, !!server.banner) });
      draft.reset();
    } catch (e) {
      ui.toast("error", errorText(e));
    } finally {
      draft.saving = false;
    }
  }
  getGuard().use(draft, save, () => nameError);

  async function pick(k: "iconPath" | "bannerPath") {
    const [p] = await core.backend.pickFiles({ multiple: false, images: true });
    if (p) draft.value[k] = p;
  }
  // Bannières prêtes à l'emploi : un fond uni éclairé par le bas, dessiné ici puis traité comme une image choisie.
  const PRESETS = [
    ["Ardoise", "#4a5568", "#0b0d11"], ["Bleu nuit", "#4f8cff", "#0c1f4a"], ["Lagon", "#5fd0d6", "#0d5a66"], ["Forêt", "#7fc06a", "#1d4a22"], ["Olive", "#c8c45a", "#4d4a12"],
    ["Ambre", "#ffc062", "#8a4a08"], ["Terre cuite", "#ff8d6b", "#8c2a14"], ["Cerise", "#ff6d86", "#7d1230"], ["Prune", "#c98be0", "#4a1a63"], ["Craie", "#e6e8ec", "#7b8190"],
  ] as const;
  const made = new Map<string, string>();
  let chosen = $state<string | null>(null);
  async function preset([name, light, deep]: (typeof PRESETS)[number]) {
    try {
      let path = made.get(name);
      if (!path) {
        const c = Object.assign(document.createElement("canvas"), { width: 960, height: 384 });
        const g = c.getContext("2d")!;
        const fill = g.createRadialGradient(480, 440, 0, 480, 440, 620);
        fill.addColorStop(0, light);
        fill.addColorStop(1, deep);
        g.fillStyle = fill;
        g.fillRect(0, 0, 960, 384);
        const blob = await new Promise<Blob>((ok, ko) => c.toBlob((b) => (b ? ok(b) : ko(new Error("Image impossible à créer."))), "image/png"));
        path = (await stageFiles([new File([blob], "banniere.png", { type: "image/png" })]))[0].path;
        made.set(name, path);
      }
      draft.value.bannerPath = path;
      chosen = path;
    } catch (e) {
      ui.toast("error", errorText(e));
    }
  }
  const online = $derived(server.members.filter((m) => core.status(m.userId) !== "offline").length);
</script>

<div class="cols">
  <div class="form">
    <PageHead title="Profil du serveur" text="Le nom et l'icône apparaissent dans la colonne des serveurs et dans les invitations." />
    <TextInput label="Nom" bind:value={draft.value.name} maxlength={100} error={nameError} />
    <div class="sep"></div>
    <div class="f">
      <div class="l">Icône</div>
      <p>Une image carrée d'au moins 512 × 512 pixels.</p>
      <div class="btns">
        <Button size="sm" onclick={() => pick("iconPath")}>{icon ? "Changer l'icône du serveur" : "Choisir une icône"}</Button>
        {#if icon}<Button size="sm" variant="ghost" onclick={() => (draft.value.iconPath = null)}>Supprimer l'icône</Button>{/if}
      </div>
    </div>
    <div class="sep"></div>
    <div class="f">
      <div class="l">Bannière</div>
      <p>Affichée en haut de la colonne des salons. Choisis un fond ou ta propre image (960 × 384 pixels conviennent).</p>
      <div class="presets" role="group" aria-label="Fonds de bannière">
        {#each PRESETS as p (p[0])}
          {@const on = chosen !== null && v.bannerPath === chosen && made.get(p[0]) === chosen}
          <button type="button" class:on aria-label={p[0]} aria-pressed={on} style="background: radial-gradient(75% 130% at 50% 115%, {p[1]}, {p[2]})" onclick={() => preset(p)}></button>
        {/each}
      </div>
      <div class="btns">
        <Button size="sm" variant="secondary" onclick={() => pick("bannerPath")}>{banner ? "Changer la bannière" : "Choisir une bannière"}</Button>
        {#if banner}<Button size="sm" variant="ghost" onclick={() => (draft.value.bannerPath = null)}>Supprimer la bannière</Button>{/if}
      </div>
    </div>
    <div class="sep"></div>
    <TextArea label="Description" bind:value={draft.value.description} maxlength={300} rows={4} placeholder="De quoi parle ce serveur ?" />
  </div>
  <aside aria-label="Aperçu">
    <div class="card">
      <div class="ban">{#if banner}<img src={banner} alt="" />{/if}</div>
      <div class="ico">{#if icon}<img src={icon} alt="" />{:else}{initials(v.name || "?")}{/if}</div>
      <div class="body">
        <div class="n">{v.name || "Sans nom"}</div>
        <div class="m"><span class="on"></span>{online} en ligne<span class="all"></span>{server.members.length} membre{server.members.length > 1 ? "s" : ""}</div>
        {#if v.description.trim()}<p>{v.description}</p>{/if}
      </div>
    </div>
  </aside>
</div>

<style>
  .cols {
    display: flex;
    align-items: flex-start;
    gap: 40px;
  }
  .form {
    flex: 0 1 560px;
    min-width: 0;
  }
  .form :global(.label) {
    font-size: var(--fs-16);
    line-height: calc(20px * var(--font-scale));
  }
  .sep {
    height: 1px;
    margin: 40px 0;
    background: var(--bg-tab-selected);
  }
  .l {
    font-size: var(--fs-16);
    font-weight: 500;
    line-height: calc(20px * var(--font-scale));
  }
  .f p {
    margin: 4px 0 8px;
    font-size: var(--fs-14);
    line-height: calc(18px * var(--font-scale));
    color: var(--interactive-normal);
  }
  .presets {
    display: grid;
    grid-template-columns: repeat(5, 1fr);
    gap: 8px;
    margin-bottom: 12px;
  }
  .presets button {
    height: 64px;
    border-radius: var(--r-8);
    border: 2px solid var(--bg-app);
    outline: 2px solid transparent;
    transition: outline-color 150ms;
  }
  .presets button:hover {
    outline-color: var(--line-input);
  }
  .presets button.on {
    outline-color: var(--accent);
  }
  .btns {
    display: flex;
    gap: 8px;
  }
  aside {
    flex: none;
    width: 300px;
    position: sticky;
    top: 0;
  }
  .card {
    position: relative;
    border: 1px solid var(--line-input);
    border-radius: 16px;
    background: var(--bg-elevated);
    overflow: hidden;
  }
  .ban {
    height: 120px;
    background: var(--bg-tab-selected);
  }
  .ban img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .ico {
    position: absolute;
    left: 16px;
    top: 86px;
    width: 70px;
    height: 70px;
    display: flex;
    align-items: center;
    justify-content: center;
    border: 3px solid var(--bg-elevated);
    border-radius: 18px;
    background: var(--wash, none) var(--bg-app);
    font-size: var(--fs-16);
    font-weight: 500;
    overflow: hidden;
  }
  .ico img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .body {
    padding: 44px 16px 16px;
  }
  .n {
    font-size: var(--fs-16);
    font-weight: 600;
    line-height: calc(20px * var(--font-scale));
    overflow-wrap: anywhere;
  }
  .m {
    display: flex;
    align-items: center;
    gap: 4px;
    font-size: var(--fs-14);
    line-height: calc(20px * var(--font-scale));
    color: var(--interactive-normal);
  }
  .on,
  .all {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--status-online);
  }
  .all {
    margin-left: 6px;
    background: var(--status-offline);
  }
  .body p {
    margin-top: 8px;
    font-size: var(--fs-14);
    line-height: calc(18px * var(--font-scale));
    overflow-wrap: anywhere;
  }
  @media (max-width: 1500px) {
    aside {
      display: none;
    }
  }
</style>
