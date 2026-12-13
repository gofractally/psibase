// SETTINGS AND ACTIVITY IN THE DOCK ITSELF: Home's own frame on the stage, where an app's page would be (owner:
// "Settings should get a full frame"). The dock's page is `/`; the frame is open while its address says so:
//   /#settings, /#settings/<section>[?app=<app>]      Settings: the list, or one section
//   /#activity, /#activity/<id>, /#activity/staged/<id>
// so that Back, Forward and a reload work as for an app. main.ts binds the dock (`settingsUi.bind`), opens the frame
// from the account's menu (`settingsUi.open`), and calls `settingsUi.draw()` whenever it draws its bar. Everything
// the frame shows comes through src/data (real.ts and stubs.ts in the dock; dummy.ts in the review).
import { activityPage, entryPage, stagedPage } from "./activity";
import { h, mark } from "./dom";
import { type SettingsHost, bindHost } from "./host";
import "./mount.css";
import { quotaBar } from "./quota";
import { settingsFrame } from "./settings";

const root = h("div", { id: "own-stage", tabindex: "-1", hidden: true });
let host: SettingsHost | undefined;
/** What the frame was last drawn for (account, place, width); "": it is shut. */
let drawn = "";
/**
 * THE SETTINGS THE FRAME WAS DRAWN FROM. They change under it when the account's file is read (this device had an
 * older copy, or none) or another device wrote it: the frame is then drawn again. A change the person made IN the
 * frame is not such a change: the pane they pressed in has drawn it already, and keeps its place and the keyboard.
 */
let shown = "";
let pressing = false;
const values = () => JSON.stringify(host?.settings()?.get() ?? null);

const place = () => (location.pathname === "/" ? location.hash.replace(/^#/, "") : "");
const ours = (at: string) => /^(settings|activity)(\/|\?|$)/.test(at);

const go = (to: string) => {
    if (to) location.hash = to;
    else history.pushState(null, "", "/");
    draw();
};

const draw = () => {
    if (!host) return;
    const here = document.getElementById("here");
    const stage = document.getElementById("stage");
    if (!here || !stage) return;
    if (!root.isConnected) stage.append(root);
    const who = host.who();
    const at = place();
    const open = !!who && ours(at) && !host.active() && host.usable();
    const [path, question = ""] = at.split("?");
    const [top, one, id] = path.split("/");
    document.body.toggleAttribute("data-own", open);
    root.hidden = !open;
    // WHICH PAGE IS OPEN, in the bar: the dock's own word, as for an app.
    if (open) here.replaceChildren(mark("home", top === "settings" ? "Settings" : "Activity"), h("b", {}, top === "settings" ? "Settings" : "Activity"));
    // THE QUOTA BAR under the app in front (none where there is no quota to show).
    void quotaBar(here, open ? undefined : host.active());
    const next = open ? `${who}|${at}|${window.innerWidth <= 700 ? "narrow" : "wide"}` : "";
    const now = values();
    if (pressing) shown = now;
    if (next === drawn && now === shown) return;
    drawn = next;
    shown = now;
    if (!open || !who) return root.replaceChildren();
    const dock = host;
    if (top === "settings")
        return settingsFrame(root, { account: who, network: dock.network() }, one ?? "", new URLSearchParams(question), go, {
            install: () => dock.installRows(),
            // (After this press has been heard by the dock, which shuts a panel on a press outside it.)
            favourites: () => void window.setTimeout(() => dock.favourites(), 0),
            ways: "/ways.html",
        });
    if (one === "staged") return void stagedPage(root, Number(id), go);
    return void (one ? entryPage(root, one, go) : activityPage(root, new URLSearchParams(question), "", go));
};

/** Opens the frame at `to` ("settings", "settings/limits", "activity"), from wherever the person is. */
const open = (to = "settings") => {
    if (!host?.who()) return;
    if (host.active()) host.showDesktop();
    location.hash = to;
    draw();
    root.focus({ preventScroll: true });
};

// (A press, a choice or a keystroke in the frame: what it changes of the settings is the frame's own doing.)
for (const kind of ["click", "change", "input"])
    root.addEventListener(
        kind,
        () => {
            pressing = true;
            window.setTimeout(() => {
                pressing = false;
                shown = values();
            }, 0);
        },
        true,
    );
// (The address changed by Back, Forward or a link of the frame's own.)
window.addEventListener("hashchange", draw);
// THE DOCK'S OWN PAGE IS ASKED FOR while the frame is open: the frame shuts, and the dock then draws its page.
document.addEventListener(
    "click",
    (event) => {
        if (!drawn || !(event.target instanceof Element) || !event.target.closest('[data-do="desktop"]')) return;
        history.pushState(null, "", "/");
    },
    true,
);

export const settingsUi = {
    bind: (dock: SettingsHost) => {
        host = dock;
        bindHost(dock);
    },
    open,
    draw,
};
