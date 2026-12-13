// The page's start: the real hooks, and nothing else.
import { start } from "./app.mjs";
import { realHooks } from "./real.mjs";

window.psitube = start(document.getElementById("root"), await realHooks());
