<!-- Style du pseudo et thème de la carte : aperçu en direct, rien n'est envoyé avant « Enregistrer ». -->
<script lang="ts">
  import type { NameLook, ProfileStyle } from "../../api/types";
  import { core } from "../../state/core.svelte";
  import { avatarOf } from "../../util/avatar";
  import StyledName from "../../decor/StyledName.svelte";
  import { DEFAULT_LOOK, EFFECTS, fit, FONTS, lookCss } from "../../decor/looks";
  import Avatar from "../ui/Avatar.svelte";
  import Button from "../ui/Button.svelte";
  import ColorSlots from "./ColorSlots.svelte";

  let { name, style, avatar, onlook, ontheme }: { name: string; style: ProfileStyle; avatar?: string; onlook: (l: NameLook | null) => void; ontheme: (t: [string, string] | null) => void } = $props();
  const look = $derived(style.nameLook ?? null);
  const set = (patch: Partial<NameLook>) => {
    const next = { ...(look ?? DEFAULT_LOOK), ...patch };
    onlook({ ...next, colors: fit(next.colors, EFFECTS[next.effect].colors) });
  };
  const THEMES: [string, string][] = [
    ["#1f3b73", "#6cb6ff"],
    ["#2f5d34", "#8ddb8c"],
    ["#7b2740", "#f48fb1"],
    ["#4e3a78", "#c297ff"],
    ["#8a3b24", "#f5c451"],
    ["#23272e", "#8c8f96"],
  ];
</script>

<div class="look">
  <section aria-label="Aperçu du pseudo">
    <h2>Aperçu</h2>
    <div class="demo">
      <div class="row">
        <Avatar src={avatar ?? avatarOf(core.me)} size={32} status="online" alt="" />
        <span class="n ellipsis"><StyledName {name} decor={style} play="always" /></span>
        <small>Liste des membres</small>
      </div>
      <div class="row msg">
        <Avatar src={avatar ?? avatarOf(core.me)} size={40} alt="" />
        <div>
          <div class="n"><StyledName {name} decor={style} play="always" /> <time>10:42</time></div>
          <p>Voilà à quoi ressemblera ton nom.</p>
        </div>
      </div>
    </div>
  </section>

  <section>
    <h2>Police</h2>
    <div class="fonts" role="radiogroup" aria-label="Police du pseudo">
      {#each FONTS as f, i (f.label)}
        <button type="button" role="radio" aria-checked={look?.font === i} class={["f", { on: look?.font === i }]} style:font-family={f.family} style:font-weight={f.weight ?? 600} onclick={() => set({ font: i })}>{f.label}</button>
      {/each}
    </div>
  </section>

  <section>
    <h2>Effet</h2>
    <div class="fx" role="radiogroup" aria-label="Effet du pseudo">
      {#each EFFECTS as e, i (e.label)}
        {@const css = lookCss({ font: look?.font ?? 0, effect: i, colors: fit(look?.colors ?? DEFAULT_LOOK.colors, e.colors) })}
        <button type="button" role="radio" aria-checked={look?.effect === i} class={["f", { on: look?.effect === i }]} onclick={() => set({ effect: i })}><span class={["sn", { clip: css?.clip }]} style={css?.style}>{e.label}</span></button>
      {/each}
    </div>
  </section>

  {#if look}
    <section>
      <h2>Couleurs</h2>
      <ColorSlots colors={look.colors} onchange={(colors) => set({ colors })} />
      <p class="hint">Une couleur trop sombre est éclaircie à l'affichage pour rester lisible.</p>
    </section>
    <div><Button size="sm" variant="ghost" onclick={() => onlook(null)}>Retirer le style du pseudo</Button></div>
  {/if}
  <p class="hint">Les amis restés sur une version plus ancienne voient ton nom sans style.</p>

  <section>
    <h2>Thème du profil</h2>
    <p class="hint">Deux couleurs sur ta carte de profil.</p>
    <div class="themes">
      {#each THEMES as t (t[0])}
        <button type="button" class={["th", { on: style.theme?.[0] === t[0] && style.theme?.[1] === t[1] }]} aria-pressed={style.theme?.[0] === t[0] && style.theme?.[1] === t[1]} aria-label="Thème {t[0]} et {t[1]}" style:background="linear-gradient(160deg, {t[0]}, {t[1]})" onclick={() => ontheme([...t])}></button>
      {/each}
    </div>
    {#if style.theme}
      <ColorSlots colors={style.theme} labels={["Principale", "Accent"]} onchange={(c) => ontheme([c[0], c[1]])} />
      <div><Button size="sm" variant="ghost" onclick={() => ontheme(null)}>Retirer le thème</Button></div>
    {:else}
      <div><Button size="sm" variant="secondary" onclick={() => ontheme([...THEMES[0]])}>Choisir mes couleurs</Button></div>
    {/if}
  </section>
</div>

<style>
  .look,
  section {
    display: flex;
    flex-direction: column;
    gap: 24px;
  }
  section {
    gap: 12px;
  }
  h2 {
    font-size: var(--fs-16);
    font-weight: 500;
  }
  .demo {
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 12px;
    border: 1px solid var(--line-field);
    border-radius: var(--r-8);
  }
  .row {
    display: flex;
    align-items: center;
    gap: 12px;
    min-width: 0;
  }
  .row small {
    margin-left: auto;
    font-size: var(--fs-12);
    color: var(--text-muted);
  }
  .msg {
    align-items: flex-start;
  }
  .n {
    font-size: var(--fs-16);
    font-weight: 500;
  }
  time {
    margin-left: 4px;
    font-size: var(--fs-12);
    font-weight: 400;
    color: var(--text-muted);
  }
  .msg p {
    font-size: var(--fs-14);
    color: var(--text-message);
  }
  .fonts,
  .fx {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(104px, 1fr));
    gap: 8px;
  }
  .f {
    min-height: 40px;
    padding: 4px 8px;
    border: 1px solid var(--line-button);
    border-radius: var(--r-8);
    font-size: var(--fs-14);
    color: var(--text-normal);
    overflow: hidden;
  }
  .f:hover {
    background: var(--bg-nav-hover);
  }
  .f.on {
    border-color: var(--accent);
    background: var(--bg-nav-selected);
  }
  .clip {
    color: transparent;
    -webkit-text-fill-color: transparent;
    -webkit-background-clip: text;
    background-clip: text;
  }
  .hint {
    font-size: var(--fs-12);
    color: var(--text-muted);
  }
  .themes {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
  .th {
    width: 48px;
    height: 48px;
    border-radius: var(--r-8);
    border: 1px solid var(--line-button);
  }
  .th.on {
    border: 3px solid var(--accent);
  }
</style>
