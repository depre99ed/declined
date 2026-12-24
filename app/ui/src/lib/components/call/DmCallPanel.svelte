<!-- Appel d'un MP ou d'un groupe, au-dessus de la conversation : la scène si j'y suis, sinon une invitation à rejoindre. -->
<script lang="ts">
  import { styleOf } from "../../decor/style.svelte";
  import type { DmChannel } from "../../api/types";
  import { core } from "../../state/core.svelte";
  import { call } from "../../call/call.svelte";
  import Avatar from "../ui/Avatar.svelte";
  import Button from "../ui/Button.svelte";
  import CallStage from "./CallStage.svelte";

  let { dm }: { dm: DmChannel } = $props();
  const inside = $derived(call.isIn(dm.id));
  const others = $derived((core.voice[dm.id] ?? []).filter((s) => !core.isMe(s.userId)));
  const tall = $derived(call.hasVideo || !!call.camera || !!core.call?.film?.joined);
</script>

{#if inside}
  <section class="panel" class:tall aria-label="Appel en cours"><CallStage embedded /></section>
{:else if others.length}
  <section class="ongoing" aria-label="Appel en cours sans toi">
    <div class="faces">
      {#each others.slice(0, 5) as s (s.userId)}<Avatar src={core.avatarUrl(s.userId)} decor={styleOf(s.userId)} size={32} alt={core.displayName(s.userId)} />{/each}
    </div>
    <p>Appel en cours</p>
    <Button variant="success" size="sm" loading={call.joining === dm.id} onclick={() => call.joinDm(dm.id)}>Rejoindre l'appel</Button>
  </section>
{/if}

<style>
  .panel {
    flex: none;
    display: flex;
    flex-direction: column;
    height: 252px;
    border-bottom: 1px solid var(--line);
    animation: fade var(--t-mid) var(--ease);
  }
  .tall {
    height: 55%;
    min-height: 300px;
  }
  .ongoing {
    flex: none;
    display: flex;
    align-items: center;
    gap: 12px;
    height: 56px;
    padding: 0 16px;
    border-bottom: 1px solid var(--line);
    animation: fade var(--t-mid) var(--ease);
  }
  .faces {
    display: flex;
    gap: 4px;
  }
  p {
    flex: 1;
    font-size: var(--fs-14);
    color: var(--text-normal);
  }
  @keyframes fade {
    from {
      opacity: 0;
    }
  }
</style>
