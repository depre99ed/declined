<!-- Dernière étape avant d'ajouter un son : le passage gardé (5 s au plus), un nom, un emoji, un volume. -->
<script lang="ts">
  import { errorText } from "../../../state/core.svelte";
  import { core } from "../../../state/core.svelte";
  import { ui } from "../../../state/ui.svelte";
  import { cut, MAX_SOUND_MS, uploadSound, type Source } from "../../../audio/importSound";
  import { Pause, Play, SmilePlus, X } from "../../../icons";
  import Button from "../../ui/Button.svelte";
  import Modal from "../../ui/Modal.svelte";
  import Popout from "../../ui/Popout.svelte";
  import Slider from "../../ui/Slider.svelte";
  import TextInput from "../../ui/TextInput.svelte";
  import EmojiPicker from "../../chat/EmojiPicker.svelte";
  import Waveform from "../../chat/Waveform.svelte";

  let { serverId, source, onclose }: { serverId: string; source: Source; onclose: () => void } = $props();
  // svelte-ignore state_referenced_locally
  let name = $state(source.name);
  let start = $state(0);
  let volume = $state(100);
  let emoji = $state<string | null>(null);
  let picking = $state(false);
  let busy = $state(false);
  let anchor = $state<HTMLButtonElement>();
  const long = $derived(source.durationMs > MAX_SOUND_MS);
  const kept = $derived(Math.min(MAX_SOUND_MS, source.durationMs - start));
  const sec = (ms: number) => `${(ms / 1000).toFixed(1).replace(".", ",")} s`;

  let ctx: AudioContext | null = null;
  let node: AudioBufferSourceNode | null = null;
  let playing = $state(false);
  function stop() {
    const n = node;
    node = null;
    playing = false;
    n?.stop();
  }
  async function listen() {
    if (playing) return stop();
    try {
      const s = core.settings;
      ctx ??= new AudioContext({ sampleRate: 48_000 });
      const out = ctx as AudioContext & { setSinkId?(id: string): Promise<void> };
      if (s?.outputDeviceId) await out.setSinkId?.(s.outputDeviceId).catch(() => {});
      const pcm = cut(source, start);
      const buffer = ctx.createBuffer(pcm.length, pcm[0].length, 48_000);
      pcm.forEach((c, i) => buffer.copyToChannel(c, i));
      const src = new AudioBufferSourceNode(ctx, { buffer });
      const gain = (volume / 100) * (s?.soundboardVolume || 0.7) * Math.min(1, s?.outputVolume ?? 1);
      src.connect(new GainNode(ctx, { gain })).connect(ctx.destination);
      src.onended = () => node === src && stop();
      src.start();
      node = src;
      playing = true;
    } catch {
      ui.toast("error", "L'écoute n'a pas pu démarrer.");
    }
  }
  $effect(() => () => {
    stop();
    void ctx?.close();
  });

  async function go(e: SubmitEvent) {
    e.preventDefault();
    if (!name.trim() || busy) return;
    busy = true;
    stop();
    try {
      await uploadSound(serverId, source, { name: name.trim(), startMs: start, emoji, volume });
      onclose();
    } catch (err) {
      ui.toast("error", errorText(err));
    } finally {
      busy = false;
    }
  }
</script>

<Modal title="Ajouter un son" size="cc" {onclose}>
  <form id="sound-form" onsubmit={go}>
    <div class="ear">
      <button type="button" class="play" aria-label={playing ? "Arrêter l'écoute" : "Écouter"} onclick={listen}>{#if playing}<Pause size={18} />{:else}<Play size={18} />{/if}</button>
      <div class="wave">
        <Waveform peaks={source.peaks} bars={60} />
        {#if long}<span class="keep" style:left="{(start / source.durationMs) * 100}%" style:width="{(kept / source.durationMs) * 100}%"></span>{/if}
      </div>
      <span class="len tabular">{sec(kept)}</span>
    </div>
    {#if long}
      <div class="f">
        <span class="label">Début du passage</span>
        <Slider label="Début du passage" bind:value={start} max={Math.floor(source.durationMs - MAX_SOUND_MS)} step={50} format={sec} oninput={stop} />
        <p class="hint">Ce son dure {sec(source.durationMs)} : 5 secondes sont gardées à partir d'ici.</p>
      </div>
    {/if}
    <div class="two">
      <div class="grow"><TextInput label="Nom du son" bind:value={name} maxlength={32} data-autofocus /></div>
      <div class="f">
        <span class="label">Emoji</span>
        <div class="em">
          <button type="button" class="pick" bind:this={anchor} aria-label={emoji ? `Emoji choisi : ${emoji}. Changer` : "Choisir un emoji"} aria-expanded={picking} onclick={() => (picking = !picking)}>{#if emoji}<span class="emoji">{emoji}</span>{:else}<SmilePlus size={20} />{/if}</button>
          {#if emoji}<button type="button" class="x" aria-label="Retirer l'emoji" onclick={() => (emoji = null)}><X size={16} /></button>{/if}
        </div>
      </div>
    </div>
    <div class="f">
      <span class="label">Volume</span>
      <Slider label="Volume du son" bind:value={volume} max={100} step={1} format={(v) => `${v} %`} oninput={stop} />
    </div>
  </form>
  {#snippet footer()}
    <Button variant="secondary" onclick={onclose}>Annuler</Button>
    <Button type="submit" form="sound-form" loading={busy} disabled={!name.trim()}>Ajouter</Button>
  {/snippet}
</Modal>

{#if picking}
  <Popout {anchor} side="right" align="center" label="Choisir un emoji" onclose={() => (picking = false)}>
    <EmojiPicker
      onpick={(e) => {
        // Un son est lu par tous, même sans l'emoji du serveur : Unicode seulement.
        if (!e.unicode) return ui.toast("info", "Choisis un emoji standard pour un son.");
        emoji = e.unicode;
        picking = false;
      }}
    />
  </Popout>
{/if}

<style>
  form {
    display: flex;
    flex-direction: column;
    gap: 24px;
  }
  .ear {
    display: flex;
    align-items: center;
    gap: 12px;
  }
  .play {
    flex: none;
    width: 36px;
    height: 36px;
    display: flex;
    align-items: center;
    justify-content: center;
    border-radius: 50%;
    background: var(--accent);
    color: var(--white);
  }
  .play:hover {
    background: var(--accent-hover);
  }
  .wave {
    position: relative;
    flex: 1;
    min-width: 0;
    display: flex;
    height: 40px;
    align-items: center;
  }
  .keep {
    position: absolute;
    top: 0;
    bottom: 0;
    border-radius: var(--r-4);
    border: 2px solid var(--accent);
    background: var(--accent-soft);
    pointer-events: none;
  }
  .len {
    flex: none;
    font-size: var(--fs-14);
    color: var(--text-muted);
  }
  .f {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .label {
    font-size: var(--fs-14);
    font-weight: 500;
    color: var(--text-normal);
  }
  .hint {
    font-size: var(--fs-12);
    color: var(--text-muted);
  }
  .two {
    display: flex;
    gap: 16px;
  }
  .grow {
    flex: 1;
    min-width: 0;
  }
  .em {
    display: flex;
    align-items: center;
    gap: 4px;
  }
  .pick {
    width: 44px;
    height: 44px;
    display: flex;
    align-items: center;
    justify-content: center;
    border-radius: var(--r-8);
    border: 1px solid var(--line-field);
    color: var(--interactive-normal);
  }
  .pick:hover {
    color: var(--interactive-hover);
    background: var(--bg-nav-hover);
  }
  .emoji {
    font-size: 22px;
    line-height: 1;
  }
  .x {
    display: flex;
    color: var(--interactive-normal);
    border-radius: 50%;
  }
  .x:hover {
    color: var(--interactive-hover);
  }
</style>
