<!-- ?kind=avatar_frame&col=encre&theme=black&play=never : planche d'un genre ou d'une collection. -->
<script lang="ts">
  import type { DecorationKind } from "../src/lib/api/types";
  import { ITEMS } from "../src/lib/decor/catalog";
  import type { Resolved } from "../src/lib/decor/style.svelte";
  import { sceneImage, monogramAvatar } from "../src/lib/util/avatar";
  import Avatar from "../src/lib/components/ui/Avatar.svelte";
  import DecorImage from "../src/lib/decor/DecorImage.svelte";
  import EffectLayer from "../src/lib/decor/EffectLayer.svelte";
  import Nameplate from "../src/lib/decor/Nameplate.svelte";
  import StyledName from "../src/lib/decor/StyledName.svelte";
  const q = new URLSearchParams(location.search);
  const kind = q.get("kind") as DecorationKind | null;
  const col = q.get("col");
  const only = q.get("id")?.split(",");
  const play = (q.get("play") ?? "never") as "never" | "always";
  document.documentElement.dataset.theme = q.get("theme") ?? "black";
  document.documentElement.style.overflow = document.body.style.overflow = "visible";
  const items = ITEMS.filter((i) => (!kind || i.kind === kind) && (!col || i.collection === col) && (!only || only.includes(i.id)));
  const perf = Number(q.get("perf") ?? 0);
  const av = [sceneImage("ab", 400, 400), monogramAvatar("Lune", "lune.dor"), sceneImage("nuit", 400, 400)];
  const r = (i: (typeof ITEMS)[number]): Resolved => ({ type: "builtin", item: i });
  const st = (id: string) => ({ nameStyle: "builtin:" + id, custom: {} });
</script>

{#if perf}
  <!-- Mesure : une conversation de 40 avatars décorés, animés au survol seulement. -->
  <div id="sheet" style="width:900px;height:800px;overflow:auto">
    {#each Array.from({ length: perf }, (_, i) => items[i % items.length]) as i, k (k)}
      <div class="msg" style="display:flex;gap:16px;padding:10px 20px">
        <Avatar src={av[k % 3]} size={40} frame={r(i)} play="hover" />
        <div><StyledName name="Sirocco" decor={st(["laiton", "arc", "plancton", "decalage"][k % 4])} play="hover" /><p>Message {k}</p></div>
      </div>
    {/each}
  </div>
{:else}
<div class="sheet" id="sheet">
  {#each items as i, k (i.id)}
    {@const a = av[k % 3]}
    <section class={i.kind}>
      <h2>{i.collection} / {i.name}</h2>
      {#if i.kind === "avatar_frame"}
        <div class="f">
          <Avatar src={a} size={240} frame={r(i)} {play} />
          <span style="width:16px"></span>
          <Avatar src={av[1]} size={80} status="online" frame={r(i)} {play} />
          <Avatar src={a} size={40} frame={r(i)} {play} />
          <Avatar src={av[1]} size={40} speaking frame={r(i)} {play} />
          <Avatar src={a} size={32} status="dnd" frame={r(i)} {play} />
        </div>
      {:else if i.kind === "nameplate"}
        <div class="np">
          <div class="big"><DecorImage decor={r(i)} width={640} {play} /></div>
          {#each [248, 287] as w}<div class="row" style:width="{w}px"><Nameplate resolved={r(i)} {play} /><Avatar src={a} size={32} status="online" /><span>Lune d'Or</span></div>{/each}
        </div>
      {:else if i.kind === "banner"}
        <div class="bn"><div class="full"><DecorImage decor={r(i)} width={640} {play} /></div><div class="crop"><DecorImage decor={r(i)} width={300} {play} fit="cover" /></div></div>
      {:else if i.kind === "profile_effect"}
        <div class="card"><div class="cb"></div><EffectLayer decor={r(i)} {play} /><div class="tx"><b>Lune d'Or</b><br />lune.dor · elle<br /><br />Petit coin calme et chiffré. On joue le soir, rarement avant 21 h.</div></div>
      {:else}
        <div class="nm">
          <div style="font-size:32px"><StyledName name="Lune d'Or" decor={st(i.id)} {play} /></div>
          <div style="font-size:20px"><StyledName name="xX_Kévin-92" decor={st(i.id)} {play} /></div>
          <div style="font-size:16px"><StyledName name="Sirocco" decor={st(i.id)} {play} /> <small>21:04</small></div>
          <div style="font-size:14px"><StyledName name="Marguerite" decor={st(i.id)} {play} /></div>
        </div>
      {/if}
    </section>
  {/each}
</div>
{/if}

<style>
  .sheet {
    display: flex;
    flex-wrap: wrap;
    gap: 24px;
    padding: 24px;
    background: var(--bg-chat);
    width: max-content;
    max-width: 1500px;
  }
  h2 {
    font-size: 12px;
    font-weight: 500;
    color: var(--text-muted);
    margin-bottom: 12px;
  }
  .f {
    display: flex;
    align-items: center;
    gap: 34px;
    padding: 40px 20px 40px 40px;
  }
  .np {
    width: 640px;
  }
  .big {
    position: relative;
    height: 160px;
    background: var(--bg-selected);
    margin-bottom: 12px;
  }
  .row {
    position: relative;
    isolation: isolate;
    display: flex;
    align-items: center;
    gap: 12px;
    height: 42px;
    padding: 0 8px;
    border-radius: 8px;
    background: var(--bg-selected);
    margin-bottom: 8px;
    font-size: 16px;
    font-weight: 500;
  }
  .row > span:last-child {
    position: relative;
  }
  .full {
    position: relative;
    width: 640px;
    height: 320px;
  }
  .bn {
    display: flex;
    gap: 12px;
  }
  .crop {
    position: relative;
    width: 300px;
    height: 105px;
  }
  .card {
    position: relative;
    width: 300px;
    height: 520px;
    background: var(--bg-elevated);
    border-radius: 8px;
    overflow: hidden;
  }
  .cb {
    height: 105px;
    background: #1f3b73;
  }
  .tx {
    position: relative;
    padding: 56px 16px;
    font-size: 14px;
    color: var(--text-normal);
  }
  .nm {
    width: 220px;
    display: flex;
    flex-direction: column;
    gap: 8px;
    color: var(--text-strong);
    font-weight: 600;
  }
</style>
