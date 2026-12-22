<!-- Petite horloge à côté du nom d'un membre exclu, pour ceux qui peuvent exclure. -->
<script lang="ts">
  import type { Id } from "../../api/types";
  import { core } from "../../state/core.svelte";
  import { tooltip } from "../../actions/tooltip";
  import { untilLabel } from "../../util/format";
  import { Clock } from "../../icons";
  let { serverId, userId, size = 14 }: { serverId: Id | null | undefined; userId: Id; size?: number } = $props();
  const until = $derived(serverId && core.can(serverId, "MODERATE_MEMBERS") ? core.timeoutUntil(serverId, userId) : null);
  const text = $derived(until ? `Exclusion temporaire ${untilLabel(until, core.now)}` : "");
</script>

{#if until}<span class="m" role="img" aria-label={text} use:tooltip={text}><Clock {size} /></span>{/if}

<style>
  .m {
    display: inline-flex;
    flex: none;
    color: var(--danger-text);
  }
</style>
