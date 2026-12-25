<!-- Ajouter un appareil : mot de passe, QR code, trois mots à comparer, envoi. Fermer annule. -->
<script lang="ts">
  import { core, errorText } from "../../state/core.svelte";
  import { ui } from "../../state/ui.svelte";
  import { copyText } from "../../util/clipboard";
  import type { LinkCode } from "../../api/types";
  import Modal from "../ui/Modal.svelte";
  import Button from "../ui/Button.svelte";
  import Notice from "../ui/Notice.svelte";
  import PasswordInput from "../ui/PasswordInput.svelte";
  import LinkWords from "./LinkWords.svelte";

  let { onclose }: { onclose: () => void } = $props();
  let password = $state("");
  let code = $state<LinkCode | null>(null);
  let error = $state<string | undefined>();
  let busy = $state(false);

  // Avant le premier code, un ajout terminé plus tôt ne doit pas s'afficher ici.
  const link = $derived(code ? core.link : null);
  const phase = $derived(link?.phase ?? "password");
  const left = $derived(code ? Math.min(120, Math.max(0, Math.ceil((code.expiresAt - core.now) / 1000))) : 0);

  // Une seule forme pour tous les modules : net à toute taille, sans image.
  const path = $derived.by(() => {
    if (!code) return "";
    let d = "";
    for (let i = 0; i < code.modules.length; i++) if (code.modules[i] === "1") d += `M${(i % code.size) + 4} ${Math.floor(i / code.size) + 4}h1v1h-1z`;
    return d;
  });

  async function start(e?: SubmitEvent) {
    e?.preventDefault();
    error = undefined;
    busy = true;
    try {
      code = await core.backend.startDeviceLink({ password });
      core.link = await core.backend.getDeviceLink();
    } catch (err) {
      error = (err instanceof Error ? err.message : String(err)) === "wrong_password" ? "Mot de passe incorrect" : errorText(err);
      code = null;
    } finally {
      busy = false;
    }
  }

  async function decide(accept: boolean) {
    busy = true;
    try {
      await core.backend.confirmDeviceLink({ accept });
      if (!accept) again();
    } catch (err) {
      ui.toast("error", errorText(err));
    } finally {
      busy = false;
    }
  }

  function again() {
    void core.backend.cancelDeviceLink();
    code = null;
    core.link = null;
  }

  function close() {
    // L'envoi en cours ne s'interrompt pas par une touche malheureuse.
    if (phase === "sending") return;
    if (code) again();
    onclose();
  }
</script>

<Modal title="Ajouter un appareil" size={phase === "password" ? "sm" : "md"} onclose={close} dismissable={phase !== "sending"}>
  {#if phase === "password"}
    <form id="add-device" onsubmit={start}>
      <p>Installe Declined sur l'autre appareil, ouvre-le et choisis « J'utilise déjà Declined sur un autre appareil ». Garde les deux près de toi.</p>
      <PasswordInput label="Ton mot de passe" bind:value={password} {error} autocomplete="current-password" autofocus disabled={busy} />
    </form>
  {:else if phase === "waiting" && code}
    <div class="two">
      <svg viewBox="0 0 {code.size + 8} {code.size + 8}" role="img" aria-label="QR code à lire avec l'autre appareil" shape-rendering="crispEdges"><path d={path} /></svg>
      <div class="side">
        <p>Lis ce code avec l'autre appareil. Il ne sert qu'une fois.</p>
        <p class="time" role="timer">{left > 0 ? `Encore ${Math.floor(left / 60)}:${String(left % 60).padStart(2, "0")}` : "Le code a expiré"}</p>
        <Button
          variant="secondary"
          onclick={async () => {
            await copyText(code!.code);
            ui.toast("success", "Code copié.");
          }}>Copier le code</Button
        >
        <p class="small">Sans caméra, colle-le sur l'autre appareil. Ne l'envoie à personne : celui qui l'a peut demander à rejoindre ton compte.</p>
      </div>
    </div>
  {:else if phase === "confirm" && link}
    <div class="col">
      <p>« {link.name} » demande à rejoindre ton compte. Regarde son écran : montre-t-il ces trois mots ?</p>
      <LinkWords words={link.words} />
      <Notice tone="warning">Si l'autre écran ne montre aucun mot, ou d'autres mots, refuse : quelqu'un d'autre a lu ton code. L'accepter lui donnerait tout ton compte.</Notice>
    </div>
  {:else if phase === "sending" && link}
    <div class="col">
      <p>Ton compte et tes messages des 30 derniers jours sont envoyés à « {link.name} », chiffrés. Garde les deux applis ouvertes.</p>
      <div class="bar" role="progressbar" aria-valuemin="0" aria-valuemax="100" aria-valuenow={Math.round(link.progress * 100)} aria-label="Envoi"><div style:transform="scaleX({link.progress})"></div></div>
    </div>
  {:else if phase === "done" && link}
    <p>« {link.name} » fait maintenant partie de ton compte. Tes amis verront que tu utilises un nouvel appareil ; les mots de vérification ne changent pas.</p>
  {:else}
    <Notice tone="danger">{link?.error ?? "L'ajout s'est arrêté. Rien n'a été ajouté."}</Notice>
  {/if}
  {#snippet footer()}
    {#if phase === "password"}
      <Button variant="secondary" size="lg" onclick={close}>Annuler</Button>
      <Button type="submit" form="add-device" size="lg" loading={busy} disabled={!password}>Afficher le QR code</Button>
    {:else if phase === "waiting"}
      <Button variant="secondary" size="lg" onclick={close}>Annuler</Button>
    {:else if phase === "confirm"}
      <Button variant="secondary" size="lg" disabled={busy} onclick={() => decide(false)}>Non, refuser</Button>
      <Button size="lg" loading={busy} onclick={() => decide(true)}>Oui, les mêmes mots</Button>
    {:else if phase === "done"}
      <Button size="lg" onclick={close}>Terminé</Button>
    {:else if phase === "failed"}
      <Button variant="secondary" size="lg" onclick={close}>Fermer</Button>
      <Button size="lg" loading={busy} onclick={() => start()}>Nouveau code</Button>
    {/if}
  {/snippet}
</Modal>

<style>
  form,
  .col {
    display: flex;
    flex-direction: column;
    gap: 16px;
  }
  p {
    font-size: var(--fs-14);
    line-height: calc(20px * var(--font-scale));
    color: var(--text-muted);
  }
  .two {
    display: flex;
    flex-wrap: wrap;
    gap: 24px;
  }
  /* Noir sur blanc dans tous les thèmes : un lecteur de QR code en a besoin. */
  svg {
    flex: none;
    width: 272px;
    height: 272px;
    border-radius: var(--r-8);
    background: #fff;
    fill: #000;
  }
  .side {
    flex: 1;
    min-width: 168px;
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 16px;
  }
  .time {
    font-size: var(--fs-16);
    font-weight: 500;
    font-variant-numeric: tabular-nums;
    color: var(--text-normal);
  }
  .small {
    color: var(--interactive-normal);
  }
  .bar {
    height: 8px;
    border-radius: 4px;
    overflow: hidden;
    background: var(--bg-button-secondary);
  }
  .bar div {
    height: 100%;
    background: var(--accent);
    transform-origin: left;
    transition: transform var(--t-mid) var(--ease);
  }
</style>
