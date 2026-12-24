<!--
  Micro partagé, dans la barre d'appel : « Passer la voix de… ». Un appui long la passe tant qu'on appuie,
  un clic la laisse jusqu'au clic suivant. Sans l'accord de la personne, le premier clic le lui demande.
-->
<script lang="ts">
  import { core } from "../../state/core.svelte";
  import { ui } from "../../state/ui.svelte";
  import { call } from "../../call/call.svelte";
  import { menuAbove } from "../../call/callMenus";
  import { tooltip } from "../../actions/tooltip";
  import { Cable, ChevronDown } from "../../icons";

  const HOLD_MS = 400;
  const others = $derived(call.participants.filter((s) => !core.isMe(s.userId)));
  const shown = $derived(!!core.settings?.micShareDeviceId && others.length > 0);
  const target = $derived(call.shareTarget);
  const name = $derived(target ? core.displayName(target, call.server?.id) : "");
  const answer = $derived(target ? call.answerState(target) : null);
  const on = $derived(!!target && !!core.call?.mic.passing.includes(target));
  const label = $derived(!target ? "Passer la voix de…" : answer === "waiting" ? `En attente de ${name}` : answer === "no" ? `${name} a refusé` : `Passer la voix de ${name}`);
  const hint = $derived(
    answer === "yes" ? "Clic : jusqu'au prochain clic. Appui long : tant que tu appuies." : answer === "waiting" ? `Pas de réponse ? ${name} doit avoir Declined à jour.` : answer === "no" ? "Refusé pour cet appel." : "Son accord est demandé d'abord.",
  );

  /** Heure de l'appui qui vient de commencer à passer la voix. */
  let pressed = 0;

  function menu(el: HTMLElement) {
    menuAbove(
      el,
      others.map((s) => ({ label: core.displayName(s.userId, call.server?.id), radio: true, checked: s.userId === target, onclick: () => call.pickShare(s.userId) })),
      "Choisir la voix",
    );
  }
  /** Tout sauf « passer » et « arrêter ». Vrai : traité. */
  function other(el: HTMLElement) {
    if (!target) menu(el);
    else if (answer === null) call.askVoice(target);
    else if (answer !== "yes") ui.toast("info", hint);
    else return false;
    return true;
  }
  function down(e: PointerEvent) {
    if (e.button !== 0 || !target || answer !== "yes") return;
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
    pressed = on ? 0 : performance.now();
    call.passVoice(target, !on);
  }
  function up() {
    if (pressed && target && performance.now() - pressed > HOLD_MS) call.passVoice(target, false);
    pressed = 0;
  }
  function click(e: MouseEvent) {
    const el = e.currentTarget as HTMLElement;
    if (other(el)) return;
    // La souris est déjà traitée par l'appui ; ici, le clavier.
    if (e.detail === 0 && target) call.passVoice(target, !on);
  }
</script>

{#if shown}
  <div class="group">
    <button class="share" class:on type="button" aria-pressed={on} data-menu-trigger use:tooltip={hint} onpointerdown={down} onpointerup={up} onpointercancel={up} onclick={click}>
      <Cable size={18} />
      <span class="ellipsis">{label}</span>
    </button>
    {#if others.length > 1}
      <button class="chev" type="button" aria-label="Choisir la voix à passer" data-menu-trigger onclick={(e) => menu(e.currentTarget)}><ChevronDown size={16} /></button>
    {/if}
  </div>
{/if}

<style>
  .group {
    display: flex;
    align-items: center;
    height: 50px;
    border: 1px solid var(--line);
    border-radius: var(--r-12);
    background: var(--bg-card);
    color: var(--white);
  }
  .share,
  .chev {
    height: 48px;
    display: flex;
    align-items: center;
    justify-content: center;
    color: inherit;
    border-radius: 11px;
    transition: background-color var(--t-fast) var(--ease);
  }
  .share {
    gap: 8px;
    max-width: 220px;
    padding: 0 12px;
    font-size: var(--fs-14);
    font-weight: 500;
    touch-action: none;
  }
  .chev {
    width: 24px;
  }
  .share:hover,
  .chev:hover {
    background: var(--bg-tab-selected);
  }
  .share:focus-visible,
  .chev:focus-visible {
    outline-offset: -3px;
  }
  .on {
    color: var(--status-online);
  }
</style>
