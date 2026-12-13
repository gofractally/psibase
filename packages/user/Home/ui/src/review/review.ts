// `yarn dev` (vite --mode dummy; packages/user/UI-LOOP.md): the dock's screens under review, drawn from dummy data.
// The dummy server draws this in place of src/main.ts (vite.config.mts: `review`), in the dock's own page
// (index.html) and with the dock's own sheet (src/dock.css): the bar here is a picture of the bar, enough to judge
// the pages under it. Nothing of this folder is in a live build.
//
// Where a screen is: `/#settings`, `/#settings/connections` (the account's panel and its Connections section have
// no address in the dock: these are the review's stand-ins), `/@<app>/<path>` as the dock reads it, `/` the landing page.
import { type Session, data } from "@/data";

import "../dock.css";
import { arrivePage, landingPage, storePage } from "./arrive";
import { connectionsPanel } from "./connections";
import { h, mark } from "./dom";
import { againBar, firstSheet, fuelPage, limitsPanel, pulseFuel, stopFuel } from "./fuel";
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
const settingsPanel = (open: boolean, section: string, asked: URLSearchParams) => {
    const panel = $("panel-me");
    panel.classList.toggle("open", open);
    document.body.toggleAttribute("data-panel", open);
    if (!open) return;
    if (section === "connections") return void connectionsPanel(panel, go);
    if (section === "limits") return void limitsPanel(panel, asked.get("app"), go);
    panel.replaceChildren(
        h("div", { class: "head" }, h("span", {}, "Settings"), h("button", { class: "link", type: "button", onclick: () => go("") }, "Back")),
        h("div", { class: "choice" }, h("span", {}, "Appearance"), h("div", { class: "seg", role: "radiogroup" }, ...["Dark", "Auto", "Light"].map((look) => h("button", { type: "button", role: "radio", "aria-checked": String(look === "Auto") }, look))), h("small", {}, "Every app follows this.")),
        h("div", { class: "rule" }),
        h("button", { class: "item", type: "button", onclick: () => go("settings/connections") }, h("span", { class: "grow" }, h("span", { class: "name" }, "Connections"), h("small", {}, "1 server of your own")), h("span", { class: "dim", "aria-hidden": "true" }, "›")),
        h("button", { class: "item", type: "button", onclick: () => go("settings/limits") }, h("span", { class: "grow" }, h("span", { class: "name" }, "Fuel limits"), h("small", {}, "What each app may use without asking")), h("span", { class: "dim", "aria-hidden": "true" }, "›")),
        h("button", { class: "item", type: "button" }, h("span", { class: "grow" }, h("span", { class: "name" }, "Apps"), h("small", {}, "What each app may use and contact")), h("span", { class: "dim", "aria-hidden": "true" }, "›")),
    );
};

const draw = async () => {
    const session = await data.session();
    const signedIn = () => void draw();
    const [place, question = ""] = location.hash.replace(/^#/, "").split("?");
    stopFuel();
    const app = location.pathname.match(/^\/@([a-z0-9-]+)(\/.*)?$/);
    for (const id of ["welcome", "desktop"]) $(id).hidden = true;
    settingsPanel(place.startsWith("settings"), place.split("/")[1] ?? "", new URLSearchParams(question));
    if (place === "fuel") {
        bar(session, null);
        return fuelPage(stage, new URLSearchParams(location.search).get("scenario") ?? "typical");
    }
    if (app && app[1] === "appstore") {
        bar(session, { app: "appstore", name: "App Store" });
        const one = (app[2] ?? "").match(/^\/app\/([a-z0-9-]+)/);
        return one ? storePage(stage, session, one[1], go, signedIn) : landingPage(stage, session, go, signedIn);
    }
    if (app) {
        bar(session, null);
        // (`?from=<app>`: the review's way to say that another app's page asked for it, where the dock knows it by the frame.)
        const from = new URLSearchParams(location.search).get("from") ?? undefined;
        await arrivePage(stage, session, app[1], `${app[2] ?? "/"}`, from, go, signedIn, (at, name) => bar(session, { app: at, name }));
        // (`#tx`: the review's way to say that the app in front has a transaction that waits for the person.)
        const waits = place === "tx" && session.account ? await data.pending() : null;
        if (waits) await (waits.reason === "first" ? firstSheet(stage, waits, pulseFuel) : againBar(stage, waits, go, pulseFuel));
        return;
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
