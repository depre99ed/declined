// Première image d'une animation, peinte une fois sur un canvas (cadrage « cover »).
export function still(canvas: HTMLCanvasElement, url: string) {
  let live = true;
  const paint = (src: string) => {
    const img = new Image();
    img.onload = () => {
      const c = canvas.getContext("2d");
      if (!live || !c || !img.naturalWidth) return;
      const k = Math.max(canvas.width / img.naturalWidth, canvas.height / img.naturalHeight);
      const [w, h] = [img.naturalWidth * k, img.naturalHeight * k];
      c.clearRect(0, 0, canvas.width, canvas.height);
      c.drawImage(img, (canvas.width - w) / 2, (canvas.height - h) / 2, w, h);
    };
    img.src = src;
  };
  paint(url);
  return {
    update: paint,
    destroy: () => void (live = false),
  };
}
/** Image d'une animation, entière dans le canvas (autocollants). */
export function stillFit(canvas: HTMLCanvasElement, url: string) {
  let live = true;
  const paint = (src: string) => {
    const img = new Image();
    img.onload = () => {
      const c = canvas.getContext("2d");
      if (!live || !c || !img.naturalWidth) return;
      const k = Math.min(canvas.width / img.naturalWidth, canvas.height / img.naturalHeight);
      const [w, h] = [img.naturalWidth * k, img.naturalHeight * k];
      c.clearRect(0, 0, canvas.width, canvas.height);
      c.drawImage(img, (canvas.width - w) / 2, (canvas.height - h) / 2, w, h);
    };
    img.src = src;
  };
  paint(url);
  return {
    update: paint,
    destroy: () => void (live = false),
  };
}
/** Le cœur marque ainsi les avatars et bannières qui bougent. */
export const isAnimated = (url: string | null | undefined): boolean => !!url?.endsWith("#anim");
