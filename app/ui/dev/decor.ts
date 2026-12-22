// Planche contact : outil de développement, hors du build (seul index.html est construit).
import "@fontsource/noto-sans/latin-400.css";
import "@fontsource/noto-sans/latin-500.css";
import "@fontsource/noto-sans/latin-600.css";
import "../src/styles/tokens.css";
import "../src/styles/base.css";
import { mount } from "svelte";
import Sheet from "./DecorSheet.svelte";
mount(Sheet, { target: document.getElementById("app")! });
