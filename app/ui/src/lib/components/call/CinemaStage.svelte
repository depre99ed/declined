<!--
  Cinéma, dans la zone de l'appel : la vidéo (lue chez moi), ses commandes communes, le volume du film à part
  des voix, et avant de lancer la liste des personnes avec leur téléchargement.
-->
<script lang="ts">
  import { untrack } from "svelte";
  import { core } from "../../state/core.svelte";
  import { ui } from "../../state/ui.svelte";
  import { call } from "../../call/call.svelte";
  import { cinema, UNREADABLE } from "../../call/cinema.svelte";
  import { correct, expectedAt } from "../../call/filmSync";
  import { clock } from "../../util/format";
  import { tooltip } from "../../actions/tooltip";
  import { Play, Pause, Users, Volume2, VolumeX, X } from "../../icons";
  import Slider from "../ui/Slider.svelte";
  import Button from "../ui/Button.svelte";
  import Spinner from "../ui/Spinner.svelte";

  const film = $derived(core.call!.film!);
  const file = $derived(cinema.file);
  const url = $derived(file?.state === "available" && cinema.readable ? file.preview?.url : undefined);
  const deaf = $derived(ui.deafened || !!call.mine?.serverDeaf);

  let video = $state<HTMLVideoElement>();
  let duration = $state(0);
  let now = $state(0);
  /** La lecture seule a été refusée par le moteur : il faut un clic. */
  let blocked = $state(false);
  let broken = $state(false);
  /** Position pendant qu'on déplace le curseur. */
  let drag = $state<number | null>(null);

  const shown = $derived(drag ?? now);
  const everyone = $derived(
    call.participants.map((p) => {
      const v = film.viewers.find((v) => v.userId === p.userId);
      return { id: p.userId, name: core.displayName(p.userId, call.server?.id), percent: v?.percent ?? null };
    }),
  );
  const waiting = $derived(!film.playing && film.positionMs === 0);

  /** Rapproche ma lecture de la position commune. */
  function follow() {
    const v = video;
    if (!v) return;
    let expected = expectedAt(film.positionMs, film.playing, performance.now() - (film.receivedAt ?? performance.now()));
    const end = v.duration * 1000;
    const over = Number.isFinite(end) && expected >= end;
    if (over) expected = end;
    now = expected;
    if (v.readyState < 1) return;
    if (film.playing && !over) {
      if (v.paused)
        v.play().then(
          () => (blocked = false),
          (e: DOMException) => (blocked = e.name === "NotAllowedError"),
        );
    } else if (!v.paused) v.pause();
    if (v.seeking) return;
    const c = correct(expected, v.currentTime * 1000, film.playing && !over);
    v.playbackRate = c.rate;
    if (c.seek !== null) v.currentTime = c.seek / 1000;
  }

  $effect(() => {
    void film;
    void video;
    untrack(follow);
    const t = setInterval(follow, 500);
    return () => clearInterval(t);
  });
  $effect(() => {
    void url;
    broken = blocked = false;
    duration = 0;
  });
  $effect(() => {
    const v = video as (HTMLVideoElement & { setSinkId?(id: string): Promise<void> }) | undefined;
    if (!v) return;
    v.volume = cinema.volume;
    v.muted = deaf;
    void v.setSinkId?.(core.settings?.outputDeviceId ?? "").catch(() => {});
  });

  function toggle() {
    if (blocked) return void video?.play().then(() => (blocked = false));
    cinema.order(!film.playing, now >= duration * 1000 - 200 && duration ? 0 : now);
  }
  function ended() {
    // Un seul le dit : qui a donné le dernier ordre.
    if (film.playing && core.isMe(film.by)) cinema.order(false, duration * 1000);
  }
</script>

<div class="cinema" role="region" aria-label="Cinéma">
  <div class="screen">
    {#if url}
      <!-- svelte-ignore a11y_media_has_caption -->
      <video bind:this={video} src={url} preload="auto" playsinline onloadedmetadata={() => ((duration = video!.duration), follow())} onended={ended} onerror={() => (broken = true)} ondblclick={() => call.toggleFull()} onclick={toggle}></video>
    {/if}
    {#if !cinema.readable || broken}
      <div class="message" role="alert"><p>{UNREADABLE}</p></div>
    {:else if !url}
      <div class="message" role="status">
        {#if cinema.tooBig}
          <p>Ce film est très lourd.</p>
          <Button size="sm" onclick={() => cinema.download()}>Télécharger le film</Button>
        {:else if file?.state === "failed"}
          <p>Le téléchargement a échoué.</p>
          <Button size="sm" onclick={() => cinema.download()}>Réessayer</Button>
        {:else}
          <Spinner />
          <p>{file ? `Téléchargement : ${cinema.percent} %` : "En attente du film…"}</p>
        {/if}
      </div>
    {:else if blocked}
      <div class="message"><Button size="sm" onclick={toggle}>Lancer la lecture chez moi</Button></div>
    {/if}
    {#if cinema.notice}<p class="notice" role="status">{cinema.notice}</p>{/if}
    {#if waiting || cinema.people}
      <ul class="people" aria-label="Qui a le film">
        {#each everyone as p (p.id)}
          <li><span class="ellipsis">{p.name}</span><span class="pct tabular" class:ok={p.percent === 100}>{p.percent === null ? "Pas dans le film" : p.percent === 100 ? "Prêt" : `${p.percent} %`}</span></li>
        {/each}
      </ul>
    {/if}
  </div>

  <div class="controls">
    <button class="ic" type="button" aria-label={film.playing ? "Mettre le film en pause" : "Lancer le film"} use:tooltip={film.playing ? "Pause pour tous" : "Lecture pour tous"} onclick={toggle}>
      {#if film.playing}<Pause size={20} />{:else}<Play size={20} />{/if}
    </button>
    <span class="time tabular">{clock(shown)}</span>
    <input
      class="seek"
      type="range"
      aria-label="Position dans le film"
      min="0"
      max={Math.max(1, Math.round(duration * 1000))}
      step="1000"
      value={shown}
      disabled={!duration}
      oninput={(e) => (drag = Number(e.currentTarget.value))}
      onchange={(e) => {
        const to = Number(e.currentTarget.value);
        drag = null;
        cinema.order(film.playing, to);
      }}
    />
    <span class="time tabular">{clock(duration * 1000)}</span>
    <span class="ic" aria-hidden="true">{#if deaf || !cinema.volume}<VolumeX size={18} />{:else}<Volume2 size={18} />{/if}</span>
    <span class="vol"><Slider label="Volume du film" value={cinema.volume} max={1} describe={(v) => `${Math.round(v * 100)} %`} oninput={(v) => cinema.setVolume(v)} /></span>
    <button class="ic" class:on={cinema.people} type="button" aria-pressed={cinema.people} aria-label="Qui a le film" use:tooltip={"Qui a le film"} onclick={() => (cinema.people = !cinema.people)}><Users size={20} /></button>
    <button class="ic" type="button" aria-label="Quitter le cinéma" use:tooltip={"Quitter le cinéma"} onclick={() => cinema.join(false)}><X size={20} /></button>
  </div>
</div>

<style>
  .cinema {
    width: 100%;
    height: 100%;
    min-height: 0;
    display: flex;
    flex-direction: column;
    gap: 8px;
    animation: fade var(--t-mid) var(--ease);
  }
  .screen {
    position: relative;
    flex: 1;
    min-height: 0;
    border-radius: var(--r-8);
    overflow: hidden;
    background: #000;
  }
  video {
    width: 100%;
    height: 100%;
    object-fit: contain;
  }
  .message {
    position: absolute;
    inset: 0;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 12px;
    padding: 16px;
    text-align: center;
    font-size: var(--fs-14);
    color: var(--white);
  }
  .notice {
    position: absolute;
    top: 12px;
    left: 12px;
    padding: 6px 10px;
    border-radius: var(--r-8);
    background: rgba(0, 0, 0, 0.7);
    color: var(--white);
    font-size: var(--fs-14);
    pointer-events: none;
    animation: fade var(--t-mid) var(--ease);
  }
  .people {
    position: absolute;
    right: 12px;
    top: 12px;
    width: min(240px, calc(100% - 24px));
    max-height: calc(100% - 24px);
    overflow: auto;
    margin: 0;
    padding: 8px 12px;
    list-style: none;
    border-radius: var(--r-8);
    border: 1px solid var(--line-menu);
    background: var(--bg-elevated);
    font-size: var(--fs-14);
  }
  li {
    display: flex;
    justify-content: space-between;
    gap: 12px;
    padding: 4px 0;
    color: var(--text-normal);
  }
  .pct {
    flex: none;
    color: var(--text-muted);
  }
  .pct.ok {
    color: var(--status-online);
  }
  .controls {
    flex: none;
    display: flex;
    align-items: center;
    gap: 8px;
    color: var(--interactive-normal);
  }
  .ic {
    flex: none;
    display: flex;
    padding: 4px;
    border-radius: var(--r-8);
    color: inherit;
  }
  button.ic:hover {
    color: var(--interactive-hover);
    background: var(--bg-hover);
  }
  .ic.on {
    color: var(--text-strong);
  }
  .time {
    flex: none;
    font-size: var(--fs-12);
  }
  .seek {
    flex: 1;
    min-width: 0;
    accent-color: var(--white);
  }
  .vol {
    flex: none;
    width: 80px;
  }
  @keyframes fade {
    from {
      opacity: 0;
    }
  }
</style>
