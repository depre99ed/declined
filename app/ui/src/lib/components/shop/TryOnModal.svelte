<!-- Essayage : la décoration sur mon profil, dans une conversation et dans la liste des membres. Porter / Retirer. -->
<script lang="ts">
  import { avatarOf } from "../../util/avatar";
  import type { DecorationKind, ProfileStyle } from "../../api/types";
  import { core } from "../../state/core.svelte";
  import { ui } from "../../state/ui.svelte";
  import { FIELD, isWorn, wear } from "../../decor/style.svelte";
  import { kindLabel } from "../../decor/catalog";
  import Nameplate from "../../decor/Nameplate.svelte";
  import StyledName from "../../decor/StyledName.svelte";
  import Avatar from "../ui/Avatar.svelte";
  import Button from "../ui/Button.svelte";
  import Modal from "../ui/Modal.svelte";
  import ProfileCard from "./ProfileCard.svelte";

  let { value, kind, name, about, onclose }: { value: string; kind: DecorationKind; name: string; about?: string; onclose: () => void } = $props();
  const me = $derived(core.me!);
  const on = $derived(isWorn(value, kind));
  const style = $derived<ProfileStyle>({ ...me.style, [FIELD[kind]]: value, ...(kind === "name_style" ? { nameLook: undefined } : {}) });
  let busy = $state(false);

  async function toggle() {
    busy = true;
    const was = on;
    if (await wear(kind, was ? null : value)) {
      ui.toast("success", was ? `« ${name} » retiré de ton profil.` : `Tu portes « ${name} ».`);
      onclose();
    }
    busy = false;
  }
  const lines = [
    { at: "21:04", text: "Quelqu'un pour une partie ce soir ?" },
    { at: "21:06", text: "Je lance le vocal dans dix minutes." },
  ];
</script>

<Modal size="lg" title={name} subtitle={about ? `${kindLabel(kind)} · ${about}` : kindLabel(kind)} {onclose}>
  <div class="try">
    <ProfileCard {style} />
    <div class="ctx">
      <h3>Dans une conversation</h3>
      <div class="chat">
        {#each lines as l (l.at)}
          <div class="line">
            <Avatar src={avatarOf(me)} decor={style} play="always" size={40} alt="" />
            <div class="t">
              <div class="h"><span class="n ellipsis"><StyledName name={me.displayName} decor={style} play="always" /></span><time>{l.at}</time></div>
              <p>{l.text}</p>
            </div>
          </div>
        {/each}
      </div>
      <h3>Dans la liste des membres</h3>
      {#each [true, false] as mine (mine)}
        <div class="row" class:dim={!mine}>
          {#if mine}
            <Nameplate decor={style} play="always" />
            <Avatar src={avatarOf(me)} decor={style} play="always" size={32} status={core.status(me.userId)} alt="" />
            <span class="n ellipsis"><StyledName name={me.displayName} decor={style} play="always" /></span>
          {:else}
            <span class="ph"></span><span class="bar"></span>
          {/if}
        </div>
      {/each}
    </div>
  </div>
  {#snippet footer()}
    <Button variant="secondary" onclick={onclose}>Fermer</Button>
    <Button variant={on ? "secondary" : "primary"} loading={busy} onclick={toggle}>{on ? "Retirer" : "Porter"}</Button>
  {/snippet}
</Modal>

<style>
  .try {
    display: flex;
    gap: 24px;
  }
  .ctx {
    flex: 1;
    min-width: 0;
  }
  h3 {
    margin-bottom: 8px;
    font-size: var(--fs-12);
    font-weight: 500;
    color: var(--text-muted);
  }
  .chat {
    margin-bottom: 32px;
  }
  .line {
    display: flex;
    gap: 16px;
    padding: 8px 0 8px 8px;
  }
  .t {
    min-width: 0;
  }
  .h {
    display: flex;
    align-items: baseline;
    gap: 8px;
  }
  .n {
    min-width: 0;
    font-size: var(--fs-16);
    font-weight: 500;
    line-height: calc(22px * var(--font-scale));
    color: var(--text-strong);
  }
  time {
    font-size: var(--fs-12);
    color: var(--text-faint);
  }
  p {
    font-size: var(--fs-16);
    line-height: calc(22px * var(--font-scale));
    color: var(--text-message);
  }
  .row {
    position: relative;
    isolation: isolate;
    display: flex;
    align-items: center;
    gap: 12px;
    width: 248px;
    height: 42px;
    margin-bottom: 4px;
    padding: 0 8px;
    border-radius: var(--r-8);
  }
  .ph {
    width: 32px;
    height: 32px;
    border-radius: 50%;
    background: var(--bg-hover);
  }
  .bar {
    width: 96px;
    height: 12px;
    border-radius: var(--r-4);
    background: var(--bg-hover);
  }
</style>
