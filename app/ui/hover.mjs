// Survol : les règles « :hover » ne valent que là où l'on survole vraiment (souris). Au doigt, Chrome laisserait sinon
// l'aspect survolé sur le dernier élément touché. Sur PC, rien ne change.
/** Greffon PostCSS, voir vite.config.ts. */
export const hoverOnly = () => ({
  postcssPlugin: "survol",
  Once(root, { atRule }) {
    root.walkRules(/:hover/, (rule) => {
      if (rule.parent?.type === "atrule" && /keyframes|hover/.test(rule.parent.name + rule.parent.params)) return;
      const hovering = (s) => /:hover/.test(s.replace(/:not\([^)]*\)/g, ""));
      const on = rule.selectors.filter(hovering);
      if (!on.length) return;
      const off = rule.selectors.filter((s) => !hovering(s));
      const media = atRule({ name: "media", params: "(hover: hover)" });
      media.append(rule.clone({ selectors: on }));
      rule.after(media);
      if (off.length) rule.selectors = off;
      else rule.remove();
    });
  },
});
hoverOnly.postcss = true;
