// Lit les traces du banc et mesure ce qu'on entend vraiment, avec le tampon de gigue de l'appli.
//   node lecture.ts traces.json [chemin de jitter.ts]
import { readFileSync } from "node:fs";
import { pathToFileURL } from "node:url";
import { resolve } from "node:path";

const [file, path = new URL("../../app/ui/src/lib/call/jitter.ts", import.meta.url).pathname.replace(/^\/(\w:)/, "$1")] = process.argv.slice(2);
const { JitterBuffer } = await import(pathToFileURL(resolve(path)).href);

const FRAME = 20;
type Arrival = [seq: number, sent: number, at: number, copies: number, start: boolean, end: boolean];

/** Rejoue la lecture au pas de 1 ms (battement de la file toutes les 10 ms, comme le worklet). */
function listen(audio: Arrival[], until: number) {
  const jb = new JitterBuffer();
  const q = [...audio].sort((a, b) => a[2] - b[2]);
  const played: { seq: number; at: number; lag: number }[] = [];
  let buf = 0;
  let i = 0;
  let masked = 0;
  const run = (t: number, list: { kind: string; ms?: number; packet?: { seq: number; ts: number } }[]) => {
    for (const a of list) {
      if (a.kind === "frame") played.push({ seq: a.packet!.seq, at: t + buf, lag: t + buf - a.packet!.ts });
      if (a.kind === "conceal") masked++;
      buf += a.kind === "silence" ? a.ms! : a.kind === "frame" ? ((a as { ms?: number }).ms ?? FRAME) : FRAME;
    }
  };
  for (let t = 0; t < until; t++) {
    while (i < q.length && q[i][2] <= t) {
      const [seq, ts, , k, start, end] = q[i++];
      const p = (d: number) => ({ seq: (seq - d) & 0xffff, ts: ts - d * FRAME, start: d === 0 && start, end: d === 0 && end, level: 100, data: new Uint8Array(1) });
      for (let d = k; d > 0; d--) run(t, jb.push(p(d), t, buf, true));
      run(t, jb.push(p(0), t, buf));
    }
    if (t % 10 === 0) run(t, jb.tick(t, buf));
    buf = Math.max(0, buf - (jb.rate ?? 1));
  }
  return { played, masked };
}

const pct = (v: number[], p: number) => Math.round([...v].sort((a, b) => a - b)[Math.floor(v.length * p)] ?? 0);
const rows: Record<string, unknown>[] = [];
for (const r of JSON.parse(readFileSync(file, "utf8"))) {
  // Trames émises : 200 toutes les 230 (4 s de voix, 0,6 s de silence).
  const total = Math.floor(r.duree / 20 / 230) * 200 + Math.min(200, Math.floor(r.duree / 20) % 230);
  const { played, masked } = listen(r.audio, r.duree + 500);
  const at = new Map(played.map((p) => [p.seq, p]));
  let cuts = 0;
  let missing = 0;
  let run = 0;
  let prev: { at: number } | null = null;
  // Les trames émises pendant une coupure du réseau sont comptées à part.
  const [c0, c1] = r.coupure ? [r.coupure[0] - 100, r.coupure[0] + r.coupure[1] + 100] : [-1, -1];
  let counted = 0;
  for (let s = 0; s < total; s++) {
    const sent = (Math.floor(s / 200) * 230 + (s % 200)) * 20;
    if (sent > c0 && sent < c1) {
      run = 0;
      prev = null;
      continue;
    }
    counted++;
    const p = at.get(s);
    if (s % 200 === 0) prev = null;
    if (!p) {
      missing++;
      run++;
      continue;
    }
    // Trou à l'oreille : 40 ms ou plus sans vraie voix entre deux trames d'une même phrase.
    if (prev && p.at - prev.at - FRAME >= 38) cuts++;
    else if (run >= 2) cuts++;
    run = 0;
    prev = p;
  }
  const lag = played.filter((p) => p.at < c0 || p.at > c1 + 3000).map((p) => p.lag);
  rows.push({
    cas: r.cas, mode: r.mode === "voix" ? "voix" : "tout",
    "voix manquante %": +((missing / counted) * 100).toFixed(1), "coupures/min": +((cuts / counted) * 3000).toFixed(1), masquées: masked,
    "retard voix ms": pct(lag, 0.5), "p95": pct(lag, 0.95),
    ...(r.video.camera && { "caméra i/s": r.video.camera.ips, "gel cam %": r.video.camera.gel }),
    ...(r.video.ecran && { "écran i/s": r.video.ecran.ips, "gel écran %": r.video.ecran.gel, "retard écran": r.video.ecran.retard50, "é.p95": r.video.ecran.retard95, "aband.": r.video.ecran.abandons, "sautées": r.sautees }),
    ...(r.coupure && { "reprise voix": r.repriseVoix, "reprise image": r.repriseImage }),
    kbps: r.reseau.kbps, "PC occupé ms": r.reseau.occupe, ...(r.coupee && { coupee: r.coupee }),
  });
}
if (process.argv.includes("--json")) console.log(JSON.stringify(rows));
else for (const m of ["voix", "tout"]) {
  const l = rows.filter((r) => r.mode === m).map(({ mode, ...r }) => r);
  if (l.length) console.log(`\n${m === "voix" ? "Voix seule" : "Voix + caméra + écran"}`), console.table(l);
}
