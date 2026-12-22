/** Hauteur automatique d'une zone de texte. `value` : son contenu, pour suivre aussi ce que l'appli y change (envoi, brouillon, emoji). */
export function autosize(node: HTMLTextAreaElement, options: { max: number; value: string }) {
  let max = options.max;
  const resize = () => {
    node.style.height = "auto";
    const limit = window.innerHeight * max;
    node.style.height = `${Math.min(node.scrollHeight, limit)}px`;
    node.style.overflowY = node.scrollHeight > limit ? "auto" : "hidden";
  };
  node.addEventListener("input", resize);
  window.addEventListener("resize", resize);
  queueMicrotask(resize);
  return {
    update(o: { max: number; value: string }) {
      max = o.max;
      queueMicrotask(resize); // le nouveau texte est peut-être posé juste après
    },
    destroy() {
      node.removeEventListener("input", resize);
      window.removeEventListener("resize", resize);
    },
  };
}
