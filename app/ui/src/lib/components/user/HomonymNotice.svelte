<!-- Deux personnes que je connais portent le même nom de compte : avertissement neutre, comparer le code. -->
<script lang="ts">
  import { core } from "../../state/core.svelte";
  import Notice from "../ui/Notice.svelte";
  let { user }: { user: { userId: string; username: string; tag: string; homonym: boolean } | null | undefined } = $props();
  const twin = $derived(user?.homonym ? (core.me?.username === user.username ? { you: true, tag: core.me.tag } : Object.values(core.users).find((u) => u.userId !== user.userId && u.username === user.username)) : undefined);
</script>

{#if user?.homonym}
  <Notice>
    Une autre personne que tu connais porte ce nom. Compare le code <code>#{user.tag}</code>{#if twin && "you" in twin}{" "}: le tien est <code>#{twin.tag}</code>{:else if twin}{" "}: l'autre {twin.username} a le code <code>#{twin.tag}</code>{/if}.
  </Notice>
{/if}

<style>
  code {
    font-family: var(--font-code);
    font-weight: 600;
  }
</style>
