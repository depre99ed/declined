/** Déplace l'élément à la fin de <body> (popouts, menus, info-bulles au-dessus de tout). */
export function portal(node: HTMLElement) {
  document.body.appendChild(node);
  return {
    destroy() {
      node.remove();
    },
  };
}
