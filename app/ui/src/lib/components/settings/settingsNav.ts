// Aller d'une page des paramètres à une autre sans fermer la fenêtre.
import { getContext, setContext } from "svelte";
import type { PageId } from "./pages";
export type Goto = (page: PageId, section?: string) => void;
const KEY = Symbol("settings-nav");
export const setGoto = (g: Goto) => setContext(KEY, g);
export const getGoto = () => getContext<Goto>(KEY);
