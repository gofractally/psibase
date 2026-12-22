// THE REAL PAGE, on the live hooks: see live.ts (and app.ts, which the mock has too).
import { hooks } from "#hooks";

import { mountLive } from "./live";

mountLive(document.getElementById("page")!, hooks);
