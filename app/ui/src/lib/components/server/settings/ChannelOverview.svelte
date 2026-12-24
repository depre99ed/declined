<script lang="ts">
  import type { Channel } from "../../../api/types";
  import { core, errorText } from "../../../state/core.svelte";
  import { ui } from "../../../state/ui.svelte";
  import { Draft, getGuard } from "../../../state/draft.svelte";
  import { channelName } from "../../../util/channel";
  import { ephemeralLabel, EPHEMERAL_NOTE } from "../../../util/ephemeral";
  import TextInput from "../../ui/TextInput.svelte";
  import TextArea from "../../ui/TextArea.svelte";
  import Select from "../../ui/Select.svelte";
  import Slider from "../../ui/Slider.svelte";
  import EphemeralSelect from "../../ui/EphemeralSelect.svelte";
  import PageHead from "./PageHead.svelte";
  import TagsField from "./TagsField.svelte";

  let { channel }: { channel: Channel } = $props();
  const voice = $derived(channel.kind === "voice");
  const draft = new Draft(() => ({ name: channel.name, topic: channel.topic, slowmodeSeconds: channel.slowmodeSeconds, ephemeralSeconds: channel.ephemeralSeconds, userLimit: channel.userLimit, tags: channel.forumTags.map((t) => ({ id: t.id as number | null, name: t.name })) }));
  const v = $derived(draft.value);
  const nameError = $derived(v.name.trim() ? null : "Le salon doit avoir un nom.");
  const slow = [0, 5, 10, 15, 30, 60, 120, 300, 600, 900, 1800, 3600, 7200, 21600];

  async function save() {
    draft.saving = true;
    try {
      const { tags, ...rest } = $state.snapshot(draft.value);
      await core.backend.updateChannel({ channelId: channel.id, ...rest, name: v.name.trim(), topic: v.topic.trim(), tags: channel.forum ? tags.filter((t) => t.name.trim()) : undefined });
      draft.reset();
    } catch (e) {
      ui.toast("error", errorText(e));
    } finally {
      draft.saving = false;
    }
  }
  getGuard().use(draft, save, () => nameError);
</script>

<PageHead title="Vue d'ensemble" />
<div class="stack">
  <TextInput
    label="Nom du salon"
    bind:value={draft.value.name}
    maxlength={100}
    error={nameError}
    oninput={() => {
      if (!voice) draft.value.name = channelName(draft.value.name);
    }}
  />
  <div class="sep"></div>
  {#if channel.forum}
    <TagsField value={v.tags} onchange={(tags) => (draft.value.tags = tags)} />
    <div class="sep"></div>
  {/if}
  {#if !voice}
    <TextArea label="Sujet du salon" hint="Affiché en haut du salon." bind:value={draft.value.topic} maxlength={1024} rows={3} placeholder="Dis à quoi sert ce salon" />
    <div class="sep"></div>
    <div>
      <div class="l">Mode lent</div>
      <Select label="Mode lent" bind:value={draft.value.slowmodeSeconds} options={slow.map((s) => ({ value: s, label: s ? ephemeralLabel(s) : "Désactivé" }))} />
      <p>Délai entre deux messages d'un même membre. Les membres qui peuvent gérer les messages n'y sont pas soumis.</p>
    </div>
    <div class="sep"></div>
    <div>
      <div class="l">Messages éphémères</div>
      <EphemeralSelect value={v.ephemeralSeconds} onchange={(s) => (draft.value.ephemeralSeconds = s)} />
      <p>Effacés chez tous les membres après ce délai. {EPHEMERAL_NOTE}</p>
    </div>
  {:else}
    <div>
      <div class="l">Limite de personnes</div>
      <Slider label="Limite de personnes" bind:value={draft.value.userLimit} max={20} step={1} format={(n) => (n === 0 ? "Aucune" : String(n))} />
      <p>Au-delà de 6 personnes, la vidéo devient lourde pour une connexion domestique : chaque participant envoie son image à tous les autres.</p>
    </div>
  {/if}
</div>

<style>
  .stack :global(.label),
  .l {
    font-size: var(--fs-16);
    font-weight: 500;
    line-height: calc(20px * var(--font-scale));
  }
  .l {
    margin-bottom: 8px;
  }
  .sep {
    height: 1px;
    margin: 32px 0;
    background: var(--line-input);
  }
  p {
    margin-top: 8px;
    font-size: var(--fs-14);
    line-height: calc(18px * var(--font-scale));
    color: var(--interactive-normal);
  }
</style>
