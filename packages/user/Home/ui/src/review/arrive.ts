// ARRIVING BY A LINK, and WHAT IS OPEN TO SOMEBODY WHO IS NOT SIGNED IN, drawn as the dock does it on
// claude/dock-front (Home ui src/arrive.ts and main.ts `drawCarried`; README decision 45):
//   - an app in the person's own list opens at the place asked for, with no press;
//   - an app the store lists that is NOT in the person's list is not framed and told nothing. The dock shows that
//     app's page in the App Store, with a line of its own over it that says where the person was going. If the
//     person adds the app there, the dock goes on to that place by itself. "Not now" lets the place go;
//   - an account the store does not list gets the dock's plain line;
//   - signed out, at any app's address: the welcome, and where the person was going as text. Only Home's own page
//     and the App Store are shown to somebody who is not signed in.
// Everything shown comes through src/data.
import { type Session, type StoreApp, data } from "@/data";

import { h, mark, put, why } from "../settings/dom";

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

// THE DOCK'S OWN WORDS, as claude/dock-front's src/arrive.ts says them (`shownPath`, `carriedWords`, `signInFirst`).
// A COPY, for the review only: when that file is on this branch these three are imported from it and deleted here.
const shownPath = (path: string): string => {
    let text = "";
    for (const c of path) text += /^[\x21-\x7e]$/.test(c) ? c : c === " " ? "%20" : encodeURIComponent(c);
    return text.length > 160 ? `${text.slice(0, 160)}… (${text.length} characters)` : text;
};
const carriedWords = (at: { app: string; path: string; name: string; asker?: string }) => {
    const name = at.name && at.name !== at.app ? `${at.name} (@${at.app})` : `@${at.app}`;
    return {
        said: at.asker ? `${at.asker} wants to open ${name}, which is not one of your apps.` : `You were sent to ${name}, which is not one of your apps.`,
        then: "Nothing of it has been loaded. If you add it here, it opens at",
        where: shownPath(at.path),
        no: "Not now",
    };
};
const signInFirst = (at: { app: string; path: string }): string => `You were going to @${at.app}, at ${shownPath(at.path)}. Sign in first.`;

/** Where an app's own page is framed, in the dock: a stand-in that says what is there and at which place. */
const framed = (page: HTMLElement, app: StoreApp, path: string) =>
    put(page, h("div", { class: "framed" }, mark(app.account, app.name), h("p", {}, h("b", {}, `${app.name} is open`), " at ", h("code", {}, shownPath(path)), "."), h("p", { class: "dimmed" }, `A stand-in: here the dock frames ${app.name}'s own page.`)));

/**
 * `/@<app>/<path>`. `setBar`: what the dock's bar names as the app in front (the App Store while the place is
 * kept, the app itself once it opens). `asker`: the name of the app whose page asked for it; none: the tab's address.
 */
export const arrivePage = async (stage: HTMLElement, session: Session, app: string, path: string, asker: string | undefined, go: Go, signedIn: () => void, setBar: (app: string, name: string) => void) => {
    waiting(stage);
    const found = await data.storeApp(app);
    const page = h("section", { class: "page" });
    // SIGNED OUT: the welcome, and where the person was going as text. Nothing of the app or its listing is shown.
    if (!session.account) {
        stage.replaceChildren(page);
        return void put(page, h("h1", {}, "Welcome"), h("p", { class: "lead" }, "Sign in to open your apps. You sign in once, for all of them."), h("p", { class: "hint" }, signInFirst({ app, path })), h("div", { class: "row" }, h("button", { class: "press", type: "button", onclick: () => void data.signIn().then(signedIn) }, "Sign in")));
    }
    // NOT AN APP OF THIS NETWORK: the dock's plain line.
    if (!found) {
        stage.replaceChildren(page);
        return void put(page, h("p", { class: "lead" }, `@${app} is not an app of ${session.network}.`), h("div", { class: "row" }, h("button", { class: "press quiet", type: "button", onclick: () => go("/") }, "Home")));
    }
    // ONE OF THE PERSON'S APPS: opened at the place asked for, with no press.
    if (found.installed) {
        setBar(found.account, found.name);
        stage.replaceChildren(page);
        return framed(page, found, path);
    }
    // NOT ONE OF THE PERSON'S APPS: its page in the App Store, under the dock's own line that keeps the place.
    setBar("appstore", "App Store");
    const words = carriedWords({ app, path, name: found.name, ...(asker ? { asker } : {}) });
    const line = h("div", { class: "carried", role: "status" }, h("p", { class: "grow" }, h("b", {}, words.said), " ", words.then, " ", h("code", {}, words.where), "."), h("button", { class: "press quiet", type: "button", onclick: () => go(`/@appstore/app/${app}`) }, words.no));
    const draw = (state: "ask" | "adding", fault = "") => {
        const add = h("button", { class: "press", type: "button", disabled: state === "adding", onclick: () => void run() }, state === "adding" ? "Adding…" : "Add");
        put(page, h("button", { class: "back", type: "button", onclick: () => go("/@appstore/") }, "‹ App Store"), listing(found, add, fault ? h("p", { class: "bad", role: "alert" }, fault) : false));
        stage.replaceChildren(line, page);
    };
    // (The store's own "Add". The dock then reads the person's list again, finds the app it kept the place for, and goes on.)
    const run = async () => {
        draw("adding");
        try {
            await data.install(app);
            setBar(found.account, found.name);
            stage.replaceChildren(page);
            framed(page, found, path);
        } catch (error) {
            draw("ask", why(error));
        }
    };
    draw("ask");
};

/** The App Store's page for one app, as anybody may see it (`/@appstore/app/<app>`). */
export const storePage = async (stage: HTMLElement, session: Session, app: string, go: Go, signedIn: () => void) => {
    waiting(stage);
    const found = await data.storeApp(app);
    const page = h("section", { class: "page" });
    stage.replaceChildren(page);
    if (!found) return void put(page, h("p", { class: "dimmed" }, `The App Store has no app named @${app}.`));
    const press = session.account
        ? h("button", { class: "press", type: "button", onclick: () => void data.install(app).then(() => storePage(stage, session, app, go, signedIn)) }, found.installed ? "Open" : "Add")
        : h("button", { class: "press", type: "button", onclick: () => void data.signIn().then(signedIn) }, "Sign in to add");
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
