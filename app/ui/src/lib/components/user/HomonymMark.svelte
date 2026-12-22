<!-- Repère discret : deux personnes que je connais ont le même nom de compte (distinct des badges de sécurité). -->
<script lang="ts">
  import { tooltip } from "../../actions/tooltip";
  import { Users } from "../../icons";
  let { user, size = 16 }: { user: { username: string; tag: string; homonym: boolean } | null | undefined; size?: number } = $props();
</script>

{#if user?.homonym}
  <span class="hm" role="img" tabindex="0" aria-label="Même nom qu'une autre personne" use:tooltip={{ text: `Une autre personne que tu connais s'appelle ${user.username}. Ici, c'est le code #${user.tag}.`, side: "bottom" }}><Users {size} /></span>
{/if}

<style>
  .hm {
    display: inline-flex;
    flex: none;
    margin-left: 4px;
    vertical-align: middle;
    color: var(--interactive-normal);
    border-radius: var(--r-4);
    cursor: help;
  }
</style>
