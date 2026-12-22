<!-- Affiche le menu contextuel global (un seul à la fois). -->
<script lang="ts">
  import { ui } from "../../state/ui.svelte";
  import Menu from "./Menu.svelte";

  // Menu refermé : le clavier revient là où il était.
  $effect.pre(() => {
    if (!ui.contextMenu) return;
    const before = document.activeElement as HTMLElement | null;
    return () => queueMicrotask(() => document.activeElement === document.body && before?.isConnected && before.focus({ preventScroll: true }));
  });

  $effect(() => {
    if (!ui.contextMenu) return;
    const down = (e: MouseEvent) => {
      if (!(e.target as Element).closest?.("[data-menu-layer],[data-menu-trigger]")) ui.closeContextMenu();
    };
    const close = () => ui.closeContextMenu();
    window.addEventListener("mousedown", down, true);
    window.addEventListener("resize", close);
    window.addEventListener("blur", close);
    return () => {
      window.removeEventListener("mousedown", down, true);
      window.removeEventListener("resize", close);
      window.removeEventListener("blur", close);
    };
  });
</script>

{#if ui.contextMenu}
  {#key ui.contextMenu}
    <div data-menu-layer>
      <Menu items={ui.contextMenu.items} label={ui.contextMenu.label} x={ui.contextMenu.x} y={ui.contextMenu.y} onclose={() => ui.closeContextMenu()} />
    </div>
  {/key}
{/if}
