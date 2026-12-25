<!-- Paramètres › Mes autocollants. -->
<script lang="ts">
  import { words } from "../../util/words";
  import MyStickers from "./MyStickers.svelte";
  import Section from "./Section.svelte";
</script>

<Section id="autocollants" title="Mes autocollants" text="Ils restent sur {words.yours} et dans ton fichier de secours ; les autres n'en reçoivent un que quand tu l'envoies. Une identité séparée n'y a pas accès.">
  <MyStickers />
</Section>
