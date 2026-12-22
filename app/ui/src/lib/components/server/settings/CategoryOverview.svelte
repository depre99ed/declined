<script lang="ts">
  import type { Category } from "../../../api/types";
  import { core, errorText } from "../../../state/core.svelte";
  import { ui } from "../../../state/ui.svelte";
  import { Draft, getGuard } from "../../../state/draft.svelte";
  import TextInput from "../../ui/TextInput.svelte";
  import PageHead from "./PageHead.svelte";
  let { category }: { category: Category } = $props();
  const draft = new Draft(() => ({ name: category.name }));
  const error = $derived(draft.value.name.trim() ? null : "La catégorie doit avoir un nom.");
  async function save() {
    draft.saving = true;
    try {
      await core.backend.updateCategory({ categoryId: category.id, name: draft.value.name.trim() });
      draft.reset();
    } catch (e) {
      ui.toast("error", errorText(e));
    } finally {
      draft.saving = false;
    }
  }
  getGuard().use(draft, save, () => error);
</script>

<PageHead title="Vue d'ensemble" />
<TextInput label="Nom de la catégorie" bind:value={draft.value.name} maxlength={100} {error} />
