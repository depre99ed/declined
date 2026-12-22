<!-- Liste déroulante des durées éphémères (réglages, salons) : même choix que le menu de l'en-tête. -->
<script lang="ts">
  import { ui } from "../../state/ui.svelte";
  import { ephemeralLabel, ephemeralMenu } from "../../util/ephemeral";
  import { ChevronDown } from "../../icons";
  let { value, label = "Messages éphémères", onchange, disabled = false, never = "Désactivés" }: { value: number | null; label?: string; onchange: (v: number | null) => void; disabled?: boolean; never?: string } = $props();
  const text = $derived(value ? `Effacés après ${ephemeralLabel(value)}` : never);
  function open(e: MouseEvent) {
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    ui.contextMenu = { x: r.left, y: r.bottom + 4, label, items: ephemeralMenu(value, onchange).map((it, i) => (i ? it : { ...it, label: never })) };
  }
</script>

<button type="button" class="select" aria-haspopup="menu" aria-label="{label} : {text}" {disabled} data-menu-trigger onclick={open}>
  <span class="ellipsis">{text}</span>
  <ChevronDown size={18} />
</button>

<style>
  .select {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    width: 100%;
    height: 40px;
    padding: 0 12px;
    border: 1px solid var(--line-field);
    border-radius: var(--r-8);
    background: var(--bg-input-alt);
    font-size: var(--fs-16);
    font-weight: 500;
    color: var(--text-normal);
  }
  .select:hover {
    border-color: var(--line-input);
  }
  .select:disabled {
    opacity: 0.5;
  }
</style>
