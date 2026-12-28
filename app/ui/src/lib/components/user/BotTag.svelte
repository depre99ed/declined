<!-- « Bot », à côté du nom, partout. -->
<script lang="ts">
  import type { Id } from "../../api/types";
  import { core } from "../../state/core.svelte";
  import { bots } from "../../state/bots.svelte";
  import Tag from "./Tag.svelte";
  let { userId, serverId = null }: { userId: Id; serverId?: Id | null } = $props();
  const bot = $derived(bots.all(serverId).find((b) => b.userId === userId));
</script>

{#if bot || (!serverId && bots.isBot(userId))}
  <Tag label="Bot" tip={bot ? `Programme ajouté par ${core.displayName(bot.ownerId, serverId)}. Il ne reçoit que ce qui lui est adressé${bot.readingIds.length ? ", sauf dans les salons qui l'indiquent" : ""}.` : "Un programme, pas une personne"} />
{/if}
