// ARRIVING BY A LINK, and WHAT IS OPEN TO SOMEBODY WHO IS NOT SIGNED IN (the dock's own pages).
//
// The rule: a link from outside may only open an app the person has installed, or take them to that app's listing
// in the App Store; after Install they can go on to where the link pointed. And: Home and the App Store can be
// looked at by anybody; every other app asks for sign-in first. One signed-in account, for all apps.
// Everything shown comes through src/data.
import { type Session, type StoreApp, data } from "@/data";

import { h, mark, put, why } from "./dom";

type Go = (to: string) => void;

const stars = (app: StoreApp) => `★ ${app.stars.toFixed(1)} (${app.reviews})`;

/** An app as the store lists it, with the one thing to press. */
const listing = (app: StoreApp, press: HTMLElement | false, note?: HTMLElement | false): HTMLElement =>
    h(
        "article",
        { class: "listing" },
        h("div", { class: "top" }, mark(app.account, app.name), h("div", {}, h("h1", {}, app.name), h("div", {}, app.summary), h("div", { class: "facts" }, h("span", {}, app.category), h("span", {}, stars(app)), h("span", {}, `by @${app.publisher}`))), press && h("div", { class: "go" }, press)),
        note,
        app.about ? h("p", { class: "about" }, app.about) : false,
    );

const waiting = (stage: HTMLElement) => stage.replaceChildren(h("section", { class: "page" }, h("div", { class: "wait" }), h("div", { class: "wait", style: "height:180px" })));

/** `/@<app>/<path>` for an app that is not the person's (or for nobody). */
export const arrivePage = async (stage: HTMLElement, session: Session, app: string, path: string, go: Go, signedIn: () => void) => {
    waiting(stage);
    const found = await data.storeApp(app);
    const page = h("section", { class: "page" });
    stage.replaceChildren(page);
    const to = h("span", { class: "to" }, `${found?.name ?? app} › ${path || "/"}`);
    if (!found) {
        put(page, 
            h("div", { class: "dest" }, h("p", {}, h("b", {}, "This link cannot be opened.")), h("p", { class: "dimmed" }, `It points into an app named @${app}, and ${session.network}'s App Store has no such app.`), to),
            h("div", { class: "row" }, h("button", { class: "press", type: "button", onclick: () => go("/") }, "Go to Home"), h("button", { class: "press quiet", type: "button", onclick: () => go("/@appstore/") }, "Browse the App Store")),
        );
        return;
    }
    const signIn = h("button", { class: "press", type: "button", onclick: () => void data.signIn().then(signedIn) }, "Sign in");
    // NOT SIGNED IN.
    if (!session.account) {
        if (found.installed || app === "chat") {
            // (An app that is in every dock: there is nothing to install, only who you are to say.)
            put(page, 
                h("div", { class: "dest" }, h("p", {}, h("b", {}, `Sign in to open ${found.name}.`)), h("p", { class: "dimmed" }, `${found.name} needs to know who you are. After you sign in you go on to where the link points:`), to, h("div", { class: "row" }, signIn)),
                h("p", { class: "hint" }, `Home and the App Store can be looked at without signing in. Every other app asks you to sign in first. You sign in once, for all of them.`),
                listing(found, false),
            );
            return;
        }
        put(page, 
            h("div", { class: "dest" }, h("p", {}, h("b", {}, `This link opens ${found.name}.`)), h("p", { class: "dimmed" }, `Sign in, install ${found.name}, and you go on to where the link points:`), to, h("div", { class: "row" }, signIn)),
            listing(found, false),
            h("p", { class: "hint" }, "You can look around the App Store without signing in. Installing and opening an app need an account."),
        );
        return;
    }
    // SIGNED IN.
    const draw = (state: "ask" | "installing" | "installed", fault = "") => {
        const install = h("button", { class: "press", type: "button", disabled: state === "installing", onclick: () => void run() }, state === "installing" ? "Installing…" : "Install");
        const onward = h("button", { class: "press", type: "button", onclick: () => window.alert(`In the dock this opens ${found.name} at ${path}.`) }, `Continue to the link`);
        put(page, 
            h(
                "div",
                { class: "dest" },
                h("p", {}, h("b", {}, state === "installed" ? `${found.name} is installed.` : `This link opens ${found.name}, which is not one of your apps yet.`)),
                h("p", { class: "dimmed" }, state === "installed" ? "You can go on to where the link points:" : `Install it and you can go on to where the link points. Nothing of the link is given to ${found.name} before that.`),
                to,
                state === "installed" ? h("div", { class: "row" }, onward, h("button", { class: "press quiet", type: "button", onclick: () => go("/") }, "Not now")) : false,
            ),
            listing(found, state === "installed" ? false : install, fault ? h("p", { class: "bad", role: "alert" }, fault) : false),
            state === "installed" ? false : h("p", { class: "hint" }, `Installing adds ${found.name} to your apps. It costs nothing by itself; what you do in it is paid from your fuel like everything else.`),
        );
    };
    const run = async () => {
        draw("installing");
        try {
            await data.install(app);
            draw("installed");
        } catch (error) {
            draw("ask", why(error));
        }
    };
    draw(found.installed ? "installed" : "ask");
};

/** The App Store's page for one app, as anybody may see it (`/@appstore/app/<app>`). */
export const storePage = async (stage: HTMLElement, session: Session, app: string, go: Go, signedIn: () => void) => {
    waiting(stage);
    const found = await data.storeApp(app);
    const page = h("section", { class: "page" });
    stage.replaceChildren(page);
    if (!found) return void put(page, h("p", { class: "dimmed" }, `The App Store has no app named @${app}.`));
    const press = session.account
        ? h("button", { class: "press", type: "button", onclick: () => void data.install(app).then(() => storePage(stage, session, app, go, signedIn)) }, found.installed ? "Open" : "Install")
        : h("button", { class: "press", type: "button", onclick: () => void data.signIn().then(signedIn) }, "Sign in to install");
    put(page, h("button", { class: "back", type: "button", onclick: () => go("/") }, "‹ App Store"), listing(found, press), session.account ? false : h("p", { class: "hint" }, "You are looking around without an account. Nothing here is kept or paid for until you sign in."));
};

/** Home's own page for somebody who is not signed in: the network, a way in, and the store to look around in. */
export const landingPage = async (stage: HTMLElement, session: Session, go: Go, signedIn: () => void) => {
    waiting(stage);
    const apps = await data.storeApps();
    stage.replaceChildren(
        h(
            "section",
            { class: "page" },
            h("h1", {}, session.account ? `Hello, ${session.account}` : `Welcome to ${session.network}`),
            session.account
                ? h("p", { class: "lead" }, "Your apps are in the menu at the top left.")
                : h("p", { class: "lead" }, "Look around: the App Store is open to everybody. To open an app, sign in. You sign in once, for all of them."),
            session.account ? false : h("div", { class: "row", style: "margin:0 0 26px" }, h("button", { class: "press", type: "button", onclick: () => void data.signIn().then(signedIn) }, "Sign in"), h("button", { class: "press quiet", type: "button", onclick: () => window.alert("In the dock this opens account creation.") }, "Create an account")),
            h("h2", { class: "list-head" }, "App Store"),
            h(
                "div",
                { class: "rows-card" },
                ...apps.map((app) =>
                    h(
                        "a",
                        { class: "app-row", href: `/@appstore/app/${app.account}`, onclick: (event) => (event.preventDefault(), go(`/@appstore/app/${app.account}`)) },
                        mark(app.account, app.name),
                        h("span", { class: "app-words" }, h("b", {}, app.name), h("small", {}, app.summary)),
                        h("span", { class: "app-open" }, "View"),
                    ),
                ),
            ),
        ),
    );
};
