// `yarn dev` (vite --mode dummy; packages/user/UI-LOOP.md): the dock's screens under review, drawn from dummy data.
// The dummy server draws this in place of src/main.ts (vite.config.mts: `review`), in the dock's own page
// (index.html) and with the dock's own sheet (src/dock.css): the bar here is a picture of the bar, enough to judge
// the pages under it. Nothing of this folder is in a live build.
//
// Where a screen is: `/#settings`, `/#settings/connections` (the dock's own pages have no address of their own yet:
// these are stand-ins), `/@<app>/<path>` as the dock reads it, `/` the landing page.
import { type Session, data } from "@/data";

import "../dock.css";
import { arrivePage, landingPage, storePage } from "./arrive";
import { connectionsPage } from "./connections";
import { h, mark } from "./dom";
import "./review.css";

const $ = (id: string) => document.getElementById(id)!;
const stage = h("div", { id: "review-stage" });

const go = (to: string) => {
    if (to.startsWith("/")) history.pushState(null, "", `${to}${location.search}`);
    else location.hash = to;
    void draw();
};

const bar = (session: Session, here: { app: string; name: string } | null) => {
    document.body.dataset.width = window.innerWidth <= 700 ? "narrow" : "wide";
    document.body.dataset.signed = session.account ? "in" : "out";
    document.body.dataset.view = "desktop";
    $("net").replaceChildren(mark("home", session.network), h("b", {}, session.network), h("span", { class: "caret", "aria-hidden": "true" }, "▾"));
    $("here").replaceChildren(...(here ? [mark(here.app, here.name), h("b", {}, here.name)] : []));
    document.querySelector<HTMLElement>(".slash")!.hidden = !here;
    const me = $("me");
    if (session.account) me.replaceChildren(mark(session.account, session.account, "avatar"), h("span", { class: "who" }, h("b", {}, session.account), h("span", { class: "fuel" }, h("i", { style: "width:72%" }))), h("span", { class: "ava" }, mark(session.account, session.account, "avatar"), h("span", { class: "fuel" }, h("i", { style: "width:72%" }))), h("span", { class: "caret", "aria-hidden": "true" }, "▾"));
    else me.replaceChildren(h("b", {}, "Sign in"));
    me.onclick = () => (session.account ? go(location.hash.startsWith("#settings") ? "" : "settings") : void data.signIn().then(() => draw()));
};

/** The account's panel on its Settings page, as the dock drops it from under the bar. */
const settingsPanel = (open: boolean) => {
    const panel = $("panel-me");
    panel.classList.toggle("open", open);
    document.body.toggleAttribute("data-panel", open);
    if (!open) return;
    panel.replaceChildren(
        h("div", { class: "head" }, h("span", {}, "Settings"), h("button", { class: "link", type: "button", onclick: () => go("") }, "Back")),
        h("div", { class: "choice" }, h("span", {}, "Appearance"), h("div", { class: "seg", role: "radiogroup" }, ...["Dark", "Auto", "Light"].map((look) => h("button", { type: "button", role: "radio", "aria-checked": String(look === "Auto") }, look))), h("small", {}, "Every app follows this.")),
        h("div", { class: "rule" }),
        h("button", { class: "item", type: "button", onclick: () => go("settings/connections") }, h("span", { class: "grow" }, h("span", { class: "name" }, "Connections"), h("small", {}, "The servers that help your devices connect")), h("span", { class: "dim", "aria-hidden": "true" }, "›")),
        h("button", { class: "item", type: "button" }, h("span", { class: "grow" }, h("span", { class: "name" }, "Apps"), h("small", {}, "What each app may use and contact")), h("span", { class: "dim", "aria-hidden": "true" }, "›")),
    );
};

const draw = async () => {
    const session = await data.session();
    const signedIn = () => void draw();
    const [place, question = ""] = location.hash.replace(/^#/, "").split("?");
    const asked = new URLSearchParams(question);
    const app = location.pathname.match(/^\/@([a-z0-9-]+)(\/.*)?$/);
    for (const id of ["welcome", "desktop"]) $(id).hidden = true;
    settingsPanel(place === "settings");
    if (place === "settings/connections") {
        bar(session, null);
        return connectionsPage(stage, asked.get("sheet"), go);
    }
    if (app && app[1] === "appstore") {
        bar(session, { app: "appstore", name: "App Store" });
        const one = (app[2] ?? "").match(/^\/app\/([a-z0-9-]+)/);
        return one ? storePage(stage, session, one[1], go, signedIn) : landingPage(stage, session, go, signedIn);
    }
    if (app) {
        bar(session, { app: "appstore", name: "App Store" });
        return arrivePage(stage, session, app[1], app[2] ?? "/", go, signedIn);
    }
    bar(session, null);
    return landingPage(stage, session, go, signedIn);
};

$("stage").append(stage);
$("scrim").onclick = () => go("");
window.addEventListener("hashchange", () => void draw());
window.addEventListener("popstate", () => void draw());
window.addEventListener("resize", () => void draw());
void draw();
