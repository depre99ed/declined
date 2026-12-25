<!-- Importer une décoration : fichier, genre, nom, aperçu avec le gabarit superposé. -->
<script lang="ts">
  import { vp } from "../../state/viewport.svelte";
  import { avatarOf } from "../../util/avatar";
  import type { ProfileStyle } from "../../api/types";
  import { core, errorText } from "../../state/core.svelte";
  import { ui } from "../../state/ui.svelte";
  import { creations } from "../../decor/creations.svelte";
  import { KINDS } from "../../decor/catalog";
  import { FIELD, wear } from "../../decor/style.svelte";
  import { ImagePlus } from "../../icons";
  import { describePath } from "../../util/files";
  import { pathOf } from "../../util/drop";
  import Avatar from "../ui/Avatar.svelte";
  import Button from "../ui/Button.svelte";
  import Modal from "../ui/Modal.svelte";
  import Notice from "../ui/Notice.svelte";
  import TextInput from "../ui/TextInput.svelte";
  import Toggle from "../ui/Toggle.svelte";
  import Nameplate from "../../decor/Nameplate.svelte";
  import ProfileCard from "./ProfileCard.svelte";
  import { TEMPLATES, check, type Checked, type CustomKind } from "./templates";
  import { prepare } from "./prepare";

  let { onclose, kind: initial = "avatar_frame" }: { onclose: () => void; kind?: CustomKind } = $props();
  // svelte-ignore state_referenced_locally
  let kind = $state<CustomKind>(initial);
  /** Image choisie, et ce qui sera vraiment importé (la même, ou mise au gabarit). */
  let chosen = $state.raw<File | null>(null);
  let file = $state.raw<File | null>(null);
  let adjust = $state(true);
  let fixed = $state.raw<string[]>([]);
  let info = $state.raw<Checked | null>(null);
  let url = $state<string | null>(null);
  /** Fichier déposé dans l'appli installée : le système ne donne qu'un chemin, donc pas d'aperçu avant l'ajout. */
  let path = $state<string | null>(null);
  let name = $state("");
  /** Nom proposé d'après le fichier : remplacé au fichier suivant tant que la personne n'y a pas touché. */
  let proposed = "";
  function propose(from: string) {
    if (name.trim() && name !== proposed) return;
    name = proposed = pretty(from);
  }
  let error = $state<string | null>(null);
  let guide = $state(true);
  let over = $state(false);
  let busy = $state(false);
  let input = $state<HTMLInputElement>();
  const me = $derived(core.me!);
  const t = $derived(TEMPLATES[kind]);
  const kinds = KINDS.filter((k) => k.kind !== "name_style") as { kind: CustomKind; label: string }[];
  const ready = $derived(!!path || (!!file && !!info));
  const nameError = $derived((chosen || path) && !name.trim() ? "Donne-lui un nom." : null);

  // Style d'essai : l'image choisie, pas encore importée.
  const TRY = "apercu";
  const style = $derived<ProfileStyle>(url ? { ...me.style, [FIELD[kind]]: "custom:" + TRY, custom: { ...me.style.custom, [TRY]: { id: TRY, url, mime: file?.type || "image/png" } } } : me.style);

  $effect(() => {
    const f = file;
    if (!f) return;
    const u = URL.createObjectURL(f);
    url = u;
    return () => URL.revokeObjectURL(u);
  });
  // Le contrôle dépend du genre (proportions, trou) : refait à chaque changement.
  $effect(() => {
    const f = chosen;
    const k = kind;
    const a = adjust;
    if (!f) return;
    let stale = false;
    (async () => {
      try {
        const c = await check(f, k);
        const p = a && !c.animated ? await prepare(f, k).catch(() => null) : null;
        const c2 = p ? await check(p.file, k) : c;
        if (stale) return;
        [file, info, fixed, error] = [p?.file ?? f, c2, p?.done ?? [], null];
      } catch (e) {
        if (stale) return;
        error = errorText(e);
        [info, chosen, file, url] = [null, null, null, null];
      }
    })();
    return () => (stale = true);
  });

  const pretty = (f: string) => f.replace(/\.[^.]+$/, "").replace(/[_-]+/g, " ").slice(0, 40);
  function choose(f: File | undefined) {
    if (!f) return;
    const { mime } = describePath(f.name);
    error = /^image\/(png|apng|gif|webp|jpeg)$/.test(mime) ? null : "Format non pris en charge. Choisis une image PNG, JPEG, APNG, GIF ou WebP.";
    if (error) return;
    info = null;
    path = pathOf(f) ?? null;
    file = null;
    fixed = [];
    adjust = true;
    chosen = path ? null : f;
    propose(f.name);
  }
  function drop(e: DragEvent) {
    e.preventDefault();
    over = false;
    choose(e.dataTransfer?.files[0]);
  }

  async function save(andWear: boolean) {
    if (!ready || nameError) return;
    busy = true;
    error = null;
    try {
      const src = file ? await core.backend.stageFile({ name: file.name, bytes: new Uint8Array(await file.arrayBuffer()) }) : path!;
      const d = await creations.import(kind, name.trim(), src);
      if (!andWear || (await wear(kind, "custom:" + d.id))) ui.toast("success", andWear ? `Tu portes « ${d.name} ».` : `« ${d.name} » ajouté à tes créations.`);
      onclose();
    } catch (e) {
      error = errorText(e);
    } finally {
      busy = false;
    }
  }
</script>

<Modal size="lg" title="Importer une décoration" subtitle="Tes amis la reçoivent chiffrée, avec ton profil. Elle ne passe par aucun site." {onclose}>
  <div class="cols">
    <div class="form">
      <fieldset>
        <legend>Genre</legend>
        <div class="kinds">
          {#each kinds as k (k.kind)}
            <label class:on={kind === k.kind}><input type="radio" name="kind" value={k.kind} bind:group={kind} />{k.label}</label>
          {/each}
        </div>
      </fieldset>

      <div>
        <div class="lab">Image</div>
        <button
          type="button"
          class="drop"
          class:over
          onclick={() => input?.click()}
          ondragover={(e) => {
            e.preventDefault();
            over = true;
          }}
          ondragleave={() => (over = false)}
          ondrop={drop}
        >
          <ImagePlus size={24} />
          <span class="d1 ellipsis">{chosen ? chosen.name : path ? describePath(path).name : "Choisir une image ou la déposer ici"}</span>
          <span class="d2">{path ? vp.mobile ? "Déposée telle quelle, sans aperçu. Pour qu'elle s'ajuste au gabarit, choisis-la en appuyant ici." : "Déposée telle quelle, sans aperçu. Pour qu'elle s'ajuste au gabarit, choisis-la en cliquant ici." : info ? `${info.width} × ${info.height} px${info.animated ? ", animée" : ""}` : "PNG, JPEG, APNG, GIF ou WebP. 1 Mo au maximum si elle est animée."}</span>
        </button>
        <input class="file" type="file" accept="image/png,image/jpeg,image/apng,image/gif,image/webp" bind:this={input} tabindex="-1" aria-hidden="true" onchange={(e) => { choose(e.currentTarget.files?.[0]); e.currentTarget.value = ""; }} />
        <p class="tpl">Gabarit : {t.hint}.</p>
      </div>

      {#if fixed.length || (chosen && !adjust)}
        <div class="tg"><span>Ajuster au gabarit{#if fixed.length}<span class="d2 what">Fait : {fixed.join(", ")}.</span>{/if}</span><Toggle bind:checked={adjust} label="Ajuster au gabarit" /></div>
      {/if}
      {#if error}<p class="err" role="alert">{error}</p>{:else if info?.advice}<Notice tone="warning">{info.advice}</Notice>{/if}
      <TextInput label="Nom" bind:value={name} maxlength={40} error={nameError} autocomplete="off" placeholder="Visible par toi seul" />
      <div class="tg"><span>Afficher le gabarit</span><Toggle bind:checked={guide} label="Afficher le gabarit" /></div>
    </div>

    <div class="view">
      {#if kind === "avatar_frame"}
        <div class="stage">
          <Avatar src={avatarOf(me)} size={192} decor={style} play="always" alt="" />
          {#if guide}<svg class="g" viewBox="0 0 320 320" width="256" height="256" aria-hidden="true"><rect x="1" y="1" width="318" height="318" /><circle cx="160" cy="160" r="120" /></svg>{/if}
        </div>
        <div class="small"><Avatar src={avatarOf(me)} size={80} decor={style} play="always" status="online" alt="" /><Avatar src={avatarOf(me)} size={40} decor={style} play="always" alt="" /><Avatar src={avatarOf(me)} size={32} decor={style} play="always" status="online" alt="" /></div>
      {:else if kind === "nameplate"}
        <div class="stage plate">
          {#if url}<img src={url} alt="" />{/if}
          {#if guide}<svg class="g" viewBox="0 0 640 160" width="300" height="75" aria-hidden="true"><rect x="1" y="1" width="638" height="158" /><path d="M288 0V160" /></svg>{/if}
        </div>
        <div class="row"><Nameplate decor={style} play="always" /><Avatar src={avatarOf(me)} size={32} status="online" alt="" /><span class="ellipsis">{me.displayName}</span></div>
      {:else}
        <div class="card">
          <ProfileCard {style} />
          {#if guide}
            <svg class="g" viewBox="0 0 300 440" width="300" height="440" aria-hidden="true">{#if kind === "banner"}<rect x="1" y="1" width="298" height="104" />{:else}<rect x="1" y="1" width="298" height="438" /><rect x="16" y="150" width="268" height="150" />{/if}</svg>
          {/if}
        </div>
      {/if}
    </div>
  </div>
  {#snippet footer()}
    <Button variant="secondary" disabled={!ready || !!nameError || busy} onclick={() => save(false)}>Ajouter sans porter</Button>
    <Button loading={busy} disabled={!ready || !!nameError} onclick={() => save(true)}>Ajouter et porter</Button>
  {/snippet}
</Modal>

<style>
  .cols {
    display: flex;
    gap: 24px;
  }
  .form {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 16px;
  }
  fieldset {
    margin: 0;
    padding: 0;
    border: 0;
  }
  legend,
  .lab {
    margin-bottom: 8px;
    padding: 0;
    font-size: var(--fs-14);
    font-weight: 500;
    color: var(--text-normal);
  }
  .kinds {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 8px;
  }
  .kinds label {
    position: relative;
    display: flex;
    align-items: center;
    height: 38px;
    padding: 0 12px;
    border-radius: var(--r-8);
    border: 1px solid var(--line-input);
    font-size: var(--fs-14);
    font-weight: 500;
    cursor: pointer;
  }
  .kinds label:hover {
    background: var(--bg-hover);
  }
  .kinds .on {
    border-color: var(--accent);
    color: var(--text-strong);
  }
  .kinds label:focus-within {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }
  .kinds input {
    position: absolute;
    opacity: 0;
    pointer-events: none;
  }
  .drop {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 4px;
    width: 100%;
    padding: 16px 12px;
    border: 1px dashed var(--interactive-muted);
    border-radius: var(--r-8);
    color: var(--interactive-normal);
    text-align: center;
  }
  .drop:hover,
  .drop.over {
    border-color: var(--interactive-normal);
    background: var(--bg-hover);
  }
  .d1 {
    max-width: 100%;
    margin-top: 4px;
    font-size: var(--fs-14);
    font-weight: 500;
    color: var(--text-normal);
  }
  .d2,
  .tpl {
    font-size: var(--fs-12);
    line-height: calc(16px * var(--font-scale));
    color: var(--text-muted);
  }
  .tpl {
    margin-top: 8px;
  }
  .tg {
    display: flex;
    align-items: center;
    justify-content: space-between;
    font-size: var(--fs-14);
    font-weight: 500;
  }
  .what {
    display: block;
    font-weight: 400;
  }
  .file {
    display: none;
  }
  .err {
    font-size: var(--fs-14);
    line-height: calc(18px * var(--font-scale));
    color: var(--danger-text);
  }
  .view {
    flex: none;
    width: 300px;
    min-height: 440px;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 24px;
  }
  .stage {
    position: relative;
    display: flex;
    align-items: center;
    justify-content: center;
    width: 256px;
    height: 256px;
  }
  .stage.plate {
    width: 300px;
    height: 75px;
    background: var(--bg-hover);
  }
  .plate img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .small {
    display: flex;
    align-items: center;
    gap: 32px;
  }
  .card {
    position: relative;
  }
  .g {
    position: absolute;
    inset: 0;
    pointer-events: none;
    fill: none;
    stroke: var(--accent-text);
    stroke-width: 2;
    stroke-dasharray: 5 5;
  }
  .row {
    position: relative;
    isolation: isolate;
    display: flex;
    align-items: center;
    gap: 12px;
    width: 248px;
    height: 42px;
    padding: 0 8px;
    border-radius: var(--r-8);
    background: var(--bg-selected);
    font-size: var(--fs-16);
    font-weight: 500;
  }
</style>
