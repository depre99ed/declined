<!-- Discussion écrite d'un salon vocal, à droite de l'appel (comme Discord). -->
<script lang="ts">
  import type { Channel, Server } from "../../api/types";
  import { core } from "../../state/core.svelte";
  import { tooltip } from "../../actions/tooltip";
  import { MessageCircle, X } from "../../icons";
  import BotReaders from "../bots/BotReaders.svelte";
  import MessageList from "../chat/MessageList.svelte";
  import Composer from "../chat/Composer.svelte";
  import TimeoutNotice from "../chat/TimeoutNotice.svelte";
  import NoWriteNotice from "../chat/NoWriteNotice.svelte";
  import TypingIndicator from "../chat/TypingIndicator.svelte";
  import { ChatCtx, setChat } from "../chat/chatContext.svelte";

  let { server, channel, onclose }: { server: Server; channel: Channel; onclose: () => void } = $props();
  const { id } = channel;
  const excluded = $derived(core.me ? core.timeoutUntil(server.id, core.me.userId) : null);
  setChat(new ChatCtx({ channelId: id, serverId: server.id, channel, inPanel: true }));
</script>

<aside class="panel" aria-label="Discussion de {channel.name}">
  <header>
    <MessageCircle size={20} />
    <h2 class="ellipsis">{channel.name}</h2>
    <span class="grow"></span>
    <button type="button" class="b" aria-label="Fermer la discussion" use:tooltip={{ text: "Fermer", side: "bottom" }} onclick={onclose}><X size={20} /></button>
  </header>
  <BotReaders {server} channelId={id} />
  <MessageList />
  <div class="tslot"><TypingIndicator channelId={id} serverId={server.id} /></div>
  {#if excluded}<TimeoutNotice until={excluded} />{:else if !core.canIn(id, "SEND_MESSAGES")}<NoWriteNotice />{:else}<Composer placeholder="Envoyer un message dans {channel.name}" />{/if}
</aside>

<style>
  :global([data-mobile]) .panel {
    flex: 1;
    width: 100%;
    border: 0;
  }
  :global([data-mobile]) header {
    height: 56px;
  }
  :global([data-mobile]) .b {
    padding: 12px;
    margin-right: -8px;
  }
  .panel {
    flex: none;
    width: 440px;
    display: flex;
    flex-direction: column;
    min-height: 0;
    border-left: 1px solid var(--line);
    background: var(--wash, none) var(--bg-chat);
  }
  header {
    flex: none;
    display: flex;
    align-items: center;
    gap: 8px;
    height: 48px;
    padding: 0 12px 0 16px;
    border-bottom: 1px solid var(--line);
    color: var(--interactive-normal);
  }
  h2 {
    font-size: var(--fs-16);
    font-weight: 600;
    color: var(--text-strong);
    min-width: 0;
  }
  .grow {
    flex: 1;
  }
  .b {
    display: flex;
    color: var(--interactive-normal);
    border-radius: var(--r-4);
  }
  .b:hover {
    color: var(--interactive-hover);
  }
  .tslot {
    position: relative;
    height: 0;
  }
  .panel :global(.msg) {
    padding-right: 16px;
  }
</style>
