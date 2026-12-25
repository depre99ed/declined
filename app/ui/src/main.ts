import "./styles/fonts.css";
import "./styles/tokens.css";
import "./styles/base.css";
import "./styles/mobile.css";
import "./styles/mobile-settings.css";
import { mount } from "svelte";
import App from "./App.svelte";
import { setupDrops } from "./lib/util/drop";
import { setupWindowDrag } from "./lib/util/dragWindow";
import { setupViewport } from "./lib/state/viewport.svelte";
import { setupLongPress } from "./lib/actions/longPress";
import { setupHaptics } from "./lib/util/haptics";
import { setupInsets } from "./lib/util/insets";
import { isPhone } from "./lib/util/platform";

setupDrops();
setupWindowDrag();
setupViewport(); // avant le premier affichage : téléphone ou PC
setupLongPress();
setupHaptics();
setupInsets();
if (isPhone) document.documentElement.spellcheck = false; // le correcteur d'Android est une autre appli : il lirait chaque message

const app = mount(App, { target: document.getElementById("app")! });

export default app;
