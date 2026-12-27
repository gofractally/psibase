// THE WAYS OUT OF THE MANAGE STEP (manage.ts `render`): back to the app the page was opened for, and home to the
// network. Which of them are shown is decided here, apart from the page, so that a test holds it.
import { DOCK_APP } from "../host/origin";

/** A way out: its words, and where it leads. "app": the app this page was opened for, at the path it named. "home": the network's own address. */
export type WayOut = { label: string; to: "app" | "home" };

/**
 * The ways out, first to last. `app`: the app this page was opened for. `network`: the network's name as the page
 * shows it. `inDock`: the page is drawn in the dock's frame.
 *
 *   - In the dock's frame the dock's bar is the way back and the way home: nothing of it is drawn here.
 *   - Opened for the dock: ONE way, "Home (<network>)": the way back to the app is the way home.
 *   - Opened for any other app: "Return to <app>", then "Home (<network>)".
 */
export const waysOut = (app: string, network: string, inDock: boolean): WayOut[] =>
    inDock
        ? []
        : app === DOCK_APP
          ? [{ label: `Home (${network})`, to: "app" }]
          : [
                { label: `Return to ${app}`, to: "app" },
                { label: `Home (${network})`, to: "home" },
            ];
