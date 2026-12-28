<!-- Faire écrire son bot par une IA : toute la documentation part dans le presse-papiers, avec l'idée de la personne. -->
<script lang="ts">
  import { core } from "../../state/core.svelte";
  import { ui } from "../../state/ui.svelte";
  import { copyText } from "../../util/clipboard";
  import { botPrompt, type BotLanguage } from "../../util/botPrompt";
  import Button from "../ui/Button.svelte";
  import Modal from "../ui/Modal.svelte";
  import Notice from "../ui/Notice.svelte";
  import Radio from "../ui/Radio.svelte";
  import TextArea from "../ui/TextArea.svelte";
  let { onclose }: { onclose: () => void } = $props();
  const GUIDE = "https://github.com/depre99ed/declined/blob/main/docs/BOTS.md";
  let idea = $state("");
  let language = $state<BotLanguage>("js");
  const copy = async () => (await copyText(await botPrompt(idea, language))) && ui.toast("success", "Prompt copié. Colle-le dans ton IA.");
</script>

<Modal title="Écrire un bot avec une IA" subtitle="Le prompt contient toute la documentation : l'IA n'a besoin de rien d'autre." size="cc" {onclose}>
  <div class="b">
    <TextArea bind:value={idea} label="Ce que ton bot doit faire" rows={5} maxlength={4000} placeholder="Une commande /anniversaire pour enregistrer sa date, et un message le matin du jour J dans #général." />
    <div class="l" role="radiogroup" aria-label="Langage">
      <Radio bind:group={language} name="bot-language" value="js">JavaScript (Node 18 ou plus)</Radio>
      <Radio bind:group={language} name="bot-language" value="py">Python (3.9 ou plus)</Radio>
    </div>
    <Notice>Relis le programme avant de le lancer : il agira en ton nom. Ne donne à l'IA ni le dossier du bot, ni la ligne d'ajout.</Notice>
  </div>
  {#snippet footer()}
    <Button variant="secondary" onclick={() => core.backend.openExternal({ url: GUIDE })}>Lire le guide</Button>
    <Button onclick={copy}>Copier le prompt</Button>
  {/snippet}
</Modal>

<style>
  .b {
    display: flex;
    flex-direction: column;
    gap: 20px;
  }
  .l {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
</style>
