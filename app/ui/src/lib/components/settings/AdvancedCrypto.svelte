<!-- Ce que l'appli utilise vraiment (docs/THREAT-MODEL.md), et qui voit quoi. -->
<script lang="ts">
  import { words } from "../../util/words";
  import { core } from "../../state/core.svelte";
  import { ui } from "../../state/ui.svelte";
  import { copyText } from "../../util/clipboard";
  import Button from "../ui/Button.svelte";
  const list = $derived<[string, string][]>([
    ["Échange de clés", "X25519 et ML-KEM-1024 ensemble : il faut casser les deux"],
    ["Signatures", "Ed25519 et ML-DSA-87, exigées ensemble"],
    ["Contenu", "XChaCha20-Poly1305, une clé par message"],
    ["Renouvellement", "Les clés avancent à chaque message et changent à chaque réponse"],
    ["Mots de vérification", "SHA3 et Argon2id"],
    [`Coffre de ${words.here}`, core.security?.vaultParams ?? "Argon2id"],
  ]);
  const SEES: [string, string][] = [
    ["Ton fournisseur d'accès", "Que tu es connecté, à quelles adresses et combien d'octets. Jamais le contenu."],
    ["Ton relais", "Ton adresse IP, tes heures de connexion et la taille des envois. Avec Tor, pas ton adresse."],
    ["Tes amis, et les membres de tes serveurs et groupes", "Ce que tu leur envoies, et ton adresse IP en liaison directe, même avec Tor seul."],
    ["GitHub", "Ton adresse IP quand l'appli cherche une mise à jour, sauf avec Tor."],
  ];
</script>

<dl>
  {#each list as [k, v] (k)}<dt>{k}</dt><dd>{v}</dd>{/each}
  <dt>Ton empreinte</dt><dd class="mono selectable">{core.security?.fingerprint}</dd>
</dl>
<h3>Qui voit quoi</h3>
<dl>{#each SEES as [k, v] (k)}<dt>{k}</dt><dd>{v}</dd>{/each}</dl>
<div class="b">
  <Button variant="secondary" onclick={() => copyText(core.security?.fingerprint ?? "")}>Copier mon empreinte</Button>
  <Button variant="secondary" onclick={() => (ui.pendingLink = "https://github.com/depre99ed/declined/blob/main/docs/THREAT-MODEL.md")}>Limites connues</Button>
</div>

<style>
  dl {
    display: grid;
    grid-template-columns: 200px minmax(0, 1fr);
    gap: 8px 16px;
    margin: 0 0 24px;
    font-size: var(--fs-14);
    line-height: calc(20px * var(--font-scale));
  }
  dt {
    color: var(--interactive-normal);
  }
  dd {
    margin: 0;
    overflow-wrap: anywhere;
  }
  h3 {
    margin-bottom: 12px;
    font-size: var(--fs-16);
    font-weight: 500;
  }
  .mono {
    font-family: var(--font-mono, monospace);
    font-size: var(--fs-12);
  }
  .b {
    display: flex;
    gap: 8px;
  }
</style>
