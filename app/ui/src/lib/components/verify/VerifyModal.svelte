<!--
  Vérification par mots (différence de Declined, présentée façon Discord) :
  - send     : code d'invitation d'ami → aperçu + mots → « Envoyer la demande d'ami » ;
  - join     : code d'invitation de serveur → aperçu + mots → « Rejoindre le serveur » ;
  - accept   : demande reçue → mots → « Accepter la demande d'ami » ;
  - reverify : clé changée, ou personne jamais vérifiée → mots → « Confirmer » ; déjà vérifiée → simple relecture.
  La case de confirmation est obligatoire avant l'action.
-->
<script lang="ts">
  import { vp } from "../../state/viewport.svelte";
  import { untrack } from "svelte";
  import { avatarOf } from "../../util/avatar";
  import UserTag from "../user/UserTag.svelte";
  import HomonymNotice from "../user/HomonymNotice.svelte";
  import { core, errorText } from "../../state/core.svelte";
  import { nav } from "../../state/nav.svelte";
  import { ui } from "../../state/ui.svelte";
  import type { InvitePreview } from "../../api/types";
  import { TriangleAlert, ShieldCheck, Users, IdCard, Eye } from "../../icons";
  import Modal from "../ui/Modal.svelte";
  import Button from "../ui/Button.svelte";
  import Checkbox from "../ui/Checkbox.svelte";
  import Avatar from "../ui/Avatar.svelte";
  import Spinner from "../ui/Spinner.svelte";
  import EmptyState from "../ui/EmptyState.svelte";
  import WordsGrid from "./WordsGrid.svelte";
  import IdentityFields from "../privacy/IdentityFields.svelte";
  import { IdentityDraft } from "../../privacy/identity.svelte";

  let {
    mode: asked,
    code = "",
    userId = "",
    identity = new IdentityDraft(),
    onclose,
    ondone,
  }: { mode: "send" | "join" | "accept" | "reverify"; code?: string; userId?: string; identity?: IdentityDraft; onclose: () => void; ondone?: () => void } = $props();

  let preview = $state<InvitePreview | null>(null);
  // Le code dit lui-même s'il invite un ami ou sur un serveur, quel que soit l'écran où on l'a collé.
  let kind = $state<"friend" | "server" | null>(null);
  const mode = $derived(kind ? (kind === "server" ? "join" : "send") : asked);
  // Relire les mots d'une personne déjà vérifiée : rien à confirmer, donc ni alerte ni case.
  const reading = $derived(asked === "reverify" && !!core.user(userId)?.verified);
  const changed = $derived(!!core.user(userId)?.keyChanged);
  // Rejoindre relie directement à chaque membre, connu ou non.
  const shows = $derived(!identity.on && !!core.settings && !core.settings.relayCalls);
  const canHide = $derived(!!core.settings?.relays.length && !core.call);
  let hiding = $state(false);
  async function hide() {
    hiding = true;
    try {
      await core.setSettings({ relayCalls: true });
      if (core.settings?.relayCalls) ui.toast("success", "Adresse IP cachée. Messages, appels et fichiers passent maintenant par ton relais, plus lentement.");
    } finally {
      hiding = false;
    }
  }
  let words = $state<string[]>([]);
  let loading = $state(true);
  let error = $state<string | null>(null);
  let confirmed = $state(false);
  let busy = $state(false);
  // Serveur : l'identité se choisit AVANT l'aperçu, qui la montre déjà à la personne qui invite.
  let choosing = $state(false);
  // Le relais de cette personne est caché dans Tor : on propose de l'activer, sans quitter l'invitation.
  let needsTor = $state(false);
  let starting = $state(false);
  async function useTor() {
    starting = true;
    error = null;
    try {
      // Sans déguisement : quelques secondes au lieu de plusieurs minutes. Le mode fantôme garde le sien.
      await core.setSettings({ torEnabled: true, ...(core.settings?.ghostMode ? {} : { hideTor: false }) });
      if (!core.settings?.torEnabled) return;
      for (let n = 0; n < 120 && core.tor.status !== "ready"; n++) await new Promise((r) => setTimeout(r, 500));
      needsTor = false;
      await load();
    } finally {
      starting = false;
    }
  }
  function useIdentity() {
    identity.shown = true;
    if (identity.invalid) return;
    choosing = false;
    void load();
  }

  const person = $derived(
    preview ? { name: preview.inviter.displayName, username: preview.inviter.username, tag: preview.inviter.tag, avatar: avatarOf(preview.inviter) } : { name: core.displayName(userId), username: core.user(userId)?.username ?? "", tag: core.user(userId)?.tag, avatar: core.avatarUrl(userId) },
  );

  $effect(() => {
    untrack(() => void load());
  });

  async function load() {
    loading = true;
    error = null;
    confirmed = false;
    try {
      if (asked === "send" || asked === "join") {
        if (!kind) {
          const i = await core.backend.inspectInvite({ code });
          kind = i.kind;
          needsTor = i.needsTor;
          if (kind === "friend") identity.on = false; // un ami s'ajoute avec mon identité habituelle
          else if (asked === "send") return void (choosing = true); // code de serveur collé dans « Ajouter un ami »
        }
        if (needsTor) return;
        preview = await core.backend.previewInvite({ code, separateIdentity: identity.value() });
        words = preview.verificationWords;
      } else {
        words = await core.backend.getVerificationWords({ userId });
      }
    } catch (e) {
      error = errorText(e);
    } finally {
      loading = false;
    }
  }

  const title = $derived(
    mode === "send" ? "Vérifier avant d'ajouter" : mode === "join" ? "Vérifier avant de rejoindre" : mode === "accept" ? "Vérifier avant d'accepter" : reading ? "Comparer les mots" : changed ? "Revérifier cette personne" : "Vérifier cette personne",
  );
  const action = $derived(
    mode === "send" ? "Envoyer la demande d'ami" : mode === "join" ? "Rejoindre le serveur" : mode === "accept" ? "Accepter la demande d'ami" : "Confirmer la vérification",
  );

  async function go() {
    if (!confirmed) return;
    busy = true;
    const unlocks = changed; // la confirmation l'efface
    try {
      if (mode === "send") {
        const u = await core.backend.sendFriendRequest({ code, wordsConfirmed: true });
        core.users[u.userId] = u;
        ui.toast("success", `Demande d'ami envoyée à ${u.displayName}.`);
      } else if (mode === "join") {
        const s = await core.backend.joinServer({ code, wordsConfirmed: true, separateIdentity: identity.value() });
        if (!core.server(s.id)) core.servers.push(s);
        nav.openServer(s.id);
      } else if (mode === "accept") {
        await core.backend.acceptFriendRequest({ userId, wordsConfirmed: true });
        ui.toast("success", `${person.name} fait maintenant partie de tes amis.`);
      } else {
        await core.backend.reverifyUser({ userId, wordsConfirmed: true });
        ui.toast("success", unlocks ? "Vérification confirmée. La conversation est débloquée." : `${person.name} est maintenant une personne vérifiée.`);
      }
      ondone?.();
      onclose();
    } catch (e) {
      ui.toast("error", errorText(e));
    } finally {
      busy = false;
    }
  }

  function mismatch() {
    ui.toast("warning", asked === "reverify" ? `Les mots ne correspondent pas : n'écris plus à ${person.name} ici et préviens cette personne autrement. Quelqu'un se fait peut-être passer pour elle.` : "Les mots ne correspondent pas : n'ajoute pas cette personne. Quelqu'un a peut-être intercepté le code.", 9000);
    onclose();
  }
</script>

<Modal {title} size="md" {onclose}>
  {#if choosing}
    <p class="explain"><Users size={18} /><span>Ce code invite sur un serveur. Choisis qui tu y seras avant que la personne qui t'invite soit prévenue.</span></p>
    <IdentityFields draft={identity} />
  {:else if needsTor}
    <EmptyState icon={ShieldCheck} title="Cette personne passe par Tor" text="Son relais est caché dans le réseau Tor : pour la joindre, il faut l'activer ici aussi. Une fois trouvés, vos deux {vp.mobile ? "appareils" : "PC"} se parlent en direct quand c'est possible. Ton fournisseur d'accès peut voir que tu utilises Tor : ça se cache dans Données et confidentialité, mais c'est plus lent.">
      <Button loading={starting} onclick={useTor}>Activer Tor et continuer</Button>
    </EmptyState>
  {:else if loading}
    <div class="center"><Spinner /></div>
    {#if core.settings?.torEnabled && asked !== "accept" && asked !== "reverify"}<p class="slow">Connexion à cette personne par Tor. La première fois, ça peut prendre une ou deux minutes : {vp.mobile ? "laisse cet écran ouvert." : "laisse cette fenêtre ouverte."}</p>{/if}
  {:else if error}
    <EmptyState icon={TriangleAlert} tone="error" title="Code refusé" text={error}>
      <Button variant="secondary" onclick={load}>Réessayer</Button>
    </EmptyState>
  {:else}
    <div class="who">
      {#if mode === "join" && preview?.server}
        <span class="srv"><Users size={28} /></span>
        <div>
          <div class="kicker">{person.name} (<UserTag username={person.username} tag={person.tag} />) t'invite à rejoindre</div>
          <div class="big">{preview.server.name}</div>
          <div class="small">{preview.server.memberCount} membre{preview.server.memberCount > 1 ? "s" : ""}</div>
        </div>
      {:else}
        <Avatar src={person.avatar} size={56} alt="" />
        <div>
          <div class="big">{person.name}</div>
          <div class="small"><UserTag username={person.username} tag={person.tag} copy /></div>
        </div>
      {/if}
    </div>

    {#if (preview?.inviter ?? core.user(userId))?.homonym}<div class="hn"><HomonymNotice user={preview?.inviter ?? core.user(userId)} /></div>{/if}
    {#if preview?.alreadyUsed}
      <div class="danger" role="alert">
        <TriangleAlert size={20} />
        <p><strong>Ce code a déjà été utilisé par quelqu'un d'autre.</strong> Il a peut-être été intercepté. Demande un nouveau code à ton ami et ne continue que si les mots correspondent exactement.</p>
      </div>
    {/if}
    {#if mode === "reverify" && changed}
      <div class="danger" role="alert">
        <TriangleAlert size={20} />
        <p>La clé de sécurité de {person.name} a changé (nouvel appareil, réinstallation… ou tentative d'usurpation). La conversation reste bloquée tant que vous n'avez pas comparé les nouveaux mots. Compare-les de vive voix : si cette personne en voit d'autres, quelqu'un se fait passer pour elle. Après une restauration, ce sont les mêmes qu'avant : reconnaître sa voix compte alors autant que les mots.</p>
      </div>
    {/if}

    {#if mode === "join"}
      <p class="as">
        <IdCard size={18} />
        <span>{#if identity.on}Tu rejoins sous une identité séparée : <strong>{identity.displayName.trim()}</strong> ({identity.username}). C'est elle que l'autre personne voit, et ces mots sont les siens.{:else}Tu rejoins avec ton identité habituelle.{/if} Pour en changer, il faudra un nouveau code.</span>
      </p>
      {#if shows}
        <p class="as">
          <Eye size={18} />
          <span>
            <strong>Les membres de ce serveur pourront voir ton adresse IP</strong>, même ceux que tu ne connais pas. Elle indique ton fournisseur d'accès et ta région approximative, pas ton adresse postale.{#if core.settings?.torEnabled} Tor seul ne la leur cache pas.{/if}
            {#if core.call}Tu pourras la cacher après ton appel, dans Paramètres, Données et confidentialité.{:else if !canHide}Pour la cacher, il te faut un relais : Paramètres, Relais et réseau.{/if}
          </span>
        </p>
        {#if canHide}<div class="hide"><Button variant="secondary" size="sm" loading={hiding} onclick={hide}>Cacher mon adresse IP</Button></div>{/if}
      {/if}
    {/if}

    <p class="explain">
      <ShieldCheck size={18} />
      <span>Compare ces mots avec cette personne, de vive voix ou par appel. S'ils sont identiques, tu parles bien à la bonne personne.</span>
    </p>
    <WordsGrid {words} />

    {#if !reading}<div class="confirm">
      <Checkbox bind:checked={confirmed}>J'ai comparé les {words.length} mots avec {person.name} et ils sont <strong>identiques</strong>, dans le même ordre.</Checkbox>
    </div>{/if}
  {/if}

  {#snippet footer()}
    {#if choosing}
      <Button onclick={useIdentity}>Continuer</Button>
    {:else}
    {#if !loading && !error && !needsTor}
      <Button variant="link" onclick={mismatch}>Mots différents</Button>
      <span class={vp.mobile ? "line" : "spacer"}></span>
    {/if}
    <Button variant="secondary" onclick={onclose}>{reading ? "Fermer" : "Annuler"}</Button>
    {#if !reading}<Button disabled={!confirmed || loading || !!error || needsTor} loading={busy} onclick={go}>{action}</Button>{/if}
    {/if}
  {/snippet}
</Modal>

<style>
  .slow {
    text-align: center;
    font-size: var(--fs-14);
    line-height: calc(18px * var(--font-scale));
    color: var(--text-muted);
  }
  .center {
    display: flex;
    justify-content: center;
    padding: 48px 0;
  }
  .who {
    display: flex;
    align-items: center;
    gap: 16px;
    padding: 12px;
    border-radius: var(--r-8);
    background: var(--bg-menu-hover);
    margin-bottom: 16px;
  }
  .srv {
    width: 56px;
    height: 56px;
    border-radius: var(--r-12);
    background: var(--bg-icon);
    display: flex;
    align-items: center;
    justify-content: center;
    color: var(--interactive-normal);
  }
  .kicker {
    font-size: var(--fs-12);
    color: var(--text-muted);
  }
  .big {
    font-size: var(--fs-20);
    font-weight: 600;
    color: var(--text-strong);
  }
  .small {
    font-size: var(--fs-14);
    color: var(--text-muted);
  }
  .hn {
    margin-bottom: 16px;
  }
  .danger {
    display: flex;
    gap: 10px;
    padding: 12px;
    margin-bottom: 16px;
    border-radius: var(--r-8);
    border: 1px solid var(--danger);
    background: rgba(242, 63, 67, 0.1);
    color: var(--danger-text);
    font-size: var(--fs-14);
    line-height: calc(20px * var(--font-scale));
  }
  .danger :global(svg) {
    flex: none;
    margin-top: 1px;
  }
  .danger p {
    color: var(--text-normal);
  }
  .danger strong {
    color: var(--danger-text);
  }
  .explain {
    display: flex;
    gap: 8px;
    align-items: flex-start;
    margin-bottom: 12px;
    font-size: var(--fs-14);
    line-height: calc(20px * var(--font-scale));
    color: var(--text-normal);
  }
  .explain :global(svg) {
    flex: none;
    color: var(--accent-text);
    margin-top: 1px;
  }
  .as {
    display: flex;
    gap: 8px;
    margin-bottom: 12px;
    font-size: var(--fs-14);
    line-height: calc(20px * var(--font-scale));
    color: var(--text-normal);
  }
  .as :global(svg) {
    flex: none;
    margin-top: 1px;
    color: var(--interactive-normal);
  }
  .as strong {
    font-weight: 500;
  }
  .hide {
    margin: 0 0 16px 26px;
  }
  .confirm {
    margin-top: 16px;
  }
  .spacer {
    flex: 1;
  }
  .line {
    flex-basis: 100%;
  }
</style>
