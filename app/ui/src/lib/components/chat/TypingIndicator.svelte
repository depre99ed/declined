<!-- « X est en train d'écrire… » avec points animés + mode lent, sous la zone de saisie. -->
<script lang="ts">
  import { core } from "../../state/core.svelte";
  import { tooltip } from "../../actions/tooltip";
  import { Timer } from "../../icons";
  let { channelId, serverId = null, slowmode = 0, cooldown = 0 }: { channelId: string; serverId?: string | null; slowmode?: number; cooldown?: number } = $props();
  const ids = $derived(core.typingUsers(channelId));
  const names = $derived(ids.map((id) => core.displayName(id, serverId)));
  const text = $derived(
    names.length === 0
      ? ""
      : names.length === 1
        ? `${names[0]} est en train d'écrire…`
        : names.length === 2
          ? `${names[0]} et ${names[1]} sont en train d'écrire…`
          : names.length === 3
            ? `${names[0]}, ${names[1]} et ${names[2]} sont en train d'écrire…`
            : "Plusieurs personnes sont en train d'écrire…",
  );
</script>

<div class="typing" aria-live="polite">
  {#if names.length}
    <span class="dots" aria-hidden="true"><i></i><i></i><i></i></span>
    <span class="t">{text}</span>
  {/if}
  {#if slowmode > 0}
    <span class="slow" use:tooltip={`Mode lent activé : un message toutes les ${slowmode} secondes.`}>
      <Timer size={14} />
      {cooldown > 0 ? `${cooldown} s` : "Mode lent activé"}
    </span>
  {/if}
</div>

<style>
  .typing {
    position: absolute;
    left: 16px;
    right: 16px;
    bottom: 1px;
    height: 24px;
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: var(--fs-14);
    color: var(--text-normal);
    pointer-events: none;
  }
  .t {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .dots {
    display: inline-flex;
    gap: 3px;
    padding: 0 2px;
  }
  .dots i {
    width: 5px;
    height: 5px;
    border-radius: 50%;
    background: var(--interactive-hover);
    animation: bounce 1.2s infinite ease-in-out;
  }
  .dots i:nth-child(2) {
    animation-delay: 0.15s;
  }
  .dots i:nth-child(3) {
    animation-delay: 0.3s;
  }
  .slow {
    margin-left: auto;
    display: inline-flex;
    align-items: center;
    gap: 4px;
    color: var(--text-muted);
    font-size: var(--fs-12);
    pointer-events: auto;
  }
  @keyframes bounce {
    0%,
    80%,
    100% {
      opacity: 0.35;
      transform: translateY(0);
    }
    40% {
      opacity: 1;
      transform: translateY(-2px);
    }
  }
</style>
