<!-- Thèmes de couleur : quelques-uns tout faits, et le sien (deux couleurs, angle, intensité). -->
<script lang="ts">
  import { words } from "../../util/words";
  import type { ColorTheme } from "../../api/types";
  import { core } from "../../state/core.svelte";
  import { PRESET_THEMES, swatch, valid } from "../../util/appTheme";
  import { Check, Plus } from "../../icons";
  import Button from "../ui/Button.svelte";
  import Slider from "../ui/Slider.svelte";
  import ColorSlots from "../profile/ColorSlots.svelte";

  const current = $derived(valid(core.settings?.colorTheme) ? core.settings!.colorTheme! : null);
  const same = (a: ColorTheme, b: ColorTheme | null) => !!b && a.from === b.from && a.to === b.to && a.angle === b.angle && a.strength === b.strength;
  const preset = $derived(PRESET_THEMES.find((p) => same(p.theme, current)));
  const use = (t: ColorTheme | null) => core.setSettings({ colorTheme: t });
  const change = (patch: Partial<ColorTheme>) => use({ ...(current ?? PRESET_THEMES[0].theme), ...patch });
</script>

<div>
  <div class="l">Couleurs</div>
  <div class="grid" role="radiogroup" aria-label="Thème de couleur">
    {#each PRESET_THEMES as p (p.label)}
      {@const on = same(p.theme, current)}
      <button type="button" role="radio" aria-checked={on} class={["th", { on }]} onclick={() => use({ ...p.theme })}>
        <span class="sw" style:background={swatch(p.theme)}>{#if on}<Check size={16} strokeWidth={3} />{/if}</span>{p.label}
      </button>
    {/each}
    {#if current && !preset}
      <button type="button" role="radio" aria-checked="true" class="th on"><span class="sw" style:background={swatch(current)}><Check size={16} strokeWidth={3} /></span>Le mien</button>
    {/if}
  </div>
  {#if !current}
    <div class="make"><Button variant="secondary" size="sm" onclick={() => change({ strength: 75 })}><Plus size={16} /> Créer le mien</Button></div>
  {/if}
</div>

{#if current}
  <div class="editor">
    <ColorSlots colors={[current.from, current.to]} labels={["Début", "Fin"]} onchange={(c) => change({ from: c[0], to: c[1] })} />
    <div class="f">
      <span>Angle</span>
      {#key current.angle}<Slider label="Angle du dégradé" value={current.angle} min={0} max={360} step={5} format={(v) => `${v}°`} onchange={(v) => change({ angle: v })} />{/key}
    </div>
    <div class="f">
      <span>Intensité</span>
      {#key current.strength}<Slider label="Intensité des couleurs" value={current.strength} min={0} max={100} step={5} format={(v) => `${v} %`} onchange={(v) => change({ strength: v })} />{/key}
    </div>
    <p>L'intensité est limitée d'elle-même pour que le texte reste lisible. Ces couleurs ne sont visibles que sur {words.yours}.</p>
  </div>
{/if}

<style>
  .l {
    margin-bottom: 16px;
    font-size: var(--fs-16);
    font-weight: 500;
  }
  .grid {
    display: flex;
    flex-wrap: wrap;
    gap: 16px;
  }
  .th {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
    width: 64px;
    font-size: var(--fs-14);
    color: var(--interactive-normal);
    border-radius: var(--r-8);
  }
  .th.on {
    color: var(--text-normal);
  }
  .sw {
    width: 48px;
    height: 48px;
    display: flex;
    align-items: center;
    justify-content: center;
    border-radius: var(--r-8);
    border: 1px solid var(--line-button);
    color: var(--white);
  }
  .on .sw {
    border: 3px solid var(--accent);
  }
  .make {
    margin-top: 16px;
  }
  .editor {
    display: flex;
    flex-direction: column;
    gap: 16px;
  }
  .f {
    display: grid;
    grid-template-columns: 96px minmax(0, 1fr);
    align-items: center;
    gap: 16px;
    font-size: var(--fs-14);
    font-weight: 500;
  }
  p {
    font-size: var(--fs-12);
    color: var(--text-muted);
  }
</style>
