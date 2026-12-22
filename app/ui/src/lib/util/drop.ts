// Glisser-déposer dans l'appli Windows. Le dépôt natif de Tauri donne les vrais chemins des fichiers (donc aucune
// limite de taille), mais il coupe le glisser-déposer des pages. On rejoue donc les deux ici, en événements
// ordinaires (dragenter, dragover, drop…) : les écrans n'ont pas à savoir où ils tournent.
import { isTauri } from "../api";
import { describePath, type LocalFile } from "./files";
import { stageFiles } from "./stage";

/** Fichier de remplacement rendu à l'écran → chemin réel. */
const real = new WeakMap<File, string>();

/** Chemin réel d'un fichier déposé depuis Windows. */
export const pathOf = (f: File) => real.get(f);

/** Fichiers d'un événement « drop », prêts pour la zone de saisie. */
export async function droppedFiles(files: File[]): Promise<LocalFile[]> {
  const paths = files.map((f) => real.get(f));
  return paths.every((p) => p !== undefined) ? paths.map((p) => describePath(p!)) : stageFiles(files);
}

/** Promène des événements de glisser sur ce qui se trouve sous un point. */
class Tour {
  private over: Element | null = null;
  private wanted = false;
  constructor(private data: DataTransfer) {}
  fire(type: string, to: EventTarget, x: number, y: number): boolean {
    return !to.dispatchEvent(new DragEvent(type, { bubbles: true, cancelable: true, composed: true, clientX: x, clientY: y, dataTransfer: this.data }));
  }
  move(x: number, y: number) {
    const el = document.elementFromPoint(x, y);
    if (el !== this.over) {
      const before = this.over;
      this.over = el;
      if (el) this.fire("dragenter", el, x, y);
      if (before?.isConnected) this.fire("dragleave", before, x, y);
    }
    this.wanted = !!el && this.fire("dragover", el, x, y);
  }
  /** `data` : contenu définitif, connu seulement au moment de lâcher. */
  drop(x: number, y: number, data = this.data) {
    this.data = data;
    if (this.over && this.wanted) this.fire("drop", this.over, x, y);
    else this.leave(x, y);
    this.over = null;
  }
  leave(x = 0, y = 0) {
    if (this.over?.isConnected) this.fire("dragleave", this.over, x, y);
    this.over = null;
  }
}

function fromPaths(paths: string[]): DataTransfer {
  const d = new DataTransfer();
  for (const p of paths) {
    const f = new File([], p.split(/[\\/]/).pop() || p);
    d.items.add(f);
  }
  // La liste rend ses propres objets : ce sont eux que l'écran recevra.
  Array.from(d.files).forEach((f, i) => real.set(f, paths[i]));
  return d;
}

/** Fichiers venus de Windows. */
async function watchFiles() {
  const { getCurrentWebview } = await import("@tauri-apps/api/webview");
  let tour: Tour | null = null;
  await getCurrentWebview().onDragDropEvent(({ payload: p }) => {
    if (p.type === "leave") {
      tour?.leave();
      tour = null;
      return;
    }
    const [x, y] = [p.position.x / devicePixelRatio, p.position.y / devicePixelRatio];
    tour ??= new Tour(fromPaths(p.type === "over" ? ["fichier"] : p.paths));
    tour.move(x, y);
    if (p.type !== "drop") return;
    tour.drop(x, y, fromPaths(p.paths));
    tour = null;
  });
}

/** Éléments de l'appli qu'on déplace : salons, serveurs, rôles. */
function watchElements() {
  window.addEventListener(
    "dragstart",
    (start) => {
      if (!start.isTrusted) return;
      const src = (start.target as Element | null)?.closest?.<HTMLElement>("[draggable=true]");
      start.preventDefault();
      start.stopImmediatePropagation();
      if (!src) return;
      const tour = new Tour(new DataTransfer());
      if (tour.fire("dragstart", src, start.clientX, start.clientY)) return;
      const box = src.getBoundingClientRect();
      const ghost = src.cloneNode(true) as HTMLElement;
      ghost.removeAttribute("id");
      ghost.setAttribute("aria-hidden", "true");
      Object.assign(ghost.style, { position: "fixed", left: "0", top: "0", margin: "0", width: `${box.width}px`, height: `${box.height}px`, opacity: "0.7", pointerEvents: "none", zIndex: "2147483647", transition: "none" });
      const place = (e: { clientX: number; clientY: number }) => (ghost.style.transform = `translate(${box.x + e.clientX - start.clientX}px, ${box.y + e.clientY - start.clientY}px)`);
      place(start);
      document.body.append(ghost);
      const end = (e?: PointerEvent) => {
        off.abort();
        ghost.remove();
        if (e) tour.drop(e.clientX, e.clientY);
        else tour.leave();
        if (src.isConnected) tour.fire("dragend", src, e?.clientX ?? 0, e?.clientY ?? 0);
        // Le clic qui suit le relâchement ne doit pas ouvrir ce qu'on vient de déplacer.
        const swallow = (c: Event) => (c.stopPropagation(), c.preventDefault());
        window.addEventListener("click", swallow, { capture: true, once: true });
        setTimeout(() => window.removeEventListener("click", swallow, { capture: true }), 0);
      };
      const off = new AbortController();
      const on = { signal: off.signal, capture: true };
      window.addEventListener("pointermove", (e) => (e.buttons & 1 ? (place(e), tour.move(e.clientX, e.clientY)) : end()), on);
      window.addEventListener("pointerup", end, on);
      window.addEventListener("pointercancel", () => end(), on);
      window.addEventListener("blur", () => end(), on);
      window.addEventListener("keydown", (e) => e.key === "Escape" && (e.stopPropagation(), end()), on);
    },
    { capture: true },
  );
}

export function setupDrops(): void {
  // Un fichier lâché hors d'une zone prévue ne doit pas remplacer l'appli par son contenu.
  for (const t of ["dragover", "drop"] as const)
    window.addEventListener(t, (e) => {
      if (e.isTrusted && !e.defaultPrevented && Array.from(e.dataTransfer?.types ?? []).includes("Files")) e.preventDefault();
    });
  if (!isTauri) return;
  watchElements();
  void watchFiles();
}
