<!-- Modifier une catégorie : nom et suppression. -->
<script lang="ts">
  import { core } from "../../../state/core.svelte";
  import { ui } from "../../../state/ui.svelte";
  import { Info, Trash2 } from "../../../icons";
  import { vp } from "../../../state/viewport.svelte";
  import FullSettings from "../../ui/FullSettings.svelte";
  import ConfirmModal from "../../ui/ConfirmModal.svelte";
  import CategoryOverview from "./CategoryOverview.svelte";
  let { serverId, categoryId, onclose }: { serverId: string; categoryId: string; onclose: () => void } = $props();
  const category = $derived(core.server(serverId)?.categories.find((k) => k.id === categoryId));
  let page = $state<"overview">("overview");
  $effect(() => {
    if (!category) onclose();
  });
  const remove = () =>
    void ui.openModal(ConfirmModal, {
      title: "Supprimer la catégorie",
      text: `Supprimer « ${category?.name} » ? Les salons qu'elle contient sont conservés, sans catégorie.`,
      confirm: "Supprimer",
      danger: true,
      onconfirm: () => core.backend.deleteCategory({ categoryId }),
    });
</script>

{#if category}
  <FullSettings
    label={vp.mobile ? "Paramètres de la catégorie" : `Paramètres de la catégorie ${category.name}`}
    groups={[{ title: vp.mobile ? undefined : category.name, items: [{ id: "overview", label: "Vue d'ensemble", icon: Info }] }, { items: [{ label: "Supprimer la catégorie", icon: Trash2, danger: true, action: remove }] }]}
    bind:page
    root="overview"
    {onclose}
  >
    <CategoryOverview {category} />
  </FullSettings>
{/if}
