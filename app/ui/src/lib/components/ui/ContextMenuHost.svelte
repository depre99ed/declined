<!-- Affiche le menu contextuel global (un seul à la fois). -->
<script lang="ts">
  import { ui } from "../../state/ui.svelte";
  import Menu from "./Menu.svelte";
  import MenuSheet from "../mobile/MenuSheet.svelte";
  import { vp } from "../../state/viewport.svelte";

  // Menu refermé : le clavier revient là où il était.
  $effect.pre(() => {
    if (!ui.contextMenu) return;
    const before = document.activeElement as HTMLElement | null;
    return () => queueMicrotask(() => document.activeElement === document.body && before?.isConnected && before.focus({ preventScroll: true }));
  });

  // Un deuxième clic sur le bouton qui a ouvert le menu le referme, sans le rouvrir : l'appui ferme, et le clic
  // qui suit est retenu. Vaut pour tous les boutons, sans rien leur demander.
  let pressed: Element | null = null;
  let opener: Element | null = null;
  let held: Element | null = null;
  $effect(() => {
    if (ui.contextMenu) opener = pressed;
  });
  $effect(() => {
    const down = (e: MouseEvent) => {
      if (vp.mobile) return; // la feuille a son voile
      const t = e.target as Element;
      if (t.closest?.("[data-menu-layer]")) return;
      const button = e.button === 0 ? (t.closest?.("button,[role=button]") ?? null) : null;
      held = ui.contextMenu && button && button === opener ? button : null;
      pressed = button;
      if (ui.contextMenu) ui.closeContextMenu();
    };
    const click = (e: MouseEvent) => {
      const h = held;
      held = null;
      if (!h?.contains(e.target as Node)) return;
      e.stopPropagation();
      e.preventDefault();
    };
    window.addEventListener("mousedown", down, true);
    window.addEventListener("click", click, true);
    return () => {
      window.removeEventListener("mousedown", down, true);
      window.removeEventListener("click", click, true);
    };
  });

  $effect(() => {
    if (!ui.contextMenu || vp.mobile) return; // téléphone : le clavier qui se replie change la taille
    const close = () => ui.closeContextMenu();
    window.addEventListener("resize", close);
    window.addEventListener("blur", close);
    return () => {
      window.removeEventListener("resize", close);
      window.removeEventListener("blur", close);
    };
  });
</script>

{#if ui.contextMenu}
  {#key ui.contextMenu}
    <div data-menu-layer>
      {#if vp.mobile}
        <MenuSheet items={ui.contextMenu.items} label={ui.contextMenu.label} head={ui.contextMenu.head} onclose={() => ui.closeContextMenu()} />
      {:else}
      <Menu items={ui.contextMenu.items} label={ui.contextMenu.label} x={ui.contextMenu.x} y={ui.contextMenu.y} onclose={() => ui.closeContextMenu()} />
      {/if}
    </div>
  {/key}
{/if}
