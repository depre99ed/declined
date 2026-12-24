<!-- Appel privé sans vidéo : avatars ronds côte à côte ; les personnes appelées qui n'ont pas répondu sont estompées. -->
<script lang="ts">
  import { styleOf } from "../../decor/style.svelte";
  import { core } from "../../state/core.svelte";
  import { ui } from "../../state/ui.svelte";
  import { call } from "../../call/call.svelte";
  import { participantMenu } from "../../call/callMenus";
  import { MicOff, HeadphoneOff, CloudOff, Ear } from "../../icons";
  import { tooltip } from "../../actions/tooltip";
  import { board } from "../../call/soundboard.svelte";
  import Avatar from "../ui/Avatar.svelte";

  const missing = $derived(call.dm ? call.dm.memberIds.filter((id) => !core.isMe(id) && !call.participants.some((s) => s.userId === id)) : []);
  const group = $derived(call.dm?.kind === "group_dm");
  const who = $derived(missing[0] ? core.displayName(missing[0]) : "");
  const state = $derived(
    !call.alone || !missing.length
      ? null
      : {
          ringing: group ? "Ça sonne chez les autres…" : `Tu appelles ${who}…`,
          declined: group ? "Personne n'a pris l'appel." : `${who} a refusé l'appel.`,
          unanswered: group ? "Personne ne répond." : `${who} ne répond pas.`,
          left: group ? "Il n'y a plus que toi dans l'appel." : `${who} n'est plus dans l'appel.`,
        }[call.alone],
  );
</script>

<div class="row">
  {#each call.participants as s (s.userId)}
    {@const name = core.displayName(s.userId)}
    {@const cut = s.directUnavailable && !core.isMe(s.userId)}
    <button class="p" type="button" aria-label={name} use:tooltip={cut ? `Connexion directe impossible avec ${name}, vous ne vous entendez pas` : name} onclick={(e) => ui.openProfile(s.userId, e.currentTarget, "bottom")} oncontextmenu={(e) => ui.openContextMenu(e, participantMenu(s), name)}>
      <Avatar src={core.avatarUrl(s.userId)} decor={styleOf(s.userId)} size={80} speaking={call.isSpeaking(s)} alt="" />
      {#if cut}<span class="b warn"><CloudOff size={16} /></span>
      {:else if s.selfDeaf || s.serverDeaf}<span class="b"><HeadphoneOff size={16} /></span>
      {:else if s.selfMute || s.serverMute}<span class="b"><MicOff size={16} /></span>{/if}
      {#if s.whisperingToMe}<span class="whisper" role="img" aria-label="Te chuchote" title="Te chuchote"><Ear size={16} /></span>{/if}
      {#if board.marks[s.userId]}{#key board.marks[s.userId].n}<span class="sound emoji" role="img" aria-label="Joue « {board.marks[s.userId].name} »">{board.marks[s.userId].emoji}</span>{/key}{/if}
    </button>
  {/each}
  {#each missing as id (id)}
    <div class="p away"><Avatar src={core.avatarUrl(id)} decor={styleOf(id)} size={80} alt="{core.displayName(id)}, absent de l'appel" /></div>
  {/each}
</div>
{#if state}<p role="status">{state}</p>{/if}

<style>
  .row {
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
    gap: 16px;
  }
  .p {
    position: relative;
    border-radius: 50%;
  }
  .p:focus-visible {
    border-radius: 50%;
  }
  .away {
    opacity: 0.35;
  }
  .b {
    position: absolute;
    right: -4px;
    bottom: -4px;
    display: flex;
    padding: 5px;
    border-radius: 50%;
    border: 3px solid var(--bg-app);
    background: var(--bg-tab-selected);
    color: var(--white);
  }
  .sound {
    position: absolute;
    left: -4px;
    top: -4px;
    width: 32px;
    height: 32px;
    display: flex;
    align-items: center;
    justify-content: center;
    border-radius: 50%;
    background: var(--bg-tab-selected);
    font-size: 16px;
    line-height: 1;
    animation: rise var(--t-slow) var(--ease);
  }
  @keyframes rise {
    from {
      opacity: 0;
      transform: translateY(8px);
    }
  }
  .whisper {
    position: absolute;
    right: -4px;
    top: -4px;
    display: flex;
    padding: 5px;
    border-radius: 50%;
    border: 3px solid var(--bg-app);
    background: var(--bg-tab-selected);
    color: var(--warning);
  }
  .warn {
    color: var(--warning);
  }
  p {
    position: absolute;
    bottom: 78px;
    font-size: var(--fs-14);
    color: var(--text-muted);
  }
</style>
