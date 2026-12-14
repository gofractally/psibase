// WHAT A SLOT OF THE DOCK SHOWS WHEN THE PAGE IN IT IS NOT THE ONE THE DOCK PUT THERE, end to end in Chromium
// against a running node. The dock makes each app's frame and cannot stop the page in it from loading another
// address in that frame; what it can do, and what is held here by WHAT THE PAGE SHOWS:
//
//   the dock's own "Account & keys"      the sign-in page's manage step draws the account and its key controls
//                                        there, and a control of it works
//   an app's frame loads that same page  NOTHING of it is drawn: no account name, no control (the page draws only
//                                        after the dock's `keys-open`, which the dock posts to the one frame it
//                                        opened as its Keys view and to the supervisor's origin only)
//   a hello from before the load         an app's page that says hello once more and then leaves its slot to a
//                                        page of another origin is NOT taken as greeted: the dock says the app
//                                        cannot open here (a greeting is a hello that carries the word the dock
//                                        posted at THIS load)
//   a hello with no word, or an old one  not a greeting either; the same page saying this load's word is
//   a link to another page of the app    the frame does not load it by itself: the library asks the dock
//                                        (`go`), the dock loads it in the frame, and the page arrives
//   a `go` to somewhere else             another app's address, another host: refused, and the page says so
//
// THE TEST APP is a document the node serves at every host (`/common/chainid`) at the host of an app the account
// has in its dock (SLOT_APP, default `tokens`), with this script's harness run in it: it uses `dock` of the node's
// own `/common/common-lib.js`, as any app's page (home.mjs does the same). `?slot=bare` is a page WITHOUT the
// library, which says to the dock only what this walk tells it to. Nothing of the chain is changed but the one
// account the walk makes.
//
//   PSIBASE_HOST=<the network's name> NODE_EXTRA_CA_CERTS=<ca.pem> node slot.mjs <port>
//
// Run from a directory that holds lib.mjs and node_modules/playwright-core. Headless Chromium only.
import { HOME, T, carryOn, check, done, originOf, person, rand, root, shots, signUpAtWww, step } from "./lib.mjs";

const A = `sl${rand()}`;
const APP = process.env.SLOT_APP ?? "tokens";
const HARNESS = "/common/chainid";
const SUPERVISOR = originOf("supervisor");
const at = (mode) => `${HARNESS}?slot=${mode}`;
/** The dock's own address of "Account & keys" as a page, as the dock writes it (Home `desk.ts` `keysPage`). */
const keysPage = (who) => `${SUPERVISOR}/sign-in.html?${new URLSearchParams({ step: "manage", app: "home", path: "/@supervisor/", account: who })}`;

const p = await person();
const { page, context } = p;
const shot = (name) => page.screenshot({ path: `${shots}/slot-${name}.png` }).catch(() => {});

// The test app's page.
await context.addInitScript(
    ([harness, app, home]) => {
        if (window.location.pathname !== harness || !window.location.hostname.startsWith(`${app}.`) || window.top === window) return;
        const mode = new URLSearchParams(window.location.search).get("slot") ?? "";
        if (!mode) return;
        // (What the dock said to this document, as the browser reports it: the walk reads the word from here.)
        window.slot = { mode, words: [], refused: [] };
        window.addEventListener("message", (event) => {
            if (event.source !== window.parent || event.origin !== home || event.data?.dock !== 1) return;
            if (event.data.type === "word") window.slot.words.push(event.data.word);
            if (event.data.type === "refused") window.slot.refused.push(event.data);
        });
        /** By hand, as a page without the library (or a hostile one) would. */
        window.slot.say = (message) => window.parent.postMessage({ dock: 1, ...message }, home);
        const run = async () => {
            document.body.replaceChildren();
            const says = document.createElement("p");
            says.id = "slot-says";
            says.textContent = `The test app's page: ${mode}`;
            const next = document.createElement("a");
            next.id = "slot-next";
            next.href = `${harness}?slot=second`;
            next.textContent = "The test app's second page";
            document.body.append(says, next);
            if (mode === "bare") return void (window.slot.ready = true);
            const lib = await import("/common/common-lib.js");
            window.lib = lib;
            window.slot.hello = await lib.dock.ready;
            window.slot.ready = true;
        };
        const start = () => run().catch((e) => console.error("slot harness:", e));
        if (document.body) start();
        else document.addEventListener("DOMContentLoaded", start);
    },
    [HARNESS, APP, HOME],
);

/** Every document a frame asked the node for, with who the browser said asked (`Sec-Fetch-Site`). */
const documents = [];
context.on("request", (request) => {
    if (request.resourceType() !== "document") return;
    const entry = { url: request.url(), site: undefined, dest: undefined };
    documents.push(entry);
    request.allHeaders().then((h) => ((entry.site = h["sec-fetch-site"]), (entry.dest = h["sec-fetch-dest"])), () => undefined);
});

/** The frame the dock made for `app` (by the element's own mark), whatever document is in it now. */
const slotOf = async (app) => {
    for (const f of page.frames()) {
        if (f.parentFrame() !== page.mainFrame()) continue;
        const element = await f.frameElement().catch(() => null);
        if (element && (await element.getAttribute("data-app").catch(() => null)) === app) return f;
    }
    return undefined;
};
const slotAt = async (app, where, ms = T) => {
    for (const end = Date.now() + ms; ; ) {
        const f = await slotOf(app);
        if (f && (await where(f).catch(() => false))) return f;
        if (Date.now() > end) throw new Error(`${app}'s slot did not come to it; it is at ${f ? f.url() : "no frame"}`);
        await page.waitForTimeout(150);
    }
};
/** The dock's own words over the app in front ("… cannot open inside this page"), or "". */
const note = async () => ((await page.locator("#note:not([hidden])").isVisible().catch(() => false)) ? (await page.locator("#note").innerText()).replace(/\s+/g, " ").trim() : "");
const CANNOT = /cannot open inside this page/;
/**
 * WHAT A DOCUMENT SHOWS, read inside it: its text as a person reads it, and every control (button, field, link,
 * anything that takes a press) that has a box on the screen and is not hidden.
 */
const shown = (f) =>
    f.evaluate(() => {
        const seen = (e) => {
            if (!e.getClientRects().length) return false;
            for (let x = e; x; x = x.parentElement) {
                const s = getComputedStyle(x);
                if (s.visibility === "hidden" || s.display === "none" || s.opacity === "0") return false;
            }
            return true;
        };
        return {
            text: (document.body?.innerText ?? "").replace(/\s+/g, " ").trim(),
            controls: [...document.querySelectorAll("button, input, select, textarea, a[href], [role=button], [tabindex], summary")].filter(seen).map((e) => `${e.tagName.toLowerCase()}${e.id ? `#${e.id}` : ""} "${(e.innerText || e.getAttribute("aria-label") || "").replace(/\s+/g, " ").trim().slice(0, 40)}"`),
        };
    });
/** The dock's page loaded anew at `place`, as `A`, with the store's answer for the account read. */
const dockAt = async (place) => {
    await page.goto(`${HOME}${place}`);
    await carryOn(p, A, async () => new URL(page.url()).host === `home.${root}` && (await page.evaluate(() => window.__home?.account)) === A, 60000);
    await page.waitForFunction(() => window.__home.store.read === true, null, { timeout: T });
};
/** Every step after the first is run whatever the one before it showed: each holds something of its own. */
const each = (label, fn) => step(p, label, fn, false);
const ready = (mode) => (f) => f.evaluate((m) => window.slot?.mode === m && window.slot.ready === true, mode);

await step(p, `${A} signs up; the test app's page (${APP}${at("plain")}) is opened in the dock and comes up in its slot, greeted: no note of the dock's over it`, async () => {
    await signUpAtWww(p, A);
    await dockAt(`/@${APP}${at("plain")}`);
    check((await page.evaluate(() => window.__home.store.apps)).includes(APP), `${APP} is not in ${A}'s dock: name an app that is with SLOT_APP`);
    const f = await slotAt(APP, ready("plain"));
    check(await f.evaluate(() => window.lib.dock.framed === true && window.slot.hello?.account), "the test app's page was not told the dock's account");
    await page.waitForTimeout(3500);
    check((await note()) === "", `the dock says over the test app: "${await note()}"`);
    return `the dock told it: ${JSON.stringify(await f.evaluate(() => window.slot.hello.account))}`;
});

/** The keys view's own controls, by what they say (case as shown), found on the dock's own Keys view below. */
let keysControls = [];

await each(`THE DOCK'S OWN "Account & keys" (the account's panel): the sign-in page's manage step is drawn in the dock's Keys slot, names ${A}, shows its key controls, and one of them works (its Security tab shows other actions, its Account tab the first again)`, async () => {
    await page.click("#me");
    await page.waitForSelector("#panel-me.open", { timeout: T });
    await page.locator('#panel-me.open [data-do="manage"]:visible').first().click({ timeout: T });
    const f = await slotAt("supervisor", async (x) => new URL(x.url()).pathname === "/sign-in.html" && (await x.evaluate(() => !document.getElementById("view-manage")?.hidden && document.querySelectorAll("#mg-body button").length > 0)));
    check(new URL(f.url()).searchParams.get("step") === "manage", `the Keys slot is at ${f.url()}`);
    const s = await shown(f);
    check(s.text.includes(A), `the dock's Keys view does not name ${A}: "${s.text.slice(0, 200)}"`);
    keysControls = s.controls.filter((c) => c.startsWith("button"));
    check(keysControls.length > 0, `the dock's Keys view shows no button: ${JSON.stringify(s.controls)}`);
    check((await note()) === "", `the dock says over its own Keys view: "${await note()}"`);
    await shot("keys-own");
    // ONE HARMLESS CONTROL: the two tabs of the account's panel (manage.ts). "Security" shows the other set of
    // actions and "Account" brings the first back. Nothing is sent anywhere by either.
    const names = (x) => x.controls.filter((c) => c.startsWith("button")).join(" | ");
    const current = () => f.locator("#mg-body .si-tab.si-current").innerText();
    check((await current()) === "Account", `the Keys view opens on "${await current().catch(() => "no tab")}"`);
    await f.locator("#mg-body .si-tab", { hasText: "Security" }).click();
    await f.waitForFunction(() => document.querySelector("#mg-body .si-tab.si-current")?.textContent?.startsWith("Security"), null, { timeout: T });
    const other = await shown(f);
    check(names(other) !== names(s) && other.text.includes(A), `"Security" shows the same controls as "Account": ${names(other)}`);
    await f.locator("#mg-body .si-tab", { hasText: "Account" }).click();
    await f.waitForFunction(() => document.querySelector("#mg-body .si-tab.si-current")?.textContent === "Account", null, { timeout: T });
    check(names(await shown(f)) === names(s), `"Account" again does not show what it showed: ${names(await shown(f))}`);
    return `in the Keys slot at /sign-in.html?step=manage: names ${A}; ${keysControls.length} buttons (${keysControls.slice(0, 5).join(", ")}…); "Security" shows other actions and "Account" the first again`;
});

await each(`AN APP'S FRAME LOADS THAT SAME PAGE IN ITS OWN SLOT (the test app says hello once more, then location.assign to supervisor/sign-in.html?step=manage for ${A}): the slot shows NOTHING of the keys view, neither ${A}'s name nor a single control; and the dock, not greeted by this load, says the app cannot open here`, async () => {
    await dockAt(`/@${APP}${at("plain")}`);
    const f = await slotAt(APP, ready("plain"));
    const word = await f.evaluate(() => window.slot.words.at(-1));
    await f.evaluate(
        ([to, word]) => {
            // (The extra hello: with the word of this load if the dock gave one, as a page that means to be believed would.)
            window.slot.say({ type: "hello", ...(word ? { word } : {}) });
            window.location.assign(to);
        },
        [keysPage(A), word],
    );
    const there = await slotAt(APP, async (x) => x.url().startsWith(`${SUPERVISOR}/sign-in.html`));
    // (Long enough for the page to have drawn what it is going to draw, and for the dock's wait for a greeting.)
    let s;
    for (const end = Date.now() + 8000; Date.now() < end; ) {
        s = await shown(there).catch(() => undefined);
        if (s && (s.text.includes(A) || s.controls.length)) break;
        await page.waitForTimeout(250);
    }
    await shot("keys-in-app-slot");
    // FAULT CAUGHT: the sign-in page draws its manage step because its parent is the dock, without the dock's `keys-open`.
    check(s && !s.text.includes(A), `${APP}'s slot shows ${A}'s name on the network's account page: "${s?.text.slice(0, 200)}"`);
    check(s.controls.length === 0, `${APP}'s slot shows controls of the network's account page: ${JSON.stringify(s.controls.slice(0, 8))}`);
    check(s.text === "", `${APP}'s slot is not blank: "${s.text.slice(0, 200)}"`);
    const stillThere = (await slotOf(APP))?.url() ?? "";
    check(stillThere.startsWith(`${SUPERVISOR}/sign-in.html`) && new URL(page.url()).host === `home.${root}`, `the slot went on to ${stillThere}, the tab to ${page.url()}`);
    // FAULT CAUGHT: the dock takes a hello said before this load (the extra one, or the first page's own) for this load's greeting.
    const said = await note();
    check(CANNOT.test(said), `the dock does not say that the app's page is not there (a hello from before the load was taken for this one's); it says: "${said}"`);
    return `the slot is at ${new URL(stillThere).pathname}, blank (no text, no control); the dock: "${said.slice(0, 80)}"`;
});

await each(`A HELLO WITHOUT THIS LOAD'S WORD IS NOT A GREETING: a page of the app with no library says nothing (the dock says it cannot open here), then says hello with no word, then with the word of an EARLIER load: the dock's words stay; it says hello with this load's word and they go`, async () => {
    // (A word of an earlier load of this slot.)
    await dockAt(`/@${APP}${at("plain")}`);
    const first = await slotAt(APP, ready("plain"));
    const old = await first.evaluate(() => window.slot.words.at(-1));
    await dockAt(`/@${APP}${at("bare")}`);
    const f = await slotAt(APP, ready("bare"));
    await page.waitForFunction(() => !document.getElementById("note").hidden, null, { timeout: 10000 }).catch(() => undefined);
    check(CANNOT.test(await note()), `a page that said nothing is not said to be missing; the dock says: "${await note()}"`);
    await f.evaluate(() => window.slot.say({ type: "hello" }));
    await page.waitForTimeout(1200);
    // FAULT CAUGHT: the dock takes a hello with no word for the greeting.
    check(CANNOT.test(await note()), "a hello with NO word took the dock's words away: it was taken for the page's greeting");
    const now = await f.evaluate(() => window.slot.words.at(-1));
    check(typeof old === "string" && old && typeof now === "string" && now && old !== now, `the dock gave no fresh word at each load (an earlier load: ${JSON.stringify(old)}, this one: ${JSON.stringify(now)})`);
    await f.evaluate((word) => window.slot.say({ type: "hello", word }), old);
    await page.waitForTimeout(1200);
    // FAULT CAUGHT: the dock takes a hello with any word (an earlier load's) for the greeting.
    check(CANNOT.test(await note()), "a hello with the word of an EARLIER load took the dock's words away");
    await f.evaluate((word) => window.slot.say({ type: "hello", word }), now);
    await page.waitForFunction(() => document.getElementById("note").hidden, null, { timeout: 10000 }).catch(() => undefined);
    // FAULT CAUGHT: the dock never takes a greeting (a word it gave is not the one it waits for).
    check((await note()) === "", `a hello with this load's word did not take the dock's words away: "${await note()}"`);
    return "no word: not greeted; an earlier load's word: not greeted; this load's word: greeted";
});

await each(`A LINK TO ANOTHER PAGE OF THE APP, pressed in its slot: the frame does not load it by itself (no request for it that the app's own page made reaches the node); the dock loads it, and the page arrives, greeted`, async () => {
    await dockAt(`/@${APP}${at("plain")}`);
    const f = await slotAt(APP, ready("plain"));
    const from = documents.length;
    await f.click("#slot-next");
    const target = `${originOf(APP)}${at("second")}`;
    const arrived = await slotAt(APP, ready("second"), 20000).catch(() => undefined);
    const asked = documents.slice(from).filter((d) => d.url === target);
    const all = documents.slice(from).map((d) => `${d.url} (${d.site})`);
    // FAULT CAUGHT: the library lets the frame load the address itself (the node sends such a request to the sign-in page).
    check(!asked.some((d) => d.site === "same-origin"), `the frame asked for the page itself: ${all.join(", ")}`);
    // FAULT CAUGHT: the link is swallowed (asked of nobody), or the dock does not load what it was asked.
    check(arrived, `the second page did not arrive; the slot is at ${(await slotOf(APP))?.url()}; documents asked for: ${all.join(", ") || "none"}`);
    check(asked.length === 1 && asked[0].site === "same-site", `the page was asked for ${asked.length} times, by: ${asked.map((d) => d.site).join(", ")}`);
    await page.waitForTimeout(3500);
    check((await note()) === "" && (await arrived.evaluate(() => window.lib.dock.framed === true && !!window.slot.hello)), `the page that arrived is not greeted; the dock says: "${await note()}"`);
    return `one request for ${at("second")}, Sec-Fetch-Site: ${asked[0].site}; the slot shows "${await arrived.locator("#slot-says").innerText()}"`;
});

await each(`A GO TO SOMEWHERE ELSE IS REFUSED, AND THE PAGE SAYS SO: another app's address and another host, asked of the dock by hand; the slot stays where it is and the page shows the library's sentence. The library's own dock.go refuses an address of another origin without asking`, async () => {
    const f = await slotAt(APP, ready("second"));
    const from = documents.length;
    const SENTENCE = "That address is not a page of this app, so it was not opened.";
    for (const path of [`${originOf("contacts")}/`, "//contacts.example/", "/\\contacts.example/"]) {
        await f.evaluate((path) => (window.slot.say({ type: "go", path }), undefined), path);
        // FAULT CAUGHT: the dock loads what is not a path of the slot's own app, or refuses and tells the page nothing;
        // or the library hears the refusal and shows nothing.
        const told = await f.waitForFunction((path) => window.slot.refused.find((r) => r.path === path), path, { timeout: 10000 }).then((h) => h.jsonValue(), () => undefined);
        check(told?.why === "bad-path", `the dock did not refuse a go to ${path} as "bad-path": ${JSON.stringify(told ?? null)}; the slot is at ${(await slotOf(APP))?.url()}`);
        const says = await f.locator("[data-dock-refused]").innerText({ timeout: 5000 }).catch(() => "");
        check(says.includes(SENTENCE), `the page does not show the refusal of ${path}; it shows: "${says}"`);
    }
    const own = await f.evaluate((to) => window.lib.dock.go(to).then(() => "went", (e) => `${e.name}: ${e.why}: ${e.message}`), `${originOf("contacts")}/`);
    check(own === `DockRefused: bad-path: ${SENTENCE}`, `dock.go to another app's address: ${own}`);
    check((await f.evaluate(() => window.slot.mode)) === "second" && documents.length === from, `the slot moved: ${(await slotOf(APP))?.url()}; documents asked for: ${documents.slice(from).map((d) => d.url).join(", ")}`);
    await shot("go-refused");
    return `refused three times as "bad-path"; the page shows: "${SENTENCE}"`;
});

await done();
