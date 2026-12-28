<!--
  Zone de saisie façon Discord : bouton +, texte auto-dimensionné (Entrée envoie, Maj+Entrée = ligne),
  barre de réponse, pièces jointes (aperçus), collage d'images, autocomplétion @ # :, emojis,
  mode lent, badge éphémère. Flèche haut (zone vide) = modifier mon dernier message.
-->
<script lang="ts">
  import { haptic } from "../../util/haptics";
  import { untrack } from "svelte";
  import { isTauri } from "../../api";
  import { core, errorText } from "../../state/core.svelte";
  import { drafts, merge, type Draft } from "../../state/drafts";
  import { ui } from "../../state/ui.svelte";
  import { vp } from "../../state/viewport.svelte";
  import ComposerPanel, { type PanelKind } from "../mobile/ComposerPanel.svelte";
  import { autosize } from "../../actions/autosize";
  import { tooltip } from "../../actions/tooltip";
  import { describePath, mayHideData, releaseFile, type LocalFile } from "../../util/files";
  import { encode, fold, type TokenMap } from "../../util/composeText";
  import { fileSize } from "../../util/format";
  import { ephemeralLabel } from "../../util/ephemeral";
  import { stageFiles } from "../../util/stage";
  import { searchEmojis } from "../../util/emoji";
  import { Plus, Smile, Paperclip, X, AtSign, Trash2, FileIcon, Timer, Upload, MessagesSquare, Hash, NumberOne, Mic, ChartBar, FileText, Sticker, LockKeyhole, Send, Keyboard } from "../../icons";
  import Avatar from "../ui/Avatar.svelte";
  import Button from "../ui/Button.svelte";
  import Popout from "../ui/Popout.svelte";
  import EmojiPicker from "./EmojiPicker.svelte";
  import StickerPicker from "./StickerPicker.svelte";
  import EmojiGlyph from "./EmojiGlyph.svelte";
  import CreateThreadModal from "./CreateThreadModal.svelte";
  import PollModal from "./PollModal.svelte";
  import CapsuleModal from "./CapsuleModal.svelte";
  import VoiceRecorder from "./VoiceRecorder.svelte";
  import { CANCEL_PX, type Held } from "./held";
  import { editable } from "./messageActions";
  import { call } from "../../call/call.svelte";
  import type { Clip } from "../../audio/recorder";
  import { getChat } from "./chatContext.svelte";
  import { bots, type Offer } from "../../state/bots.svelte";
  import CommandBar from "../bots/CommandBar.svelte";

  let { placeholder, disabled = false, slowmode = 0, ephemeralSeconds: roomSeconds = null, oncooldown }: { placeholder: string; disabled?: boolean; slowmode?: number; ephemeralSeconds?: number | null; oncooldown?: (s: number) => void } = $props();
  const ctx = getChat();
  // Durée de la conversation et « Effacer mes messages » : la plus courte compte.
  const ephemeralSeconds = $derived(Math.min(roomSeconds ?? Infinity, core.settings?.myMessagesExpire ?? Infinity));
  const MAX = 4000;
  const MAX_FILES = 10;

  // Brouillon de cette conversation.
  const saved = drafts.get(ctx.channelId);
  const map: TokenMap = new Map(saved?.tokens);
  let text = $state(saved?.text ?? "");
  let files = $state.raw<LocalFile[]>(saved?.files ?? []);
  if (saved?.replyTo) ctx.replyTo = saved.replyTo;
  /** Trop gros pour la boîte aux lettres : seulement si les deux PC sont allumés. */
  const heavy = $derived(files.filter((f) => (f.size ?? 0) > (core.settings?.offlineFileMaxMb ?? 1024) * 1024 ** 2));
  const risky = $derived(files.filter((f) => mayHideData(f.name)));
  let ta = $state<HTMLTextAreaElement>();
  let root = $state<HTMLDivElement>();
  let box = $state<HTMLDivElement>();
  let emojiBtn = $state<HTMLButtonElement>();
  let plusBtn = $state<HTMLButtonElement>();
  let pickerOpen = $state(false);
  let stickerBtn = $state<HTMLButtonElement>();
  let stickersOpen = $state(false);
  /** Téléphone : panneau à la place du clavier. */
  let panel = $state<PanelKind | null>(null);
  const show = (k: PanelKind) => {
    if (panel === k || (panel && panel !== "more" && k !== "more")) {
      panel = null;
      if (k !== "more") ta?.focus();
      return;
    }
    panel = k;
    ta?.blur();
  };
  /** Identité séparée : mes autocollants n'y sont pas proposés. */
  const persona = $derived(!!(ctx.serverId ? core.server(ctx.serverId)?.separateIdentity : ctx.dm?.asIdentity));
  /** Lecture unique : ne vaut que pour le prochain message. */
  let once = $state(saved?.once ?? false);
  let lastTyping = 0;

  /** Longueur réellement envoyée, comptée comme le cœur : une mention pèse plus que le nom affiché. */
  const size = $derived([...encode(text.trim(), map)].length);

  const exempt = $derived(!!ctx.serverId && ctx.can("MANAGE_MESSAGES"));
  // Mode lent : compté depuis mon dernier message, comme le cœur. Rien à retenir en changeant de salon.
  const mine = $derived(slowmode > 0 && !exempt ? [...(core.channels[ctx.channelId]?.messages ?? [])].reverse().find((m) => core.isMe(m.authorId) && (m.kind === "default" || m.kind === "call")) : undefined);
  const cooldown = $derived(mine ? Math.min(slowmode, Math.max(0, Math.ceil((mine.createdAt + slowmode * 1000 - core.now) / 1000))) : 0);
  $effect(() => oncooldown?.(cooldown));

  const draft = (): Draft => ({ text, tokens: [...map], files, replyTo: ctx.replyTo, once });
  $effect(() => drafts.keep(ctx.channelId, draft()));
  $effect(() =>
    drafts.attach(ctx.channelId, (refused) => {
      const d = merge(refused, draft());
      for (const [k, v] of d.tokens) map.set(k, v);
      text = d.text;
      files = d.files;
      ctx.replyTo = d.replyTo;
      once = d.once;
      ta?.focus();
    }),
  );

  /** L'aperçu d'un fichier choisi par son chemin arrive un instant après lui. */
  const watch = (list: LocalFile[]) => list.forEach((f) => f.ready?.then((full) => (files = files.map((x) => (x.path === full.path ? full : x)))));
  watch(files);

  ctx.composer = {
    insert: (t: string) => {
      const id = /^<@([\w-]+)>/.exec(t)?.[1];
      if (!id) return insertAtCaret(t);
      const name = "@" + core.displayName(id, ctx.serverId);
      map.set(name, `<@${id}>`);
      insertAtCaret(name + " ");
    },
    focus: () => ta?.focus(),
    addFiles: (list) => {
      const fresh = list.filter((f) => !files.some((x) => x.path === f.path));
      const taken = fresh.slice(0, MAX_FILES - files.length);
      const left = fresh.slice(taken.length);
      if (left.length) {
        ui.toast("warning", `${MAX_FILES} fichiers au maximum par message : ${left.length > 1 ? `${left.length} fichiers n'ont pas été ajoutés` : `« ${left[0].name} » n'a pas été ajouté`}.`, 8000);
        left.forEach((f) => releaseFile(f.path));
      }
      files = [...files, ...taken];
      watch(taken);
      if (!vp.mobile) ta?.focus();
    },
  };

  // Taper sans avoir cliqué : la frappe va dans la zone de saisie, sauf si un champ, une fenêtre ou un menu l'attend.
  function typeAnywhere(e: KeyboardEvent) {
    if (!ta || !root || disabled || e.defaultPrevented || document.activeElement === ta) return;
    const shortcut = (e.ctrlKey || e.altKey || e.metaKey) && !e.getModifierState("AltGraph");
    const paste = e.ctrlKey && !e.altKey && e.key.toLowerCase() === "v";
    if (!paste && (shortcut || (e.key.length !== 1 && e.key !== "Dead"))) return;
    if (ui.modals.length || ui.contextMenu || document.querySelector("[aria-modal=true]")) return;
    const on = document.activeElement ?? document.body;
    if (on.closest("input, textarea, select, video, [contenteditable], [role=dialog], [role=menu], [role=slider]")) return;
    if (e.key === " " && on !== document.body) return; // Espace appuie sur le bouton
    // Un fil ouvert à côté a sa propre zone : elle reçoit la frappe si le focus est chez elle.
    const side = on.closest("aside");
    if (ctx.inPanel ? side !== root.closest("aside") : side?.querySelector(".composer")) return;
    ta.focus();
  }

  $effect(() => {
    if (!disabled && !vp.mobile) ta?.focus();
  });

  function insertAtCaret(t: string) {
    if (!ta) return;
    const start = ta.selectionStart ?? text.length;
    const end = ta.selectionEnd ?? text.length;
    text = text.slice(0, start) + t + text.slice(end);
    queueMicrotask(() => {
      if (!panel) ta!.focus(); // téléphone : le panneau d'émojis reste, sans clavier
      ta!.setSelectionRange(start + t.length, start + t.length);
      ta!.dispatchEvent(new Event("input"));
    });
  }

  function emoji(e: import("../../api/types").EmojiRef) {
    if (e.customId) {
      map.set(`:${e.name}:`, `<:${e.name}:${e.customId}>`);
      insertAtCaret(`:${e.name}: `);
    } else insertAtCaret(e.unicode ?? "");
  }

  /** Une zone de texte ne sait pas couper son invite avec « … » : on mesure. */
  let hint = $state(untrack(() => placeholder));
  $effect(() => {
    hint = placeholder;
    if (!vp.mobile || !ta) return;
    const g = document.createElement("canvas").getContext("2d")!;
    const fit = () => {
      if (!ta?.clientWidth) return;
      const cs = getComputedStyle(ta);
      g.font = `${cs.fontWeight} ${cs.fontSize} ${cs.fontFamily}`;
      let t = placeholder;
      while (t.length > 8 && g.measureText(t === placeholder ? t : t + "…").width > ta.clientWidth - 2) t = t.slice(0, -1);
      hint = t === placeholder ? t : t.trimEnd() + "…";
    };
    const ro = new ResizeObserver(fit);
    ro.observe(ta);
    void document.fonts.ready.then(fit);
    return () => ro.disconnect();
  });

  // ---------- Autocomplétion ----------
  type Sugg = { offer?: Offer; key: string; label: string; sub?: string; avatar?: string; emoji?: import("../../api/types").EmojiRef; channel?: boolean; insert: string; token?: string };
  let suggIndex = $state(0);
  let caret = $state(0);
  let dismissed = $state("");

  /** Commande de bot choisie : ses options s'affichent au-dessus. */
  let offer = $state<Offer | null>(null);
  const offers = $derived(bots.offers("slash", ctx.serverId, ctx.dm, (p) => ctx.can(p), core.parentOf(ctx.channelId)));

  const query = $derived.by(() => {
    const before = text.slice(0, caret);
    const c = /^\/([\p{L}\p{N}_ -]{0,64})$/u.exec(before);
    if (c && offers.length) return { kind: "command" as const, q: c[1], start: 0 };
    let m = /(?:^|\s)@([\p{L}\p{N}_.-]{0,32})$/u.exec(before);
    if (m) return { kind: "user" as const, q: m[1], start: caret - m[1].length - 1 };
    m = /(?:^|\s)#([\p{L}\p{N}_-]{0,32})$/u.exec(before);
    if (m && ctx.serverId) return { kind: "channel" as const, q: m[1], start: caret - m[1].length - 1 };
    m = /(?:^|\s):([\w+-]{2,32})$/.exec(before);
    if (m) return { kind: "emoji" as const, q: m[1], start: caret - m[1].length - 1 };
    return null;
  });

  const suggestions = $derived.by((): Sugg[] => {
    if (!query || dismissed === `${query.kind}:${query.start}`) return [];
    const q = fold(query.q);
    if (query.kind === "command") {
      return offers
        .filter((o) => fold(o.label).includes(q))
        .sort((a, b) => +fold(b.label).startsWith(q) - +fold(a.label).startsWith(q) || a.label.localeCompare(b.label))
        .slice(0, 12)
        .map((o) => ({ key: o.bot.userId + o.label, label: "/" + o.label, sub: `${o.description} · ${core.displayName(o.bot.userId, ctx.serverId)}`, avatar: core.avatarUrl(o.bot.userId, ctx.serverId), insert: "", offer: o }));
    }
    if (query.kind === "user") {
      const ids = ctx.serverId
        ? (core.server(ctx.serverId)?.members.map((m) => m.userId) ?? [])
        : ctx.dm
          ? [...new Set([...(core.dm(ctx.dm.id)?.memberIds ?? []), core.me!.userId])]
          : [];
      const out: Sugg[] = ids
        .filter((id) => fold(core.displayName(id, ctx.serverId) + " " + (core.user(id)?.username ?? core.me?.username ?? "")).includes(q))
        .slice(0, 10)
        .map((id) => {
          const d = core.displayName(id, ctx.serverId);
          return { key: id, label: d, sub: core.isMe(id) ? core.me?.username : core.user(id)?.username, avatar: core.avatarUrl(id), insert: `@${d} `, token: `<@${id}>` };
        });
      if (ctx.serverId && ctx.can("MENTION_EVERYONE")) {
        for (const k of ["everyone", "here"]) if (k.startsWith(q)) out.push({ key: k, label: "@" + k, sub: k === "everyone" ? "Notifier tous les membres de ce salon." : "Notifier les membres en ligne.", insert: `@${k} ` });
      }
      return out;
    }
    if (query.kind === "channel") {
      return (core.server(ctx.serverId)?.channels ?? [])
        .filter((c) => c.kind === "text" && fold(c.name).includes(q))
        .slice(0, 10)
        .map((c) => ({ key: c.id, label: c.name, channel: true, sub: core.server(ctx.serverId)?.categories.find((k) => k.id === c.categoryId)?.name, insert: `#${c.name} `, token: `<#${c.id}>` }));
    }
    const custom: Sugg[] = core.servers
      .flatMap((s) => s.emojis)
      .filter((e) => e.name.toLowerCase().includes(q))
      .slice(0, 5)
      .map((e) => ({ key: e.id, label: `:${e.name}:`, emoji: { customId: e.id, name: e.name }, insert: `:${e.name}: `, token: `<:${e.name}:${e.id}>` }));
    const uni: Sugg[] = searchEmojis(q, 10).map((e) => ({ key: e.char, label: `:${e.name}:`, emoji: { unicode: e.char, name: e.name }, insert: e.char + " " }));
    return [...custom, ...uni].slice(0, 12);
  });

  $effect(() => {
    suggestions.length;
    suggIndex = 0;
  });

  function accept(s: Sugg) {
    if (!query || !ta) return;
    if (s.offer) {
      text = "";
      caret = 0;
      offer = s.offer;
      return;
    }
    const before = text.slice(0, query.start);
    const after = text.slice(caret);
    text = before + s.insert + after;
    if (s.token) map.set(s.insert.trimEnd(), s.token);
    const pos = before.length + s.insert.length;
    queueMicrotask(() => {
      ta!.setSelectionRange(pos, pos);
      caret = pos;
      ta!.focus();
    });
  }

  // ---------- Envoi ----------
  async function send() {
    if (disabled) return;
    if (cooldown > 0 && !exempt) return;
    const raw = text.trim();
    if (!raw && !files.length) return;
    if (size > MAX) {
      ui.toast("warning", `Ton message dépasse ${MAX.toLocaleString("fr-FR")} caractères : raccourcis-le${canAttach ? " ou mets-le dans un fichier texte" : ""}.`);
      return;
    }
    haptic("envoi");
    const going = { ...draft(), text: raw };
    const replyMention = ctx.replyMention;
    const content = encode(raw, map);
    text = "";
    files = [];
    ctx.replyTo = null;
    once = false;
    map.clear();
    const m = await core.send(ctx.channelId, content, { replyTo: going.replyTo?.id, replyMention, filePaths: going.files.map((f) => f.path), once: going.once });
    if (!m) {
      if (core.ready) drafts.giveBack(ctx.channelId, going);
    } else if (isTauri) going.files.forEach((f) => releaseFile(f.path)); // (la démonstration les affiche encore)
  }

  async function sendSticker(stickerId: string, fromServerId?: string) {
    stickersOpen = false;
    if (cooldown > 0 && !exempt) return;
    const replyTo = ctx.replyTo;
    ctx.replyTo = null;
    try {
      await core.backend.sendSticker({ channelId: ctx.channelId, stickerId, fromServerId, replyTo: replyTo?.id });
    } catch (e) {
      ctx.replyTo = replyTo;
      ui.toast("error", errorText(e));
    }
    if (!vp.mobile) ta?.focus();
  }

  // ---------- Texte trop long ----------
  /** Le texte devient une pièce jointe : rien n'est coupé. */
  async function attachText(content: string): Promise<boolean> {
    if (files.length >= MAX_FILES) {
      ui.toast("warning", `Il y a déjà ${MAX_FILES} fichiers : retires-en un pour joindre ce texte.`);
      return false;
    }
    try {
      const bytes = new TextEncoder().encode(content);
      const path = await core.backend.stageFile({ name: "message.txt", bytes });
      ctx.composer?.addFiles([{ path, name: "message.txt", size: bytes.length, mime: "text/plain" }]);
      return true;
    } catch (err) {
      ui.toast("error", errorText(err));
      return false;
    }
  }
  async function textToFile() {
    const was = text;
    if (!(await attachText(was)) || text !== was) return;
    text = "";
    map.clear();
  }

  // ---------- Message vocal ----------
  let recording = $state(false);
  const canAttach = $derived(ctx.can("ATTACH_FILES"));

  function record() {
    if (core.call || call.joining) {
      ui.toast("info", "Ton micro sert à l'appel en cours. Quitte l'appel pour enregistrer un message vocal.");
      return;
    }
    if (cooldown > 0 && !exempt) return;
    pickerOpen = false;
    panel = null;
    recording = true;
  }
  /** Maintenir le micro : le bouton disparaît pendant l'enregistrement, mais les gestes d'un doigt restent à lui. */
  let held = $state<Held | null>(null);
  function hold(e: TouchEvent & { currentTarget: HTMLElement }) {
    if (e.touches.length > 1 || disabled) return;
    const el = e.currentTarget;
    const x0 = e.touches[0].clientX;
    let on = false;
    const wait = setTimeout(() => {
      on = true;
      record();
      if (recording) held = { dx: 0, end: "" };
    }, 220);
    const move = (m: TouchEvent) => {
      const dx = m.touches[0].clientX - x0;
      if (!on) {
        if (Math.abs(dx) > 12) clearTimeout(wait);
        return;
      }
      m.preventDefault();
      if (!held || held.end) return;
      held.dx = Math.min(0, dx);
      if (dx <= -CANCEL_PX) held.end = "cancel";
    };
    const up = (m: TouchEvent) => {
      clearTimeout(wait);
      el.removeEventListener("touchmove", move);
      el.removeEventListener("touchend", up);
      el.removeEventListener("touchcancel", up);
      if (!on) return;
      m.preventDefault(); // pas de clic en plus
      if (held && !held.end) held.end = m.type === "touchend" ? "send" : "free";
    };
    el.addEventListener("touchmove", move, { passive: false });
    el.addEventListener("touchend", up, { passive: false });
    el.addEventListener("touchcancel", up);
  }
  async function sendVoice(clip: Clip) {
    const [replyTo, single] = [ctx.replyTo?.id, once];
    const path = await core.backend.stageFile({ name: "message-vocal.ogg", bytes: clip.bytes });
    const m = await core.send(ctx.channelId, "", { replyTo, filePaths: [path], once: single, voice: { durationMs: Math.round(clip.durationMs), peaks: clip.peaks } });
    if (!m) throw new Error("Ton message vocal n'est pas parti. Il est encore là : réessaie.");
    ctx.replyTo = null;
    once = false;
  }
  function endRecording() {
    recording = false;
    held = null;
    if (!vp.mobile) queueMicrotask(() => ta?.focus());
  }

  function onKey(e: KeyboardEvent) {
    if (suggestions.length) {
      if (e.key === "ArrowDown" || e.key === "ArrowUp") {
        e.preventDefault();
        const n = suggestions.length;
        suggIndex = (suggIndex + (e.key === "ArrowDown" ? 1 : -1) + n) % n;
        return;
      }
      if (e.key === "Enter" || e.key === "Tab") {
        e.preventDefault();
        accept(suggestions[suggIndex]);
        return;
      }
      if (e.key === "Escape") {
        e.preventDefault();
        if (query) dismissed = `${query.kind}:${query.start}`;
        return;
      }
    }
    // Au clavier d'un téléphone, Entrée passe à la ligne ; le bouton envoie.
    if (e.key === "Enter" && !e.shiftKey && !e.isComposing && (!vp.mobile || e.ctrlKey)) {
      e.preventDefault();
      send();
    } else if (e.key === "Escape" && ctx.replyTo) {
      e.preventDefault();
      ctx.replyTo = null;
    } else if (e.key === "ArrowUp" && !text) {
      const list = core.channels[ctx.channelId]?.messages ?? [];
      const mine = [...list].reverse().find((m) => core.isMe(m.authorId) && editable(m));
      if (mine) {
        e.preventDefault();
        ctx.editing = mine.id;
      }
    }
  }

  function onInput() {
    caret = ta?.selectionStart ?? text.length;
    const now = Date.now();
    if (core.settings?.sendTyping !== false && text && now - lastTyping > 8000) {
      lastTyping = now;
      core.backend.setTyping({ channelId: ctx.channelId }).catch(() => {});
    }
  }

  async function onPaste(e: ClipboardEvent) {
    const items = Array.from(e.clipboardData?.files ?? []);
    if (!items.length) {
      // Un texte énorme figerait la zone de saisie : directement en fichier.
      const pasted = e.clipboardData?.getData("text/plain") ?? "";
      if (pasted.length <= 50_000 || !canAttach) return;
      e.preventDefault();
      if (await attachText(pasted)) ui.toast("info", "Ce texte est très long : il est joint en fichier.");
      return;
    }
    e.preventDefault();
    try {
      const paths = await core.backend.clipboardFiles();
      ctx.composer?.addFiles(paths.length ? paths.map(describePath) : await stageFiles(items));
    } catch (err) {
      ui.toast("error", errorText(err));
    }
  }

  async function pickFiles() {
    const paths = await core.backend.pickFiles({ multiple: true });
    if (paths.length) ctx.composer?.addFiles(paths.map(describePath));
  }

  function removeFile(f: LocalFile) {
    files = files.filter((x) => x !== f);
    releaseFile(f.path);
  }

  /** Photos prises ou choisies sur le téléphone. */
  async function addPhotos(list: File[]) {
    try {
      ctx.composer?.addFiles(await stageFiles(list));
      panel = null;
    } catch (err) {
      ui.toast("error", errorText(err));
    }
  }
  const mobileActions = $derived([
    { label: "Sondage", icon: ChartBar, onclick: () => ui.openModal(PollModal, { channelId: ctx.channelId }) },
    ...(ctx.serverId && !ctx.thread && ctx.can("CREATE_THREADS") ? [{ label: "Fil", icon: MessagesSquare, onclick: () => ui.openModal(CreateThreadModal, { message: null, channelId: ctx.channelId }) }] : []),
    { label: "Capsule", icon: LockKeyhole, onclick: () => ui.openModal(CapsuleModal, { channelId: ctx.channelId }) },
    ...(canAttach ? [{ label: "Fichiers", icon: Paperclip, onclick: () => void pickFiles().then(() => (panel = null)) }] : []),
  ]);
  const ready = $derived(!!text.trim() || files.length > 0);

  function plusMenu() {
    if (!plusBtn) return;
    const r = plusBtn.getBoundingClientRect();
    const items: import("../../state/ui.svelte").MenuItem[] = [{ label: "Envoyer un fichier", icon: Upload, onclick: pickFiles }];
    items.push({ label: "Créer un sondage", icon: ChartBar, onclick: () => ui.openModal(PollModal, { channelId: ctx.channelId }) });
    items.push({ label: "Capsule temporelle", icon: LockKeyhole, onclick: () => ui.openModal(CapsuleModal, { channelId: ctx.channelId }) });
    if (ctx.serverId && !ctx.thread && ctx.can("CREATE_THREADS")) {
      items.push({ label: "Créer un fil", icon: MessagesSquare, onclick: () => ui.openModal(CreateThreadModal, { message: null, channelId: ctx.channelId }) });
    }
    ui.contextMenu = { x: r.left, y: r.top - 8 - items.length * 40 - 16, items, label: "Plus d'options" };
  }
</script>

<svelte:window onkeydown={typeAnywhere} />

<div class="composer" class:disabled class:panelled={!!panel} bind:this={root}>
  {#if suggestions.length && query}
    <div class="auto" role="listbox" aria-label="Suggestions">
      <div class="atitle">
        {query.kind === "command" ? "Commandes" : query.kind === "user" ? "Membres" : query.kind === "channel" ? "Salons textuels" : `Émojis correspondant à :${query.q}`}
      </div>
      {#each suggestions as s, i (s.key)}
        <button type="button" role="option" aria-selected={i === suggIndex} class="arow" class:on={i === suggIndex} onmouseenter={() => (suggIndex = i)} onmousedown={(e) => e.preventDefault()} onclick={() => accept(s)}>
          {#if s.avatar}<Avatar src={s.avatar} size={24} />{:else if s.emoji}<EmojiGlyph emoji={s.emoji} size={22} />{:else if s.channel}<Hash size={18} />{:else}<AtSign size={18} />{/if}
          <span class="al">{s.label}</span>
          {#if s.sub}<span class="as">{s.sub}</span>{/if}
        </button>
      {/each}
    </div>
  {/if}

  {#if offer}
    {#key offer}<CommandBar {offer} channelId={ctx.channelId} serverId={ctx.serverId} dm={ctx.dm} onclose={() => ((offer = null), vp.mobile || queueMicrotask(() => ta?.focus()))} />{/key}
  {/if}

  <div class="box" bind:this={box}>
    {#if ctx.replyTo}
      {@const r = ctx.replyTo}
      <div class="replybar">
        <span>Réponse à <strong>{core.displayName(r.authorId, ctx.serverId)}</strong></span>
        <span class="grow"></span>
        {#if !core.isMe(r.authorId)}
          <button type="button" class="ping" class:on={ctx.replyMention} aria-pressed={ctx.replyMention} use:tooltip={ctx.replyMention ? "Cliquer pour ne pas mentionner l'auteur" : "Cliquer pour mentionner l'auteur"} onclick={() => (ctx.replyMention = !ctx.replyMention)}>
            <AtSign size={16} />{ctx.replyMention ? "ACTIVÉ" : "DÉSACTIVÉ"}
          </button>
        {/if}
        <button type="button" class="x" aria-label="Annuler la réponse" onclick={() => (ctx.replyTo = null)}><X size={16} /></button>
      </div>
    {/if}

    {#if once}
      <div class="replybar once">
        <NumberOne size={16} />
        <span class="grow"><strong>Lecture unique</strong> : s'ouvre une fois, puis s'efface. Rien n'empêche de photographier l'écran.</span>
        <button type="button" class="x" aria-label="Désactiver la lecture unique" onclick={() => (once = false)}><X size={16} /></button>
      </div>
    {/if}

    {#if size > MAX}
      <div class="replybar once" role="status">
        <FileText size={16} />
        <span class="grow">Ton message fait {size.toLocaleString("fr-FR")} caractères, {MAX.toLocaleString("fr-FR")} au maximum.</span>
        {#if canAttach}<Button size="sm" variant="secondary" onclick={textToFile}>Mettre dans un fichier texte</Button>{/if}
      </div>
    {/if}

    {#if files.length}
      <ul class="tray scroll-thin" aria-label="Pièces jointes">
        {#each files as f (f.path)}
          <li class="card">
            <div class="thumb">
              {#if f.previewUrl && f.mime.startsWith("image/")}
                <img src={f.previewUrl} alt="" />
              {:else}
                <FileIcon size={48} strokeWidth={1.25} />
              {/if}
            </div>
            <span class="fname ellipsis">{f.name}</span>
            <span class="fsize">{f.size ? fileSize(f.size) : ""}</span>
            <button type="button" class="rm" aria-label="Retirer {f.name}" use:tooltip={"Retirer la pièce jointe"} onclick={() => removeFile(f)}><Trash2 size={18} /></button>
          </li>
        {/each}
      </ul>
      {#if heavy.length}
        <p class="hidden-data">{heavy.length > 1 ? "Certains fichiers sont trop gros" : `« ${heavy[0].name} » est trop gros`} pour attendre sur un relais. Le message arrivera quand même, et le fichier suivra quand vous serez connectés en même temps.</p>
      {/if}
      {#if risky.length}
        <p class="hidden-data">{risky.length > 1 ? "Certains de ces fichiers peuvent" : `« ${risky[0].name} » peut`} contenir un nom, une date ou un lieu que l'appli ne sait pas effacer.</p>
      {/if}
    {/if}

    {#if recording}
      <VoiceRecorder {held} onsend={sendVoice} onclose={endRecording} />
    {:else}
    <div class="row">
      {#if vp.mobile}
        <button type="button" class={["plus", { open: panel === "more" }]} aria-label={panel === "more" ? "Fermer" : "Photos et actions"} aria-expanded={panel === "more"} {disabled} onclick={() => show("more")}><Plus size={24} /></button>
      {:else}
      <button type="button" class="plus" bind:this={plusBtn} aria-label="Plus d'options" {disabled} data-menu-trigger onclick={plusMenu}><Plus size={22} /></button>
      {/if}
      <textarea
        class="scroll"
        bind:this={ta}
        bind:value={text}
        use:autosize={{ max: 0.5, value: text }}
        rows="1"
        placeholder={hint}
        aria-label={placeholder}
        {disabled}
        onkeydown={onKey}
        oninput={onInput}
        onclick={() => (caret = ta?.selectionStart ?? 0)}
        onkeyup={(e) => !["ArrowUp", "ArrowDown", "Enter", "Tab"].includes(e.key) && (caret = ta?.selectionStart ?? 0)}
        onpaste={onPaste}
        onfocus={() => (panel = null)}
      ></textarea>
      <div class="tools">
        {#if vp.mobile}
          {#if size > MAX - 200}<span class="count tabular" class:over={size > MAX}>{(MAX - size).toLocaleString("fr-FR")}</span>{/if}
          {#if !text || once}<button type="button" class="tool" class:on={once} aria-label="Lecture unique" aria-pressed={once} {disabled} onclick={() => (once = !once)}><NumberOne size={24} /></button>{/if}
          <button type="button" class="tool" aria-label={panel && panel !== "more" ? "Clavier" : "Émojis et autocollants"} {disabled} onclick={() => show("emoji")}>{#if panel && panel !== "more"}<Keyboard size={24} />{:else}<Smile size={24} />{/if}</button>
          {#if ready || !canAttach}
            <!-- L'appui ne prend pas le focus : le clavier reste ouvert après l'envoi. -->
            <button type="button" class="send" aria-label="Envoyer" disabled={disabled || !ready || (cooldown > 0 && !exempt)} onmousedown={(e) => e.preventDefault()} onclick={send}><Send size={18} /></button>
          {:else}
            <button type="button" class="tool hold" aria-label="Enregistrer un message vocal" {disabled} ontouchstart={hold} oncontextmenu={(e) => e.preventDefault()} onclick={record}><Mic size={24} /></button>
          {/if}
        {:else}
        {#if Number.isFinite(ephemeralSeconds)}
          <span class="eph" use:tooltip={`Ce message sera effacé chez tout le monde après ${ephemeralLabel(ephemeralSeconds)}`}><Timer size={14} /> {ephemeralLabel(ephemeralSeconds)}</span>
        {/if}
        {#if size > MAX - 200}
          <span class="count tabular" class:over={size > MAX}>{(MAX - size).toLocaleString("fr-FR")}</span>
        {/if}
        <button type="button" class="tool" aria-label="Joindre un fichier" use:tooltip={"Joindre un fichier"} {disabled} onclick={pickFiles}><Paperclip size={22} /></button>
        <button type="button" class="tool" class:on={once} aria-label="Lecture unique" aria-pressed={once} use:tooltip={"Lecture unique"} {disabled} onclick={() => ((once = !once), ta?.focus())}><NumberOne size={22} /></button>
        <button type="button" class="tool" class:on={pickerOpen} bind:this={emojiBtn} aria-label="Sélectionner un emoji" use:tooltip={"Sélectionner un emoji"} {disabled} onclick={() => (pickerOpen = !pickerOpen)}><Smile size={22} /></button>
        {#if canAttach}
          <button type="button" class="tool" class:on={stickersOpen} bind:this={stickerBtn} aria-label="Autocollants" use:tooltip={"Autocollants"} {disabled} onclick={() => (stickersOpen = !stickersOpen)}><Sticker size={22} /></button>
        {/if}
        {#if canAttach && !text.trim() && !files.length}
          <button type="button" class="tool" aria-label="Enregistrer un message vocal" use:tooltip={"Message vocal"} {disabled} onclick={record}><Mic size={22} /></button>
        {/if}
        {/if}
      </div>
    </div>
    {/if}
  </div>
</div>

{#if panel}
  <ComposerPanel
    bind:kind={panel}
    serverId={ctx.serverId}
    {persona}
    stickers={canAttach}
    actions={mobileActions}
    onphotos={canAttach ? addPhotos : undefined}
    onpaths={(p) => (ctx.composer?.addFiles(p.map(describePath)), (panel = null))}
    onsticker={(id, from) => ((panel = null), void sendSticker(id, from))}
    onemoji={emoji}
    onclose={() => (panel = null)}
  />
{/if}

{#if stickersOpen}
  <Popout anchor={stickerBtn} side="top" align="end" gap={16} label="Autocollants" onclose={() => (stickersOpen = false)}>
    <StickerPicker serverId={ctx.serverId} {persona} onpick={sendSticker} onadd={() => (stickersOpen = false)} />
  </Popout>
{/if}

{#if pickerOpen}
  <Popout anchor={emojiBtn} side="top" align="end" gap={16} label="Sélecteur d'emojis" onclose={() => (pickerOpen = false)}>
    <EmojiPicker
      serverId={ctx.serverId}
      onpick={(e, keep) => {
        emoji(e);
        if (!keep) pickerOpen = false;
      }}
    />
  </Popout>
{/if}

<style>
  /* ---------- Téléphone : barre flottante (57 px, à 16 px des bords) ---------- */
  :global([data-mobile]) .composer {
    padding: 0 16px max(10px, var(--safe-b));
  }
  :global([data-mobile]) .composer.panelled {
    padding-bottom: 10px;
  }
  :global([data-mobile]) .box {
    border-radius: 20px;
    background: var(--m-composer);
    border-color: var(--m-composer-line);
    overflow: hidden;
  }
  :global([data-mobile]) .row {
    min-height: 55px;
  }
  :global([data-mobile]) .plus {
    align-self: flex-end;
    width: 52px;
    height: calc(33px + 22px * var(--font-scale));
    padding-left: 4px;
  }
  .plus :global(svg) {
    transition: transform var(--t-mid) var(--ease);
  }
  .plus.open {
    color: var(--text-strong);
  }
  .plus.open :global(svg) {
    transform: rotate(45deg);
  }
  :global([data-mobile]) textarea {
    padding: 17px 0 16px;
    line-height: calc(22px * var(--font-scale));
    max-height: 30vh;
  }
  :global([data-mobile]) textarea:placeholder-shown {
    text-overflow: ellipsis;
  }
  :global([data-mobile]) .tools {
    align-self: flex-end;
    height: calc(33px + 22px * var(--font-scale));
    padding-right: 7px;
  }
  :global([data-mobile]) .tool {
    width: 42px;
    height: 48px;
  }
  .hold {
    touch-action: none;
    user-select: none;
  }
  .send {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 36px;
    height: 36px;
    margin: 0 4px 0 2px;
    border-radius: 50%;
    background: var(--accent);
    color: var(--white);
  }
  .send:active {
    background: var(--accent-active);
  }
  .send:disabled {
    opacity: 0.4;
  }
  :global([data-mobile]) .auto {
    left: 16px;
    right: 16px;
    bottom: calc(100% + 8px);
    max-height: min(300px, 40vh);
    border-radius: var(--m-r);
  }
  :global([data-mobile]) .arow {
    height: 44px;
  }
  :global([data-mobile]) .replybar {
    min-height: 44px;
  }
  :global([data-mobile]) .x {
    padding: 14px;
    margin: -14px -6px -14px -8px;
  }
  :global([data-mobile]) .ping {
    height: 44px;
  }
  :global([data-mobile]) .tray {
    gap: 12px;
    padding: 12px;
  }
  :global([data-mobile]) .card {
    width: 128px;
  }
  :global([data-mobile]) .thumb {
    height: 96px;
  }
  :global([data-mobile]) .rm {
    top: 0;
    right: 0;
    width: 40px;
    height: 40px;
  }
  .composer {
    position: relative;
    flex: none;
    padding: 0 8px 8px;
  }
  .box {
    border-radius: var(--r-8);
    background: var(--bg-input);
    border: 1px solid var(--line-input);
  }
  .disabled .box {
    opacity: 0.6;
  }
  .row {
    display: flex;
    align-items: flex-start;
    min-height: 56px;
  }
  .plus {
    flex: none;
    width: 56px;
    height: 56px;
    display: flex;
    align-items: center;
    justify-content: center;
    color: var(--interactive-normal);
  }
  .plus:hover:not(:disabled) {
    color: var(--interactive-hover);
  }
  textarea {
    flex: 1;
    min-width: 0;
    resize: none;
    border: 0;
    outline: none;
    background: transparent;
    padding: 17px 0;
    font-size: var(--fs-16);
    line-height: calc(22px * var(--font-scale));
    color: var(--text-normal);
    max-height: 50vh;
  }
  textarea::placeholder {
    color: var(--text-placeholder);
  }
  textarea:placeholder-shown {
    white-space: nowrap;
    overflow: hidden;
  }
  .tools {
    flex: none;
    display: flex;
    align-items: center;
    height: 56px;
    padding-right: 8px;
  }
  .tool {
    width: 40px;
    height: 40px;
    display: flex;
    align-items: center;
    justify-content: center;
    border-radius: var(--r-8);
    color: var(--interactive-normal);
  }
  .tool:hover:not(:disabled),
  .tool.on {
    color: var(--interactive-hover);
  }
  .eph {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    height: 24px;
    padding: 0 8px;
    margin-right: 4px;
    border-radius: 12px;
    background: var(--bg-tab-selected);
    font-size: var(--fs-12);
    font-weight: 500;
    color: var(--text-normal);
  }
  .count {
    font-size: var(--fs-12);
    color: var(--text-muted);
    margin: 0 6px;
  }
  .count.over {
    color: var(--danger-text);
  }
  .replybar {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 36px;
    padding: 0 8px 0 16px;
    border-bottom: 1px solid var(--line-input);
    font-size: var(--fs-14);
    color: var(--text-muted);
  }
  .replybar.once {
    height: auto;
    min-height: 36px;
    padding-block: 8px;
    line-height: calc(18px * var(--font-scale));
  }
  .replybar :global(svg) {
    flex: none;
  }
  .replybar strong {
    font-weight: 600;
    color: var(--text-normal);
  }
  .grow {
    flex: 1;
  }
  .ping {
    display: inline-flex;
    align-items: center;
    gap: 2px;
    font-size: var(--fs-12);
    font-weight: 700;
    color: var(--text-muted);
  }
  .ping.on {
    color: var(--accent-text);
  }
  .x {
    display: flex;
    color: var(--interactive-normal);
    border-radius: 50%;
  }
  .x:hover {
    color: var(--interactive-hover);
  }
  .tray {
    display: flex;
    gap: 24px;
    padding: 20px 12px 10px;
    overflow-x: auto;
    border-bottom: 1px solid var(--line-input);
  }
  .card {
    position: relative;
    flex: none;
    width: 200px;
    padding: 8px;
    border-radius: var(--r-8);
    background: var(--bg-card);
    border: 1px solid var(--line-menu);
    display: flex;
    flex-direction: column;
  }
  .thumb {
    height: 140px;
    border-radius: var(--r-4);
    display: flex;
    align-items: center;
    justify-content: center;
    overflow: hidden;
    color: var(--accent-text);
    background: var(--bg-hover);
  }
  .thumb img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .hidden-data {
    padding: 8px 12px 0;
    font-size: var(--fs-12);
    color: var(--warning);
    overflow-wrap: anywhere;
  }
  .fname {
    margin-top: 8px;
    font-size: var(--fs-14);
    color: var(--text-normal);
  }
  .fsize {
    font-size: var(--fs-12);
    color: var(--text-muted);
  }
  .rm {
    position: absolute;
    top: -12px;
    right: -12px;
    width: 32px;
    height: 32px;
    border-radius: var(--r-8);
    background: var(--bg-elevated);
    border: 1px solid var(--line-menu);
    color: var(--danger);
    display: flex;
    align-items: center;
    justify-content: center;
  }
  .rm:hover {
    background: var(--danger-strong);
    color: var(--white);
  }
  .auto {
    position: absolute;
    left: 8px;
    right: 8px;
    bottom: calc(100% + 0px);
    z-index: 5;
    max-height: 420px;
    overflow-y: auto;
    padding: 8px;
    border-radius: var(--r-8);
    background: var(--bg-elevated);
    border: 1px solid var(--line-menu);
    box-shadow: var(--shadow-high);
  }
  .atitle {
    padding: 4px 8px 8px;
    font-size: var(--fs-12);
    font-weight: 600;
    color: var(--text-muted);
  }
  .arow {
    display: flex;
    align-items: center;
    gap: 10px;
    width: 100%;
    height: 40px;
    padding: 0 8px;
    border-radius: var(--r-4);
    color: var(--interactive-normal);
    text-align: left;
  }
  .arow.on {
    background: var(--bg-menu-hover);
    color: var(--text-strong);
  }
  .al {
    font-size: var(--fs-16);
    font-weight: 500;
    color: var(--text-normal);
    flex: none;
    max-width: 70%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .as {
    margin-left: auto;
    font-size: var(--fs-14);
    color: var(--text-muted);
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>
