<!--
  Sondage : on choisit puis on vote, ou on regarde les résultats. Après le vote ou à la fin, chaque réponse
  montre sa part. Les votes ne sont pas anonymes : c'est dit avant de voter.
-->
<script lang="ts">
  import type { Message } from "../../api/types";
  import { core, errorText } from "../../state/core.svelte";
  import { ui } from "../../state/ui.svelte";
  import { plural, remaining } from "../../util/format";
  import { fullDate } from "../../util/format";
  import { tooltip } from "../../actions/tooltip";
  import { Check } from "../../icons";
  import Button from "../ui/Button.svelte";
  import PollVotesModal from "./PollVotesModal.svelte";

  let { message: m, serverId = null, canVote = false, still = false }: { message: Message; serverId?: string | null; canVote?: boolean; still?: boolean } = $props();
  const p = $derived(m.poll!);
  const closed = $derived(p.closed || (p.endsAt !== null && p.endsAt <= core.now));
  const voted = $derived(p.mine.length > 0);
  let peek = $state(false);
  let picked = $state<number[]>([]);
  let busy = $state(false);
  const results = $derived(closed || voted || peek || still || !canVote);
  const total = $derived(p.options.reduce((n, o) => n + o.votes, 0));
  /** Personnes : avec plusieurs réponses permises, il y a plus de votes que de votants. */
  const people = $derived(new Set(p.options.flatMap((o) => o.voterIds)).size);
  const best = $derived(Math.max(0, ...p.options.map((o) => o.votes)));
  const share = (n: number) => (people ? Math.round((100 * n) / people) : 0);

  function pick(i: number) {
    picked = p.multi ? (picked.includes(i) ? picked.filter((x) => x !== i) : [...picked, i]) : [i];
  }
  async function vote(choices: number[]) {
    busy = true;
    try {
      await core.backend.votePoll({ channelId: m.channelId, messageId: m.id, choices });
      peek = false;
      picked = [];
    } catch (e) {
      ui.toast("error", errorText(e));
    } finally {
      busy = false;
    }
  }
  const votes = () => ui.openModal(PollVotesModal, { messageId: m.id, channelId: m.channelId, serverId });
</script>

<section class="poll" aria-label="Sondage : {p.question}">
  <h4>{p.question}</h4>
  <p class="sub">{closed ? "Ce sondage est terminé" : results ? (voted ? "Tu as voté" : "Résultats pour l'instant") : p.multi ? "Choisis une ou plusieurs réponses" : "Choisis une réponse"}</p>

  <div class="list" role={results ? "list" : p.multi ? "group" : "radiogroup"} aria-label="Réponses">
    {#each p.options as o, i (i)}
      {#if results}
        <div class="opt" class:win={closed && best > 0 && o.votes === best} class:mine={p.mine.includes(i)} role="listitem">
          <span class="fill" style:transform="scaleX({share(o.votes) / 100})"></span>
          <span class="text">{o.text}</span>
          {#if p.mine.includes(i)}<span class="me" role="img" aria-label="Ta réponse"><Check size={12} strokeWidth={3} /></span>{/if}
          <span class="n tabular">{plural(o.votes, "vote", "votes")}</span>
          <span class="pct tabular">{share(o.votes)} %</span>
        </div>
      {:else}
        <button type="button" class="opt" role={p.multi ? "checkbox" : "radio"} aria-checked={picked.includes(i)} disabled={busy} onclick={() => pick(i)}>
          <span class="text">{o.text}</span>
          <span class="mark" class:round={!p.multi} class:on={picked.includes(i)}>{#if picked.includes(i)}<Check size={14} strokeWidth={3} />{/if}</span>
        </button>
      {/if}
    {/each}
  </div>

  <div class="foot">
    <div class="info">
      <button type="button" class="count" onclick={votes} aria-label="Voir les votes : {total}" use:tooltip={"Voir les votes"}>{plural(total, "vote", "votes")}</button>
      <span aria-hidden="true">·</span>
      {#if closed}<span>Terminé</span>
      {:else if p.endsAt}<span use:tooltip={`Fin : ${fullDate(p.endsAt)}`}>encore {remaining(p.endsAt - core.now)}</span>
      {:else}<span>Sans fin</span>{/if}
    </div>
    {#if !closed && !still && canVote}
      {#if voted}
        <Button variant="link" size="sm" loading={busy} onclick={() => vote([])}>Retirer mon vote</Button>
      {:else if peek}
        <Button variant="secondary" size="sm" onclick={() => (peek = false)}>Revenir au vote</Button>
      {:else}
        <Button variant="link" size="sm" onclick={() => (peek = true)}>Voir les résultats</Button>
        <Button size="sm" loading={busy} disabled={!picked.length} onclick={() => vote(picked)}>Voter</Button>
      {/if}
    {/if}
  </div>
  {#if !results}<p class="note">Les votes ne sont pas anonymes : les membres voient qui a choisi quoi.</p>{/if}
</section>

<style>
  .poll {
    width: 440px;
    max-width: 100%;
    margin-top: 4px;
    padding: 16px;
    border-radius: var(--r-8);
    border: 1px solid var(--line-input);
    background: var(--bg-card);
  }
  h4 {
    font-size: var(--fs-16);
    font-weight: 600;
    line-height: calc(20px * var(--font-scale));
    color: var(--text-strong);
    overflow-wrap: anywhere;
  }
  .sub {
    margin-top: 4px;
    font-size: var(--fs-14);
    color: var(--text-muted);
  }
  .list {
    display: flex;
    flex-direction: column;
    gap: 8px;
    margin: 12px 0;
  }
  .opt {
    position: relative;
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    min-height: 44px;
    padding: 8px 12px;
    border-radius: var(--r-8);
    background: var(--bg-button-secondary);
    overflow: hidden;
    text-align: left;
    font-size: var(--fs-14);
    font-weight: 500;
    color: var(--text-normal);
    transition: background-color var(--t-fast) var(--ease);
  }
  button.opt:hover:not(:disabled) {
    background: var(--bg-button-secondary-hover);
  }
  .fill {
    position: absolute;
    inset: 0;
    transform-origin: left;
    background: var(--bg-button-secondary-hover);
    transition: transform var(--t-slow) var(--ease);
  }
  .mine .fill,
  .win .fill {
    background: var(--accent-soft-hover);
  }
  .opt > :not(.fill) {
    position: relative;
  }
  .text {
    flex: 1;
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .win {
    color: var(--text-strong);
  }
  .n {
    font-size: var(--fs-12);
    font-weight: 400;
    color: var(--text-muted);
  }
  .win .n,
  .mine .n {
    color: var(--text-normal);
  }
  .pct {
    min-width: 40px;
    text-align: right;
    font-weight: 600;
  }
  .me {
    flex: none;
    width: 18px;
    height: 18px;
    display: flex;
    align-items: center;
    justify-content: center;
    border-radius: 50%;
    background: var(--accent);
    color: var(--white);
  }
  .mark {
    flex: none;
    width: 22px;
    height: 22px;
    display: flex;
    align-items: center;
    justify-content: center;
    border: 2px solid var(--interactive-normal);
    border-radius: var(--r-4);
    color: var(--white);
  }
  .mark.round {
    border-radius: 50%;
  }
  .mark.on {
    border-color: var(--accent);
    background: var(--accent);
  }
  .foot {
    display: flex;
    align-items: center;
    gap: 8px;
    min-height: 32px;
  }
  .info {
    flex: 1;
    display: flex;
    gap: 6px;
    font-size: var(--fs-14);
    color: var(--text-muted);
  }
  .count {
    color: inherit;
    border-radius: var(--r-4);
  }
  .count:hover {
    text-decoration: underline;
    color: var(--text-normal);
  }
  .note {
    margin-top: 8px;
    font-size: var(--fs-12);
    color: var(--text-muted);
  }
</style>
