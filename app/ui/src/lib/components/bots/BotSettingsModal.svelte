<!-- Réglages d'un bot : qui utilise ses commandes et où, ce qu'il lit, le vocal. Ses droits, eux, sont dans son rôle. -->
<script lang="ts">
  import type { BotRule, ServerBot } from "../../api/types";
  import { core, errorText } from "../../state/core.svelte";
  import { ui } from "../../state/ui.svelte";
  import { ChevronDown } from "../../icons";
  import Button from "../ui/Button.svelte";
  import Checkbox from "../ui/Checkbox.svelte";
  import Modal from "../ui/Modal.svelte";
  import Notice from "../ui/Notice.svelte";
  import Tabs from "../ui/Tabs.svelte";
  import Toggle from "../ui/Toggle.svelte";
  import ChannelChecks from "./ChannelChecks.svelte";
  import PickButton from "./PickButton.svelte";
  import { picks } from "./picks";
  let { serverId, bot, onclose }: { serverId: string; bot: ServerBot; onclose: () => void } = $props();
  let tab = $state<"commands" | "read" | "voice">("commands");
  // svelte-ignore state_referenced_locally
  let read = $state([...bot.readChannelIds]);
  // svelte-ignore state_referenced_locally
  let voice = $state(bot.voice);
  // svelte-ignore state_referenced_locally
  let readOwn = $state(bot.readOwn);
  // svelte-ignore state_referenced_locally
  let readAll = $state(bot.readAll);
  /** Une ligne par commande, et la première pour toutes. */
  // svelte-ignore state_referenced_locally
  let rules = $state<BotRule[]>(["", ...new Set(bot.commands.map((c) => c.name))].map((command) => ({ ...(bot.rules.find((r) => r.command === command) ?? { command, off: false, roleIds: [], channelIds: [] }) })));
  let open = $state("");
  let busy = $state(false);
  const roles = picks("role", serverId);
  const chans = picks("channel", serverId, undefined, ["text", "voice", "forum"]);
  const title = (r: BotRule) => (!r.command ? "Toutes ses commandes" : bot.commands.find((c) => c.name === r.command)?.kind === "slash" ? "/" + r.command : r.command);
  const sum = (r: BotRule) => (r.off ? "Désactivée" : [r.roleIds.length ? `${r.roleIds.length} rôle${r.roleIds.length > 1 ? "s" : ""}` : "", r.channelIds.length ? `${r.channelIds.length} salon${r.channelIds.length > 1 ? "s" : ""}` : ""].filter(Boolean).join(", ") || "Sans limite");
  async function save() {
    busy = true;
    try {
      await core.backend.setBot({ serverId, userId: bot.userId, readChannelIds: $state.snapshot(read), voice, readOwn, readAll, rules: $state.snapshot(rules) });
      onclose();
    } catch (e) {
      ui.toast("error", errorText(e));
    } finally {
      busy = false;
    }
  }
</script>

<Modal title="Régler {core.displayName(bot.userId, serverId)}" subtitle="Ses droits sont dans son rôle, page Rôles." size="cc" {onclose}>
  <div class="b">
    <Tabs bind:value={tab} label="Réglages du bot" tabs={[{ value: "commands", label: "Commandes" }, { value: "read", label: "Salons lus" }, { value: "voice", label: "Vocal" }]} />
    {#if tab === "commands"}
      <p class="hint">Choisis qui peut utiliser quoi, et où. Les personnes qui gèrent le serveur gardent toujours l'accès.</p>
      <ul>
        {#each rules as r (r.command)}
          <li>
            <div class="row">
              <button type="button" class="name" aria-expanded={open === r.command + "/"} onclick={() => (open = open === r.command + "/" ? "" : r.command + "/")}><span class="w"><span class="ellipsis">{title(r)}</span><span class="sub">{sum(r)}</span></span>{#if !r.off}<ChevronDown size={18} class="chev" />{/if}</button>
              <Toggle checked={!r.off} label="{title(r)} : active" onchange={(on) => (r.off = !on)} />
            </div>
            {#if open === r.command + "/" && !r.off}
              <div class="pick">
                <PickButton label="Rôles" placeholder="Tous les rôles" items={roles} bind:value={r.roleIds} min={0} max={25} />
                <PickButton label="Salons" placeholder="Tous les salons" items={chans} bind:value={r.channelIds} min={0} max={25} />
              </div>
            {/if}
          </li>
        {/each}
      </ul>
    {:else if tab === "read"}
      <Checkbox bind:checked={readAll}>Tous les salons qu'il voit, même ceux créés plus tard</Checkbox>
      {#if !readAll}
        <Checkbox bind:checked={readOwn}>Les salons qu'il crée lui-même, comme des tickets</Checkbox>
        <ChannelChecks {serverId} bind:value={read} />
      {/if}
      <Notice tone="warning">Dans ces salons, il reçoit tous les nouveaux messages : la personne qui le fait tourner pourra les lire. Un bandeau le dit à tout le monde.</Notice>
    {:else}
      <Checkbox bind:checked={voice}>Jouer du son et des vidéos dans les salons vocaux</Checkbox>
      <Notice>Il verra qui est dans le salon. Il saura qui regarde sa vidéo, mais n'entendra personne : la clé qui permet d'écouter ne lui est jamais donnée, et ni voix ni image ne lui sont envoyées. Un ami resté dans une version d'avant la 1.3.0 la lui donnerait encore.</Notice>
    {/if}
  </div>
  {#snippet footer()}
    <Button variant="secondary" onclick={onclose}>Annuler</Button>
    <Button onclick={save} loading={busy}>Enregistrer</Button>
  {/snippet}
</Modal>

<style>
  .b,
  .pick {
    display: flex;
    flex-direction: column;
    gap: 16px;
  }
  .pick {
    gap: 8px;
    padding-bottom: 12px;
  }
  .hint,
  .sub {
    font-size: var(--fs-14);
    color: var(--text-muted);
  }
  li {
    border-bottom: 1px solid var(--line);
  }
  .row {
    display: flex;
    align-items: center;
    gap: 16px;
  }
  .name {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 12px 0;
    font-size: var(--fs-16);
    text-align: left;
    color: var(--text-normal);
  }
  .w {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .name :global(.chev) {
    flex: none;
    color: var(--interactive-normal);
    transition: transform var(--t-fast, 150ms);
  }
  .name[aria-expanded="true"] :global(.chev) {
    transform: rotate(180deg);
  }
</style>
