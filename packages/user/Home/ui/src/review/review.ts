// `yarn dev` (vite --mode dummy; packages/user/UI-LOOP.md): the dock's screens under review, drawn from dummy data.
// The dummy server draws this in place of src/main.ts (vite.config.mts: `review`), in the dock's own page
// (index.html) and with the dock's own sheet (src/dock.css): the bar here is a picture of the bar, enough to judge
// the pages under it. Nothing of this folder is in a live build.
//
// Where a screen is: `/#menu` (the account's drop-down), `/#settings` and `/#settings/<section>` (Settings, a full
// frame; neither has an address in the dock: these are the review's stand-ins), `/@<app>/<path>` as the dock reads it, `/` the landing page.
import { type Session, data } from "@/data";

import "../dock.css";
import { activityPage, entryPage, stagedPage } from "./activity";
import { arrivePage, landingPage, storePage } from "./arrive";
import { describePage } from "./samples";
import { h, mark } from "./dom";
import { againBar, firstSheet, fuelPage, pulseFuel, stopFuel } from "./fuel";
import { menuPanel, settingsFrame } from "./settings";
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
    me.onclick = () => (session.account ? go(location.hash === "#menu" ? "" : "menu") : void data.signIn().then(() => draw()));
    // THE FUEL LINE under the name opens Activity; a dot on it while something waits for the person's answer.
    for (const line of me.querySelectorAll<HTMLElement>(".fuel")) {
        line.title = "Activity";
        line.onclick = (event) => (event.stopPropagation(), go("activity"));
    }
    if (session.account)
        void data.staged().then((all) => {
            if (all.some((one) => one.state === "open" && !one.accepted.includes(session.account ?? "") && !one.rejected.includes(session.account ?? ""))) me.append(h("span", { class: "waits-dot", role: "img", "aria-label": "Something waits for your answer" }));
        });
};

/** The account's drop-down, as the dock drops it from under the bar: short, with one "Settings" entry. */
const menu = (open: boolean, session: Session) => {
    const panel = $("panel-me");
    panel.classList.toggle("open", open);
    document.body.toggleAttribute("data-panel", open);
    if (open) menuPanel(panel, session, go, () => go(""));
};

/**
 * THE QUOTA BAR: while an app that has a fuel limit is in front, a thin bar under its name in the dock's bar, filled
 * by the share of its budget used this period. No bar for an app with no limit (not approved yet, or "Always ask").
 * Green up to the limit; at the limit it is full and takes the warning colour.
 */
const quotaBar = async (app: string) => {
    const spend = await data.spend(app);
    const limit = spend.limit;
    $("here").querySelector(".quota")?.remove();
    if (!limit || limit.ask || !(Number(limit.budget) > 0)) return;
    const share = Math.min(1, Number(spend.spent) / Number(limit.budget));
    const line = h("span", { class: `quota${share >= 1 ? " reached" : ""}`, role: "meter", "aria-label": `${spend.name} has used ${spend.spent} of ${limit.budget} PSI of its fuel limit`, "aria-valuemin": "0", "aria-valuemax": "100", "aria-valuenow": String(Math.round(share * 100)) }, h("i", { style: `width:${Math.round(share * 100)}%` }));
    $("here").append(line);
};

/** For review: the states of the quota bar side by side, and the other placement that was considered. */
const quotaStills = () => {
    const slot = (name: string, share: number | null, whole = false) =>
        h("span", { class: `quota-still${whole ? " whole" : ""}` }, h("span", { class: "quota-app" }, mark("chat", "Chat"), h("b", {}, "Chat"), share !== null && !whole && h("span", { class: `quota${share >= 1 ? " reached" : ""}` }, h("i", { style: `width:${share * 100}%` }))), share !== null && whole && h("span", { class: `quota${share >= 1 ? " reached" : ""}` }, h("i", { style: `width:${share * 100}%` })), h("small", {}, name));
    const states: [string, number | null][] = [
        ["no limit: no bar", null],
        ["low", 0.08],
        ["half", 0.5],
        ["near", 0.93],
        ["reached", 1],
    ];
    return h(
        "section",
        { class: "page quota-page" },
        h("h2", { class: "list-head" }, "The quota bar, drawn: under the app's name"),
        h("div", { class: "quota-row" }, ...states.map(([name, share]) => slot(name, share))),
        h("h2", { class: "list-head" }, "The other placement considered: the full width of the app's slot, at the bar's bottom edge"),
        h("div", { class: "quota-row" }, ...states.map(([name, share]) => slot(name, share, true))),
        h("p", { class: "hint" }, "Green until the limit; at the limit the bar is full and takes the warning colour, and the quiet bar under it asks. It does not pulse: it steps when one of the app's transactions lands. The pulse stays on the fuel line under your name, which is your fuel as a whole. Both show while an app with a limit is in front."),
    );
};

const draw = async () => {
    const session = await data.session();
    const signedIn = () => void draw();
    const [place, question = ""] = location.hash.replace(/^#/, "").split("?");
    stopFuel();
    const app = location.pathname.match(/^\/@([a-z0-9-]+)(\/.*)?$/);
    for (const id of ["welcome", "desktop"]) $(id).hidden = true;
    menu(place === "menu", session);
    if (place.startsWith("settings") && session.account) {
        bar(session, { app: "home", name: "Settings" });
        return settingsFrame(stage, session, place.split("/")[1] ?? "", new URLSearchParams(question), go);
    }
    if (place.startsWith("activity") && session.account) {
        bar(session, { app: "home", name: "Activity" });
        const [, one, id] = place.split("/");
        if (one === "staged") return stagedPage(stage, Number(id), go);
        return one ? entryPage(stage, one, go) : activityPage(stage, new URLSearchParams(question), new URLSearchParams(location.search).get("scenario") ?? "", go);
    }
    if (place === "describe") {
        bar(session, { app: "home", name: "Activity" });
        return describePage(stage);
    }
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
        if (session.account && (await data.storeApp(app[1]))?.installed) await quotaBar(app[1]);
        if (place === "quota") stage.append(quotaStills());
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
