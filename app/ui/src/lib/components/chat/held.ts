/** Micro maintenu au doigt : déplacement, puis ce que la personne a voulu. */
export interface Held {
  dx: number;
  end: "" | "send" | "cancel" | "free";
}
/** Glissé d'autant vers la gauche : annulé. */
export const CANCEL_PX = 96;
