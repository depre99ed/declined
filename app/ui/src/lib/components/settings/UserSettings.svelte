<!-- Paramètres utilisateur : grande fenêtre sur PC, pages pleines sur téléphone. -->
<script lang="ts">
  import { vp } from "../../state/viewport.svelte";
  import MobileSettings from "../mobile/MobileSettings.svelte";
  import DesktopSettings from "./DesktopSettings.svelte";
  import type { PageId } from "./pages";
  let { page, section, onclose }: { page?: PageId; section?: string; onclose: () => void } = $props();
</script>

{#if vp.mobile}<MobileSettings {page} {section} {onclose} />{:else}<DesktopSettings {page} {section} {onclose} />{/if}
