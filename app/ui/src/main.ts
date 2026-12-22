import "./styles/fonts.css";
import "./styles/tokens.css";
import "./styles/base.css";
import { mount } from "svelte";
import App from "./App.svelte";
import { setupDrops } from "./lib/util/drop";
import { setupWindowDrag } from "./lib/util/dragWindow";

setupDrops();
setupWindowDrag();

const app = mount(App, { target: document.getElementById("app")! });

export default app;
