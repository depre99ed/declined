<script lang="ts">
  import { isPhone } from "../../util/platform";
  import { avatarOf } from "../../util/avatar";
  import { core } from "../../state/core.svelte";
  import { Check } from "../../icons";
  import Avatar from "../ui/Avatar.svelte";
  import Section from "./Section.svelte";
  import RadioRow from "./RadioRow.svelte";
  const s = $derived(core.settings!);
  import ThemeCreator from "./ThemeCreator.svelte";
  import Toggle from "../ui/Toggle.svelte";
  import Row from "./Row.svelte";
  import AppIconPicker from "./AppIconPicker.svelte";
  const themes = [
    { id: "dark" as const, label: "Sombre", color: "#313338" },
    { id: "black" as const, label: "Noir", color: "#000000" },
  ];
  // Pas fixes : 14, 15, 16, 18 et 20 px pour le texte des messages.
  const sizes = [14, 15, 16, 18, 20];
  const px = $derived(Math.round(s.fontScale * 16));
  const idx = $derived(Math.max(0, sizes.indexOf(px)));
</script>

<Section id="theme" title="Thème">
  <div>
    <div class="l">Thèmes par défaut</div>
    <div class="themes" role="radiogroup" aria-label="Thème">
      {#each themes as t (t.id)}
        {@const on = !s.colorTheme && s.theme === t.id}
        <button type="button" role="radio" aria-checked={on} class={["th", { on }]} onclick={() => core.setSettings({ theme: t.id, colorTheme: null })}>
          <span class="sw" style:background={t.color}></span>
          {#if on}<span class="ck"><Check size={14} strokeWidth={3} /></span>{/if}
          <span class="n">{t.label}</span>
        </button>
      {/each}
    </div>
  </div>
  <ThemeCreator />
</Section>

<Section id="icone" title="Icône de l'appli" text={isPhone ? "Celle de ton écran d'accueil." : "Celle de la barre des tâches et de la zone près de l'horloge. Un raccourci ou une appli épinglée gardent l'icône bleue."}><AppIconPicker /></Section>

<Section id="pseudos" title="Styles des pseudos">
  <Row label="Ne pas voir les styles des autres" text="Leurs noms s'affichent simplement, sans police ni effet. Les tiens ne changent pas. Ton style à toi se choisit dans « Modifier le profil ».">
    {#snippet control()}<Toggle label="Ne pas voir les styles des autres" checked={s.hideNameStyles} onchange={(v) => core.setSettings({ hideNameStyles: v })} />{/snippet}
  </Row>
</Section>

<Section id="texte" title="Taille du texte" text={isPhone ? "S'applique aux messages et à toute l'interface. La taille du texte d'Android ne change rien ici : c'est ce curseur qui compte." : "S'applique aux messages et à toute l'interface."}>
  <div class="scale">
    <input type="range" min="0" max={sizes.length - 1} step="1" value={idx} aria-label="Taille du texte" aria-valuetext="{px} pixels" style="--pct:{(idx / (sizes.length - 1)) * 100}%" oninput={(e) => core.setSettings({ fontScale: sizes[Number(e.currentTarget.value)] / 16 })} />
    <div class="ticks" aria-hidden="true">
      {#each sizes as z (z)}<span class={{ on: z === px }}>{z} px</span>{/each}
    </div>
  </div>
  <div class="demo" aria-label="Aperçu">
    <Avatar src={avatarOf(core.me)} size={40} alt="" />
    <div>
      <div class="dn">{core.me?.displayName} <time>10:42</time></div>
      <p>Voilà la taille de tes messages.</p>
    </div>
  </div>
</Section>

<Section id="messages" title="Messages">
  <RadioRow
    label="Affichage des messages"
    value={s.compactMode}
    options={[
      { value: false, label: "Confort", text: "Avatar et nom au-dessus du message." },
      { value: true, label: "Compact", text: "Heure, nom et message sur une seule ligne, sans avatar." },
    ]}
    onchange={(v) => core.setSettings({ compactMode: v })}
  />
</Section>

<style>
  .l {
    font-size: var(--fs-16);
    font-weight: 500;
    margin-bottom: 16px;
  }
  .themes {
    display: flex;
    gap: 16px;
  }
  .th {
    position: relative;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
    font-size: var(--fs-14);
    color: var(--interactive-normal);
    border-radius: var(--r-8);
  }
  .sw {
    width: 48px;
    height: 48px;
    border-radius: var(--r-8);
    border: 1px solid var(--text-faint);
  }
  .th.on {
    color: var(--text-normal);
  }
  .th.on .sw {
    border: 3px solid var(--accent);
  }
  .ck {
    position: absolute;
    top: -6px;
    right: -6px;
    width: 20px;
    height: 20px;
    display: flex;
    align-items: center;
    justify-content: center;
    border-radius: 50%;
    background: var(--accent);
    color: var(--white);
  }
  .scale input {
    display: block;
    width: 100%;
    margin: 0;
    appearance: none;
    height: 4px;
    border-radius: 2px;
    background: linear-gradient(to right, var(--accent) var(--pct), var(--interactive-muted) var(--pct));
    cursor: pointer;
  }
  .scale input::-webkit-slider-thumb {
    appearance: none;
    width: 16px;
    height: 16px;
    border-radius: 50%;
    background: var(--white);
  }
  .scale input:focus-visible {
    outline: none;
  }
  .scale input:focus-visible::-webkit-slider-thumb {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }
  .ticks {
    display: flex;
    justify-content: space-between;
    margin-top: 12px;
    font-size: 12px;
    color: var(--text-muted);
  }
  .ticks .on {
    color: var(--text-normal);
    font-weight: 500;
  }
  .demo {
    display: flex;
    gap: 16px;
    padding: 16px;
    border: 1px solid var(--line-field);
    border-radius: var(--r-8);
  }
  .dn {
    font-size: var(--fs-16);
    font-weight: 500;
    line-height: calc(22px * var(--font-scale));
  }
  time {
    margin-left: 4px;
    font-size: var(--fs-12);
    font-weight: 400;
    color: var(--text-muted);
  }
  .demo p {
    font-size: var(--fs-16);
    line-height: calc(22px * var(--font-scale));
    color: var(--text-message);
  }
</style>
