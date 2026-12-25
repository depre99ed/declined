"""« Voix modifiée » dans un vrai AudioWorklet : Chrome sans fenêtre et muet, rendu hors ligne.

    python outils/voix-mesures/worklet.py

Aucun son, aucun micro. Le module est servi par un petit serveur qui n'écoute que sur 127.0.0.1.
Mesure, par mode : la charge (temps de rendu de 60 s, moins le même rendu sans le module) et le retard
(centre d'énergie d'une salve de 100 ms, à l'entrée et à la sortie).
"""
import functools
import http.server
import pathlib
import threading
from playwright.sync_api import sync_playwright

VOICE = pathlib.Path(__file__).resolve().parents[2] / "app/ui/src/lib/call/worklets/voice.js"

JS = """async (mode) => {
  const RATE = 48000, SECONDS = 60, ONSET = RATE;
  const ctx = new OfflineAudioContext(1, RATE * SECONDS, RATE);
  await ctx.audioWorklet.addModule("/voice.js");
  // Silence, puis une « voix » : impulsions à 130 Hz dans un peu de bruit.
  const b = ctx.createBuffer(1, RATE * SECONDS, RATE), x = b.getChannelData(0);
  let seed = 1, y1 = 0, y2 = 0;
  const r = Math.exp(-Math.PI * 200 / RATE), a1 = 2 * r * Math.cos(2 * Math.PI * 700 / RATE);
  // Une salve de 100 ms, un silence, puis le signal continu.
  for (let i = ONSET; i < x.length; i++) {
    if (i >= ONSET + 4800 && i < 2 * RATE) continue;
    seed = (seed * 48271) % 2147483647;
    const y = (i % 369 === 0 ? 0.3 : 0) + (seed / 2147483647 - 0.5) * 0.05 + a1 * y1 - r * r * y2;
    y2 = y1; y1 = y; x[i] = 0.08 * y;
  }
  const src = ctx.createBufferSource();
  src.buffer = b;
  let failed = false;
  if (mode) {
    const node = new AudioWorkletNode(ctx, "declined-voice", { outputChannelCount: [1], channelCount: 1, channelCountMode: "explicit", processorOptions: { mode } });
    node.onprocessorerror = () => (failed = true);
    src.connect(node).connect(ctx.destination);
  } else src.connect(ctx.destination);
  src.start();
  const t = performance.now();
  const out = (await ctx.startRendering()).getChannelData(0);
  const ms = performance.now() - t;
  let early = 0, peak = 0, bad = 0;
  for (let i = 0; i < out.length; i++) {
    const v = Math.abs(out[i]);
    if (!Number.isFinite(v)) bad++;
    else if (v > peak) peak = v;
    if (i < ONSET) early = Math.max(early, v);
  }
  // Retard : écart entre le centre d'énergie de la salve à l'entrée et à la sortie.
  const centre = (z) => {
    let e = 0, m = 0;
    for (let i = ONSET; i < ONSET + 12000; i++) { e += z[i] * z[i]; m += i * z[i] * z[i]; }
    return m / e;
  };
  return { ms, latency: (centre(out) - centre(x)) / 48, early, peak, bad, failed };
}"""


class Server(http.server.SimpleHTTPRequestHandler):
    extensions_map = {".js": "text/javascript"}

    def log_message(self, *args):
        pass


def main():
    handler = functools.partial(Server, directory=str(VOICE.parent))
    with http.server.ThreadingHTTPServer(("127.0.0.1", 0), handler) as server, sync_playwright() as p:
        threading.Thread(target=server.serve_forever, daemon=True).start()
        br = p.chromium.launch(channel="chrome", headless=True, args=["--mute-audio"])
        pg = br.new_page()
        pg.goto(f"http://127.0.0.1:{server.server_address[1]}/")
        base = min(pg.evaluate(JS, None)["ms"] for _ in range(3))
        ok = True
        for mode in ["very_low", "low", "high", "very_high", "report"]:
            runs = [pg.evaluate(JS, mode) for _ in range(3)]
            r = min(runs, key=lambda r: r["ms"])
            load = (r["ms"] - base) / 60_000 * 100
            good = not r["failed"] and not r["bad"] and r["early"] == 0 and 0 < r["latency"] <= 40 and load < 5
            ok &= good
            print(f"{'OK ' if good else 'NON'} {mode:9} charge {load:4.1f} % d'un cœur, retard {r['latency']:.1f} ms, crête {r['peak']:.2f}")
        br.close()
        server.shutdown()
    raise SystemExit(0 if ok else 1)


if __name__ == "__main__":
    main()
