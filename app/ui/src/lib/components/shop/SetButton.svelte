<!-- Porter l'ensemble d'une collection en un clic ; juste après, le même bouton remet les décorations d'avant. -->
<script lang="ts" module>
  import type { StyleField } from "../../decor/style.svelte";
  /** Ce que je portais avant le dernier ensemble essayé (gardé tant que l'appli est ouverte). */
  const last = $state<{ before: { user: string; id: string; style: Record<StyleField, string | null> } | null }>({ before: null });
</script>

<script lang="ts">
  import { core } from "../../state/core.svelte";
  import { ui } from "../../state/ui.svelte";
  import { FIELD, isSetWorn, resolve, setOf, wearAll } from "../../decor/style.svelte";
  import { KINDS } from "../../decor/catalog";
  import type { Collection } from "../../decor/types";
  import Button from "../ui/Button.svelte";

  let { collection: c, primary = false }: { collection: Collection; primary?: boolean } = $props();
  let busy = $state(false);
  const on = $derived(isSetWorn(c));
  const undo = $derived(on && last.before?.id === c.id && last.before.user === core.me?.userId ? last.before.style : null);

  async function click() {
    if (busy) return;
    busy = true;
    const fields = Object.keys(setOf(c)) as StyleField[];
    if (on) {
      const back = undo;
      const next = back ? $state.snapshot(back) : (Object.fromEntries(fields.map((f) => [f, null])) as Record<StyleField, null>);
      if (await wearAll(next)) ui.toast("success", back ? "Tes décorations d'avant sont remises." : `Ensemble « ${c.name} » retiré.`);
    } else {
      // Une décoration qui n'existe plus n'est pas remise.
      const me = core.me!.style;
      const old = Object.fromEntries(KINDS.map((k) => [FIELD[k.kind], resolve(me[FIELD[k.kind]], k.kind, me.custom) ? me[FIELD[k.kind]]! : null])) as Record<StyleField, string | null>;
      if (await wearAll(setOf(c))) {
        last.before = Object.values(old).some(Boolean) ? { user: core.me!.userId, id: c.id, style: old } : null;
        ui.toast("success", `Tu portes l'ensemble « ${c.name} ».`);
      }
    }
    busy = false;
  }
</script>

<Button size="sm" variant={primary && !on ? "primary" : "secondary"} aria-busy={busy} onclick={click}>
  {on ? (undo ? "Remettre comme avant" : "Retirer l'ensemble") : "Porter tout l'ensemble"}<span class="sr-only"> ({c.name})</span>
</Button>
