<!-- Pastille de statut seule (menus, listes). -->
<script lang="ts">
  import type { Status } from "../../api/types";
  import StatusShape from "./StatusShape.svelte";
  let { status, size = 10 }: { status: Status; size?: number } = $props();
</script>

<svg width={size} height={size} viewBox="0 0 {size} {size}" aria-hidden="true" class="dot">
  <StatusShape {status} d={size} />
</svg>

<style>
  .dot {
    flex: none;
  }
</style>
