// WHAT A SLOT OF THE DOCK SHOWS WHEN THE PAGE IN IT IS NOT THE ONE THE DOCK PUT THERE, end to end in Chromium
// against a running node. The dock makes each app's frame and cannot stop the page in it from loading another
// address in that frame; what it can do, and what is held here by WHAT THE PAGE SHOWS:
//
//   the dock's own "Account & keys"      the sign-in page's manage step draws the account and its key controls
//                                        there, and a control of it works
//   the same, where the browser keeps    NOTHING is drawn in the dock's frame (what the sign-in pages kept is not
//   the frame's storage apart            there): the tab goes to the sign-in page's own keys, with the place the
//                                        person was at as the way back (gofractally/psibase#3338)
//   an app's frame loads that same page  NOTHING of it is drawn: no account name, no control (the page draws only
//                                        after the dock's `keys-open`, which the dock posts to the one frame it
//                                        opened as its Keys view and to the supervisor's origin only)
//   a hello from before the load         an app's page that says hello once more and then leaves its slot to a
//                                        page of another origin is NOT taken as greeted: the dock says the app
//                                        cannot open here (a greeting is a hello that carries the word the dock
//                                        posted at THIS load)
//   a hello with no word, or an old one  not a greeting either; the page saying the word and its own path is,
//                                        and is then given the word no more. This load's word with ANOTHER path
//                                        means the page moved: the slot is covered for good, with the dock's
//                                        press to load the app anew
//   the frame loads another page of its  a load the dock did not start: the slot is covered, the page in it is
//   OWN app by itself                    never greeted, and its ask-word is not answered; the dock's Reload
//                                        brings the app back
//   the wallet's /approve                a page that sends itself on to another document of its app asks the dock:
//                                        /approve.html arrives in the slot, greeted
//   a page with a slow image             is uncovered when its library starts, not when the image has arrived
//   a link to another page of the app    the frame does not load it by itself: the library asks the dock
//                                        (`go`), the dock loads it in the frame, and the page arrives
//   a `go` to somewhere else             another app's address, another host: refused, and the page says so
//   "Erase what this browser kept"       is in Home's settings and nowhere else: the one frame of the supervisor's
//                                        host that the dock holds erases, in its own storage, and "Erased" is said
//                                        only once that frame's document keeps nothing (gofractally/psibase#3342)
//
// THE TEST APP is a document the node serves at every host (`/common/chainid`) at the host of an app the account
// has in its dock (SLOT_APP, default `tokens`), with this script's harness run in it: it uses `dock` of the node's
// own `/common/common-lib.js`, as any app's page (home.mjs does the same). `?slot=bare` is a page WITHOUT the
// library, which says to the dock only what this walk tells it to. Nothing of the chain is changed but the one
// account the walk makes.
//
//   PSIBASE_HOST=<the network's name> NODE_EXTRA_CA_CERTS=<ca.pem> [PLAYWRIGHT_CORE=<dir>] node slot.mjs <port>
//
// AS A BROWSER THAT KEEPS A FRAMED ORIGIN'S STORAGE APART for each top-level page (WebKit's rule, and an installed
// app's), with Vault e2e/partitioned.mjs loaded before this file. Only the step about the dock's own "Account & keys"
// differs there (`APART`):
//   VAULT_PARTITIONED=1 FRAMES_PARTITIONED=1 VAULT_APPROVE=1 node --import <Vault e2e>/partitioned.mjs slot.mjs <port>
//
// PLAYWRIGHT_CORE: lib.mjs. Not set: run from a directory that holds lib.mjs and node_modules/playwright-core.
// Headless Chromium only.
import { HOME, T, carryOn, check, done, needsNewAccounts, originOf, person, rand, root, shots, signUpAtWww, step } from "./lib.mjs";

/** This run plays a browser that keeps a framed origin's storage apart (Vault e2e/partitioned.mjs, loaded before this file). */
const APART = process.env.FRAMES_PARTITIONED === "1";

const A = `sl${rand()}`;
const APP = process.env.SLOT_APP ?? "tokens";
const HARNESS = "/common/chainid";
const SUPERVISOR = originOf("supervisor");
const at = (mode) => `${HARNESS}?slot=${mode}`;
/** The dock's own address of "Account & keys" as a page, as the dock writes it (Home `desk.ts` `keysPage`). */
const keysPage = (who) => `${SUPERVISOR}/sign-in.html?${new URLSearchParams({ step: "manage", app: "home", path: "/@supervisor/", account: who })}`;

/**
 * The tables' database of the supervisor's host, its version and its one store, as the host names them: THE HOST'S OWN
 * CONSTANTS (Supervisor host/storage-keys.ts, which imports nothing), handed into the frame's document as values (the
 * walk's last step). In the tree the file is taken from where it is; run from a flat copy, storage-keys.ts is beside
 * this script as a link to the tree's file (as Supervisor's first-contact.mjs is, lib.mjs).
 * THE FILE BESIDE THE SCRIPT IS TAKEN ONLY WHERE THE TREE'S IS NOT THERE (the import's own code for a module that is
 * not found): any other failure of the first import is thrown as it came. IMPORTED HERE, BEFORE ANY STEP: a copy
 * without the file ends before the walk has made an account or saved anything.
 */
const { HOST_TABLES_DB, HOST_TABLES_VERSION, HOST_TABLES_ROWS } = await import("../../../Supervisor/ui/src/host/storage-keys.ts").catch((e) => {
    if (e?.code !== "ERR_MODULE_NOT_FOUND") throw e;
    return import("./storage-keys.ts");
});

await needsNewAccounts("slot.mjs");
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
        window.slot.path = () => `${window.location.pathname}${window.location.search}${window.location.hash}`;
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
            // (A picture that is slow to arrive: this walk answers it after two seconds. The document's `load` waits for it.)
            if (new URLSearchParams(window.location.search).get("img")) {
                const slow = document.createElement("img");
                slow.id = "slot-slow";
                slow.src = "/slot-slow.png";
                slow.addEventListener("load", () => (window.slot.picture = performance.now()));
                document.body.append(slow);
            }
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

// The slow picture is answered by this walk, two seconds after it is asked for (in its own step, after every step that
// reads them: while a walk answers requests itself the browser's own headers of the others are not all reported to it).
const SLOW_MS = 2000;
// WHEN THE DOCK GAVE A FRAME ITS ADDRESS, AND WHEN IT UNCOVERED IT (the dock's own mark on the frame, `data-waiting`,
// which keeps it out of sight: dock.css), by the dock page's own clock.
await context.addInitScript((home) => {
    if (window.top !== window || window.location.origin !== home) return;
    window.__uncover = {};
    const watch = () => {
        const stage = document.getElementById("stage");
        if (!stage) return void setTimeout(watch, 5);
        const see = (frame) => {
            if (!(frame instanceof HTMLIFrameElement) || !frame.dataset.app) return;
            const entry = (window.__uncover[frame.dataset.app] = { made: performance.now(), shown: frame.dataset.waiting === undefined ? performance.now() : undefined });
            new MutationObserver(() => {
                if (entry.shown === undefined && frame.dataset.waiting === undefined) entry.shown = performance.now();
            }).observe(frame, { attributes: true, attributeFilter: ["data-waiting"] });
        };
        stage.querySelectorAll("iframe").forEach(see);
        new MutationObserver((changes) => changes.forEach((c) => c.addedNodes.forEach(see))).observe(stage, { childList: true });
    };
    watch();
}, HOME);

/** Every document a frame asked the node for, with who the browser said asked (`Sec-Fetch-Site`). */
const documents = [];
context.on("request", (request) => {
    if (request.resourceType() !== "document") return;
    const entry = { url: request.url(), site: undefined, dest: undefined };
    documents.push(entry);
    entry.read = request.allHeaders().then((h) => ((entry.site = h["sec-fetch-site"]), (entry.dest = h["sec-fetch-dest"])), () => undefined);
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
/** The dock's name for `app`, as it wrote it on the app's frame. */
const nameOf = (app) => page.evaluate((app) => document.querySelector(`#stage iframe[data-app="${app}"]`)?.title ?? "", app);
/**
 * THE DOCK'S COVER OVER A PAGE THAT LEFT (Home `slot.ts` `leftWords`): its words name the app, and it has the one
 * press that loads the app anew. Held by those two, not by the sentence.
 */
const left = async (app) => {
    const name = await nameOf(app);
    const said = await note();
    const press = page.locator('#note:not([hidden]) [data-do="slot-reload"]');
    const pressSays = (await press.isVisible().catch(() => false)) ? (await press.innerText()).trim() : "";
    return { ok: !!name && said.includes(name) && pressSays.includes(name), name, said, press: pressSays };
};
/** Whether the frame the dock made for `app` can be seen at all (the dock keeps a frame it has not uncovered out of sight). */
const inSight = (app) =>
    page.evaluate((app) => {
        const frame = document.querySelector(`#stage iframe[data-app="${app}"]`);
        return !!frame && frame.getClientRects().length > 0 && getComputedStyle(frame).visibility !== "hidden";
    }, app);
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
/** The dock's page is up as `A`, wherever the tab came from, with the store's answer for the account read. */
const dockUp = async () => {
    await carryOn(p, A, async () => new URL(page.url()).host === `home.${root}` && (await page.evaluate(() => window.__home?.account)) === A, 60000);
    await page.waitForFunction(() => window.__home.store.read === true, null, { timeout: T });
};
/** The dock's page loaded anew at `place`, as `A`, with the store's answer for the account read. */
const dockAt = async (place) => {
    await page.goto(`${HOME}${place}`);
    await dockUp();
};
/** Every step after the first is run whatever the one before it showed: each holds something of its own. */
const each = (label, fn) => step(p, label, fn, false);
const ready = (mode) => (f) => f.evaluate((m) => window.slot?.mode === m && window.slot.ready === true, mode);
/**
 * A PRESS AS A PERSON MAKES IT: the control is drawn, it is in the window (scrolled to, as a person scrolls), it is
 * the thing drawn at the point pressed, and the pointer goes down and up there.
 *
 * "DRAWN", "IN THE WINDOW" AND "AT THE POINT" ARE SAID OF ONE ELEMENT, the one found at the look and held from then
 * on. A pane of the dock's is drawn anew by replacing its elements when what it says changed (a panel opened just
 * after a load is, as its lists arrive: Home main.ts `fillPanel`), and the element the walk held is then no longer in
 * the page. A person sees the new one where the old one was, and presses that: THE WALK TAKES ITS CONTROL AGAIN, and
 * everything above is looked at anew for the element that is there now. Nothing is counted in time for it; it ends
 * with the step's own limit (`T`). A control that is replaced until then is not pressed, and the failure names it and
 * says how often it was replaced.
 */
const pressSeen = async (selector, what) => {
    const control = page.locator(selector).first();
    const end = Date.now() + T;
    const left = () => Math.max(1, end - Date.now());
    let replaced = 0;
    const neverStayed = () => new Error(`${what} (${selector}) was replaced ${replaced} times between the look and the press and never stayed in the page: it was not pressed (${T} ms)`);
    for (;;) {
        if (replaced > 0 && Date.now() >= end) throw neverStayed();
        // (Never drawn at all is the failure it was; after a replacing, the time that is left is the same step's.)
        await control.waitFor({ state: "visible", timeout: left() }).catch((e) => {
            throw replaced > 0 ? neverStayed() : e;
        });
        const held = await control.elementHandle({ timeout: left() }).catch(() => null);
        const inPage = () => (held ? held.evaluate((e) => e.isConnected).catch(() => false) : false);
        try {
            check(held, `${what} went from the page`);
            await held.waitForElementState("visible", { timeout: left() });
            await held.scrollIntoViewIfNeeded({ timeout: left() });
            // (A panel slides in: the control is looked at where it comes to rest, as a person waits for it.)
            let box = await held.boundingBox();
            for (const rest = Date.now() + 3000; Date.now() < rest; ) {
                await page.evaluate(() => new Promise((drawn) => requestAnimationFrame(() => requestAnimationFrame(drawn))));
                const next = await held.boundingBox();
                const still = !!box && !!next && box.x === next.x && box.y === next.y && box.width === next.width && box.height === next.height;
                box = next;
                if (still) break;
            }
            const view = page.viewportSize();
            check(box && box.x >= 0 && box.y >= 0 && box.x + box.width <= view.width && box.y + box.height <= view.height, `${what} is not in the window: ${JSON.stringify(box)} of ${JSON.stringify(view)}`);
            const x = box.x + box.width / 2;
            const y = box.y + box.height / 2;
            // (In the page still, and the thing drawn at the point: asked in one turn of the page, so nothing comes between the two.)
            const there = await held.evaluate((e, [x, y]) => {
                const at = document.elementFromPoint(x, y);
                return e.isConnected && !!at && (e === at || e.contains(at));
            }, [x, y]);
            check(there, `${what}: something else is drawn over it`);
            await page.mouse.click(x, y);
            // (Said, so that a run tells whether a press was taken again: nothing is hidden by it.)
            if (replaced > 0) console.log(`     taken again: ${what} was replaced ${replaced} time(s) between the look and the press; pressed where it is now`);
            return;
        } catch (e) {
            // (Whatever was said of an element that is no longer in the page is said of nothing: looked at anew.)
            if (await inPage()) throw e;
            replaced++;
        } finally {
            await held?.dispose().catch(() => undefined);
        }
    }
};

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

// WHERE THE FRAME'S STORAGE IS KEPT APART (gofractally/psibase#3338) the sign-in page framed by the dock sees none of
// what the sign-in pages kept, or a copy of its own that nothing at the top keeps true. THE KEYS ARE NOT SHOWN IN THE
// DOCK'S FRAME THERE: that page draws nothing and says so (`keys-not-here`), and the dock takes the tab to the page's
// own keys, with the place the person was at as the way back.
if (APART) await each(`THE DOCK'S OWN "Account & keys" WHERE THE FRAME IS KEPT APART (the account's panel): NOTHING is drawn in the dock's Keys slot at any look; the dock says it is opening it, with a bar; the tab goes to the sign-in page's own keys (step=manage, the place the person was at as the way back), which names ${A} and shows its key controls; Back from there is the place before, and the tab stays there; opened again, "Return to home" is the place before too`, async () => {
    const before = new URL(page.url());
    const place = `${before.pathname}${before.search}`;
    const tab = () => {
        try {
            return new URL(page.url());
        } catch {
            return undefined;
        }
    };
    const atKeys = () => tab()?.origin === SUPERVISOR && tab()?.pathname === "/sign-in.html";
    const atPlace = () => tab()?.origin === HOME && `${tab().pathname}${tab().search}` === place;
    const keysSlot = async () => (await slotOf("supervisor").catch(() => undefined))?.url() ?? "not there";
    /**
     * The account's panel and its "Account & keys", pressed as a person does; then every look until the tab is at the
     * sign-in page. Answers the dock's own line over the stage, as the dock's page showed it meanwhile (none: undefined).
     */
    const open = async () => {
        // (Read by the dock's page itself, from before the press: the line is gone with the page.)
        const line = page
            .waitForFunction(
                () => {
                    const e = document.getElementById("opening");
                    return e && !e.hidden && e.getClientRects().length > 0 ? { said: (e.querySelector("p")?.textContent ?? "").trim(), bar: !!e.querySelector("progress") } : false;
                },
                null,
                { timeout: T },
            )
            .then(
                (found) => found.jsonValue(),
                () => undefined,
            );
        await page.click("#me");
        await page.waitForSelector("#panel-me.open", { timeout: T });
        await page.locator('#panel-me.open [data-do="manage"]:visible').first().click({ timeout: T });
        for (const end = Date.now() + T; !atKeys(); ) {
            const f = await slotOf("supervisor").catch(() => undefined);
            const s = f ? await shown(f).catch(() => undefined) : undefined;
            // (What takes a press or a word. The page's shell, before its script has hidden the document, has neither: no text, and an empty link in its head.)
            const takes = (s?.controls ?? []).filter((c) => /^(button|input|select|textarea)/.test(c));
            // FAULT CAUGHT: the framed page draws from what this frame's own storage holds (the manage step from a copy of the account, or its first form where there is none).
            check(!s || (s.text === "" && takes.length === 0), `the dock's Keys slot, kept apart, shows "${s?.text.slice(0, 160)}" and ${takes.length} controls (it is at ${f?.url()}); the tab is at ${page.url()}`);
            // FAULT CAUGHT: the tab is not taken to the page's own keys (the page does not say its keys are not there, or the dock does not hear it).
            check(Date.now() < end, `the tab did not go to the sign-in page's own keys: it is at ${page.url()}; the Keys slot is ${await keysSlot()}`);
            await page.waitForTimeout(100);
        }
        // (Answered while the dock's page was there, or not at all: the wait for it is not carried into the next page.)
        return Promise.race([line, new Promise((none) => setTimeout(none, 2000, undefined))]);
    };
    /** The sign-in page's own keys, in the tab: its manage step for the dock, with the place before as the way back. Answers what was pressed on the way, if that page asked anything first. */
    const keysInTab = async (what) => {
        const drawn = () => page.evaluate(() => !document.getElementById("view-manage")?.hidden && document.querySelectorAll("#mg-body button").length > 0);
        // (A person whose session of the sign-in pages ran out is asked who they are there first: answered, and said below.)
        const did = await carryOn(p, A, async () => atKeys() && (await drawn()), T);
        const at = tab();
        // FAULT CAUGHT: the way back the round carries is the view's own address (the tab would come back to the frame that sent it away), or the dock's first page.
        check(at.searchParams.get("step") === "manage" && at.searchParams.get("app") === "home" && at.searchParams.get("path") === place && !at.searchParams.has("dock"), `${what}: the tab is at ${page.url()}, not at the sign-in page's manage step for home with ${place} as the way back`);
        const s = await shown(page.mainFrame());
        const buttons = await page.locator("#mg-body button:visible").count();
        check(s.text.includes(A) && buttons > 0, `${what}: the sign-in page's keys do not name ${A} with its key controls (${buttons} buttons): "${s.text.slice(0, 200)}"`);
        return { did, buttons };
    };
    /** Back at the dock, at the place before: the test app's page is up in its slot, no Keys slot is there, and the dock says nothing about one. */
    const atPlaceBefore = async (what) => {
        await dockUp();
        await slotAt(APP, ready("plain"));
        // FAULT CAUGHT: the view's own entry is left in the tab's history, or is the way back: the tab lands on the view, whose frame sends it away again.
        check(atPlace() && (await keysSlot()) === "not there", `${what}: the tab is at ${page.url()} and the Keys slot is ${await keysSlot()}; the place before is ${place}`);
        const line = page.locator("#opening:not([hidden])");
        check(!(await line.isVisible().catch(() => false)), `${what}: the dock still says "${await line.innerText().catch(() => "")}"`);
    };

    const line = await open();
    // FAULT CAUGHT: the stage is blank between the press and the sign-in page (no line of the dock's own, or one with no bar).
    check(line && /^Opening /.test(line.said) && line.bar, `between the press and the sign-in page the dock's line was ${JSON.stringify(line)}`);
    const first = await keysInTab(`after "Account & keys"`);
    await shot("keys-apart");
    await page.goBack();
    await atPlaceBefore("Back from the sign-in page's keys");

    await open();
    const second = await keysInTab(`after "Account & keys", opened again`);
    const home = page.locator("#mg-below button:visible", { hasText: "Return to home" });
    check((await home.count()) === 1, `the sign-in page's keys offer no "Return to home": "${(await page.locator("#mg-below").innerText().catch(() => "")).replace(/\s+/g, " ").trim()}"`);
    await home.click();
    await atPlaceBefore(`"Return to home"`);
    const pressed = [...first.did, ...second.did];
    return `nothing drawn in the Keys slot; the dock said "${line.said}" with a bar; the tab at /sign-in.html?step=manage with ${place} as the way back names ${A} (${first.buttons} buttons); Back and "Return to home" both end at ${place}${pressed.length ? `; on the way the sign-in page asked, and the walk ${pressed.join(", ")}` : ""}`;
});

if (!APART) await each(`THE DOCK'S OWN "Account & keys" (the account's panel): the sign-in page's manage step is drawn in the dock's Keys slot, names ${A}, shows its key controls, and one of them works (its Security tab shows other actions, its Account tab the first again)`, async () => {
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

await each(`AN APP'S FRAME LOADS THAT SAME PAGE IN ITS OWN SLOT (the test app says hello once more, then location.assign to supervisor/sign-in.html?step=manage for ${A}): the slot shows NOTHING of the keys view, neither ${A}'s name nor a single control; and the dock covers the slot: its words name the app and offer to load it anew`, async () => {
    await dockAt(`/@${APP}${at("plain")}`);
    const f = await slotAt(APP, ready("plain"));
    const word = await f.evaluate(() => window.slot.words.at(-1));
    await f.evaluate(
        ([to, word]) => {
            // (The extra hello: with the word of this load if the dock gave one, as a page that means to be believed would.)
            window.slot.say({ type: "hello", path: window.slot.path(), ...(word ? { word } : {}) });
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
    const cover = await left(APP);
    check(cover.ok && !(await inSight(APP)), `the dock does not cover the slot of a page that left (a hello from before the load was taken for this one's): ${JSON.stringify({ ...cover, inSight: await inSight(APP) })}`);
    return `the slot is at ${new URL(stillThere).pathname}, blank (no text, no control), out of sight; the dock: "${cover.said.slice(0, 80)}"`;
});

await each(`A HELLO IS A GREETING ONLY WITH THIS LOAD'S WORD AND THE PATH THE DOCK LOADED: a page of the app with no library says nothing (the dock says it cannot open here), then says hello with no word and with the word of an EARLIER load: the dock's words stay; with this load's word and its own path they go, and the word is then given to no one who asks. On a fresh load, this load's word with ANOTHER path covers the slot for good: the same page's right hello after it lifts nothing`, async () => {
    // (A word of an earlier load of this slot; and: a page that has greeted is not given the word again.)
    await dockAt(`/@${APP}${at("plain")}`);
    const first = await slotAt(APP, ready("plain"));
    await page.waitForTimeout(1500);
    const old = await first.evaluate(() => window.slot.words.at(-1));
    const had = await first.evaluate(() => window.slot.words.length);
    await first.evaluate(() => window.slot.say({ type: "ask-word" }));
    await page.waitForTimeout(1000);
    // FAULT CAUGHT: the dock hands the word to whoever asks after the page has greeted (another document in the frame could ask).
    check((await first.evaluate(() => window.slot.words.length)) === had, `a page that had greeted asked for the word and was given it again (${had} -> ${await first.evaluate(() => window.slot.words.length)})`);

    await dockAt(`/@${APP}${at("bare")}`);
    let f = await slotAt(APP, ready("bare"));
    await page.waitForFunction(() => !document.getElementById("note").hidden, null, { timeout: 10000 }).catch(() => undefined);
    check(CANNOT.test(await note()), `a page that said nothing is not said to be missing; the dock says: "${await note()}"`);
    await f.evaluate(() => window.slot.say({ type: "hello", path: window.slot.path() }));
    await page.waitForTimeout(1200);
    // FAULT CAUGHT: the dock takes a hello with no word for the greeting.
    check(CANNOT.test(await note()), "a hello with NO word took the dock's words away: it was taken for the page's greeting");
    let now = await f.evaluate(() => window.slot.words.at(-1));
    check(typeof old === "string" && old && typeof now === "string" && now && old !== now, `the dock gave no fresh word at each load (an earlier load: ${JSON.stringify(old)}, this one: ${JSON.stringify(now)})`);
    await f.evaluate((word) => window.slot.say({ type: "hello", word, path: window.slot.path() }), old);
    await page.waitForTimeout(1200);
    // FAULT CAUGHT: the dock takes a hello with any word (an earlier load's) for the greeting.
    check(CANNOT.test(await note()), "a hello with the word of an EARLIER load took the dock's words away");
    await f.evaluate((word) => window.slot.say({ type: "hello", word, path: window.slot.path() }), now);
    await page.waitForFunction(() => document.getElementById("note").hidden, null, { timeout: 10000 }).catch(() => undefined);
    // FAULT CAUGHT: the dock never takes a greeting (a word it gave is not the one it waits for, or the path it loaded is not the one it compares).
    check((await note()) === "" && (await inSight(APP)), `a hello with this load's word and the page's own path did not uncover the slot: "${await note()}"`);

    // THE RIGHT WORD, ANOTHER PATH: the page moved. The slot is covered and stays so.
    await dockAt(`/@${APP}${at("bare")}`);
    f = await slotAt(APP, ready("bare"));
    await f.waitForFunction(() => window.slot.words.length > 0, null, { timeout: 10000 });
    now = await f.evaluate(() => window.slot.words.at(-1));
    await f.evaluate(([word, path]) => window.slot.say({ type: "hello", word, path }), [now, `${HARNESS}?slot=plain`]);
    await page.waitForTimeout(1200);
    let cover = await left(APP);
    // FAULT CAUGHT: the dock greets a document that is not at the path it loaded (it does not read the hello's path).
    check(cover.ok && !(await inSight(APP)), `a hello with this load's word and another path (${HARNESS}?slot=plain; the dock loaded ${at("bare")}) did not cover the slot: ${JSON.stringify({ ...cover, inSight: await inSight(APP) })}`);
    const words = await f.evaluate(() => window.slot.words.length);
    await f.evaluate((word) => window.slot.say({ type: "hello", word, path: window.slot.path() }), now);
    await f.evaluate(() => window.slot.say({ type: "ask-word" }));
    await page.waitForTimeout(1200);
    cover = await left(APP);
    // FAULT CAUGHT: the word outlives the page's move (a page that said another path is greeted by saying the right one after).
    check(cover.ok && !(await inSight(APP)), `after a hello with another path, the right hello uncovered the slot: ${JSON.stringify({ ...cover, inSight: await inSight(APP) })}`);
    check((await f.evaluate(() => window.slot.words.length)) === words, "a page whose word is dead asked for it and was given one");
    return `no word, an earlier load's word: not greeted; this load's word and the page's path: greeted, and the word given no more; this load's word with another path: covered ("${cover.said.slice(0, 50)}", "${cover.press}"), and the right hello after it lifts nothing`;
});

await each(`THE FRAME LOADS ANOTHER PAGE OF ITS OWN APP BY ITSELF (location.assign to ${at("second")}, a load the dock did not start): the slot is covered, the dock's words name the app and offer to load it anew; the page in it is given no word, at its library's asking or by hand, is not told the account, and a hello with the earlier load's word changes nothing. The dock's press brings the app back, greeted`, async () => {
    await dockAt(`/@${APP}${at("plain")}`);
    const f = await slotAt(APP, ready("plain"));
    check(await inSight(APP), "the test app's slot is not in sight after its greeting");
    const old = await f.evaluate(() => window.slot.words.at(-1));
    await f.evaluate((to) => window.location.assign(to), at("second"));
    const there = await slotAt(APP, ready("second"), 20000);
    await page.waitForTimeout(3500);
    const seen = async () => ({ words: await there.evaluate(() => window.slot.words.length), account: await there.evaluate(() => window.slot.hello?.account ?? null), inSight: await inSight(APP), cover: await left(APP) });
    let s = await seen();
    // FAULT CAUGHT: the dock gives its word to (or answers the ask-word of) a document it did not load, and greets it.
    check(s.words === 0, `the page the frame loaded by itself was given a word (${s.words}): its library's ask-word was answered, or the word was posted at its load`);
    check(s.account === null, `the page the frame loaded by itself was told the dock's account: ${s.account}`);
    // FAULT CAUGHT: a load the dock did not start is shown as the app.
    check(!s.inSight, "the slot is in sight with a page the dock did not load in it");
    check(s.cover.ok, `the dock's cover does not name the app with a press to load it anew: ${JSON.stringify(s.cover)}`);
    await there.evaluate(() => window.slot.say({ type: "ask-word" }));
    await there.evaluate(([word]) => window.slot.say({ type: "hello", word, path: window.slot.path() }), [old]);
    await page.waitForTimeout(1200);
    s = await seen();
    check(s.words === 0 && !s.inSight && s.cover.ok, `asked by hand and greeted with the earlier load's word, the page got: ${JSON.stringify(s)}`);
    await shot("own-origin-move");
    // THE ONE PRESS: the dock loads the app anew, and its page is greeted.
    await page.locator('#note:not([hidden]) [data-do="slot-reload"]').click();
    const back = await slotAt(APP, async (x) => new URL(x.url()).host === `${APP}.${root}` && (await x.evaluate(() => window.slot?.ready === true && !!window.slot.hello?.account)), 20000).catch(() => undefined);
    // FAULT CAUGHT: the cover's press loads nothing, or what it loads is not greeted.
    check(back && (await inSight(APP)) && (await note()) === "", `the dock's press did not bring the app back: the slot is at ${(await slotOf(APP))?.url()}, the dock says "${await note()}"`);
    return `covered (out of sight), "${s.cover.said.slice(0, 50)}", "${s.cover.press}"; no word given, account not told; the press brought back ${new URL(back.url()).pathname}${new URL(back.url()).search}`;
});

await each(`A LINK TO ANOTHER PAGE OF THE APP, pressed in its slot: the frame does not load it by itself (no request for it that the app's own page made reaches the node); the dock loads it, and the page arrives, greeted`, async () => {
    await dockAt(`/@${APP}${at("plain")}`);
    const f = await slotAt(APP, ready("plain"));
    const from = documents.length;
    await f.click("#slot-next");
    const target = `${originOf(APP)}${at("second")}`;
    const arrived = await slotAt(APP, ready("second"), 20000).catch(() => undefined);
    // (What the browser said of each request is read before anything is held of it.)
    await Promise.all(documents.slice(from).map((d) => d.read));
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

await each(`THE WALLET'S /approve UNDER THE DOCK: its page sends the visitor on to /approve.html, a document of its own. It asks the dock; the frame does not replace its own document: /approve.html arrives in the wallet's slot, in sight, with no cover`, async () => {
    const query = `?request=slot-walk&user=${A}`;
    const from = documents.length;
    await dockAt(`/@tokens/approve${query}`);
    const arrived = await slotAt("tokens", async (x) => new URL(x.url()).pathname === "/approve.html" && (await x.evaluate(() => document.readyState === "complete")), 30000).catch(() => undefined);
    await page.waitForTimeout(3500);
    await Promise.all(documents.slice(from).map((d) => d.read));
    const asked = documents.slice(from).filter((d) => d.url.startsWith(`${originOf("tokens")}/approve`)).map((d) => `${new URL(d.url).pathname} (${d.site})`);
    const state = { at: (await slotOf("tokens"))?.url() ?? "no frame", inSight: await inSight("tokens"), note: await note(), asked };
    // FAULT CAUGHT: the page replaces its own document (`location.replace`): a load the dock did not start, covered.
    check(arrived && new URL(arrived.url()).search === query, `/approve.html${query} did not arrive in the wallet's slot: ${JSON.stringify(state)}`);
    check(!asked.some((d) => d.includes("same-origin")), `the wallet's frame asked for a document itself: ${asked.join(", ")}`);
    check(state.inSight && state.note === "", `the wallet's approval page is covered: ${JSON.stringify(state)}`);
    const text = (await shown(arrived)).text;
    check(text !== "", "the wallet's approval page shows nothing");
    return `documents asked for: ${asked.join(", ")}; the slot shows: "${text.slice(0, 70)}"`;
});

await each(`A PAGE WITH A SLOW PICTURE (answered after ${SLOW_MS} ms) is uncovered when its library has started, not when the picture has arrived`, async () => {
    const picture = `${originOf(APP)}/slot-slow.png`;
    await context.route(picture, async (route) => {
        await new Promise((r) => setTimeout(r, SLOW_MS));
        await route.fulfill({ status: 200, contentType: "image/png", body: Buffer.from("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==", "base64") });
    });
    await dockAt(`/@${APP}${at("plain")}&img=1`);
    const f = await slotAt(APP, ready("plain"));
    await f.waitForFunction(() => window.slot.picture !== undefined, null, { timeout: 15000 });
    await context.unroute(picture);
    const t = await page.evaluate((app) => window.__uncover[app], APP);
    check(t && t.shown !== undefined, `the dock never uncovered the slot: ${JSON.stringify(t ?? null)}`);
    const ms = Math.round(t.shown - t.made);
    const shownBeforePicture = await f.evaluate(() => window.slot.picture);
    // FAULT CAUGHT: the page's greeting waits for the frame's load (the hello answers only a word posted at the load).
    check(ms < SLOW_MS, `the slot was uncovered ${ms} ms after the dock gave the frame its address: it waited for the picture (${SLOW_MS} ms)`);
    console.log(`     measured: frame given its address -> uncovered: ${ms} ms (the picture arrived ${Math.round(shownBeforePicture)} ms into the frame's document)`);
    return `uncovered after ${ms} ms`;
});

// "ERASE WHAT THIS BROWSER KEPT" (gofractally/psibase#3342). What the person and their apps saved on this device is
// kept by the supervisor in the storage of THE ONE FRAME OF ITS HOST THAT THE DOCK HOLDS, and that frame erases it, at
// the dock's word, from the one press in Home's settings. The sign-in page offers no erasing any more: a page of its
// own may be given storage of its own by the browser, and would erase a copy.
//
// HELD BY WHAT THAT FRAME'S DOCUMENT KEEPS, READ INSIDE IT, in both modes: by its own doors for a test (Supervisor
// host-entry.ts `outsideHosts`, `backgroundSends`) and from its own storage for the plugins' tables. Where the browser
// keeps a frame's storage apart (`APART`) that is the storage kept for the dock's page, and the same document reads
// and erases it. (What the rig does not reach there: Vault e2e/partitioned.mjs keeps a document's storage apart and not
// a worker's, so what the supervisor's worker stores itself is not what is read in that mode.)
//
// THE LAST STEP: after it nothing the walk's account saved on this device is left. It reads no request's headers, and
// the step before it has taken its own answering of requests away.
/**
 * The tables' database of the supervisor's host, its version and its one store, as the host names them (imported at
 * the top of this file, before any step). Every open below asks for that version.
 */
const TABLES = [HOST_TABLES_DB, HOST_TABLES_VERSION, HOST_TABLES_ROWS];
/** A host of files that is nobody's: the line the walk puts in the supervisor's list for the test app. */
const WALK_HOST = `x-files.slot-walk-${A}.example`;
/** The one frame of the supervisor's host that the dock's page holds (Home carry.ts `startHostFrame`), by the element's own id, once it has said hello. */
const hostFrame = async () => {
    const element = await page.waitForSelector('#iframe-client-host[data-ready="1"]', { state: "attached", timeout: T });
    const f = await element.contentFrame();
    check(f && f.url().startsWith(`${SUPERVISOR}/host.html`), `the dock's frame of the supervisor's host is at ${f?.url()}`);
    return f;
};
/**
 * WHAT THE FRAME'S DOCUMENT KEEPS, read inside it: the rows of the plugins' tables (of every account), and for the
 * walk's account its list of outside hosts and its background switches. A database that is not there is not asked
 * for by name; one that is, is opened as the host opens it.
 */
const keptIn = (f) =>
    f.evaluate(
        async ([who, tables, version, storeName]) => {
            const rows = !(await indexedDB.databases()).some((d) => d.name === tables)
                ? 0
                : await new Promise((resolve, reject) => {
                      const open = indexedDB.open(tables, version);
                      // (THE STEP IS A COPY of the host's, Supervisor host/storage-keys.ts `upgradeHostTables` (the store made where it lacks, emptied below version 2): it runs inside the frame's document, where only text and values reach.)
                      open.onupgradeneeded = (event) => (!open.result.objectStoreNames.contains(storeName) ? open.result.createObjectStore(storeName) : event.oldVersion < 2 ? open.transaction.objectStore(storeName).clear() : undefined);
                      open.onerror = () => reject(open.error);
                      open.onsuccess = () => {
                          const db = open.result;
                          db.onversionchange = () => db.close();
                          const count = db.transaction(storeName, "readonly").objectStore(storeName).count();
                          count.onsuccess = () => (db.close(), resolve(count.result));
                          count.onerror = () => (db.close(), reject(count.error));
                      };
                  });
            return { rows, hosts: (await window.outsideHosts.list(who)).map((l) => `${l.app}: ${l.host}`), switches: (await window.backgroundSends.list(who)).map((s) => s.app) };
        },
        [A, ...TABLES],
    );
/** The walk's own three things, put in the frame's storage by the frame's document: a line, a switch, and a row as a plugin's table holds one ([chain id, user, app, table, the key's bytes]; the row's bytes). */
const putIn = (f) =>
    f.evaluate(
        async ([who, app, host, tables, version, storeName]) => {
            await window.outsideHosts.set(who, app, app, host, true);
            await window.backgroundSends.set(who, app, true);
            const chain = await fetch("/common/chainid", { credentials: "same-origin" }).then((r) => r.json());
            await new Promise((resolve, reject) => {
                const open = indexedDB.open(tables, version);
                // (THE STEP, A COPY as in `keptIn`: it runs inside the frame's document.)
                open.onupgradeneeded = (event) => (!open.result.objectStoreNames.contains(storeName) ? open.result.createObjectStore(storeName) : event.oldVersion < 2 ? open.transaction.objectStore(storeName).clear() : undefined);
                open.onerror = () => reject(open.error);
                open.onsuccess = () => {
                    const db = open.result;
                    db.onversionchange = () => db.close();
                    const tx = db.transaction(storeName, "readwrite");
                    tx.objectStore(storeName).put(new TextEncoder().encode("put there by the slot walk"), [chain, who, app, "slot-walk", new Uint8Array([0]).buffer]);
                    tx.oncomplete = () => (db.close(), resolve());
                    tx.onerror = tx.onabort = () => (db.close(), reject(tx.error));
                };
            });
        },
        [A, APP, WALK_HOST, ...TABLES],
    );
/**
 * THE RIG THAT SHOWS "ERASED" COMES ONLY AFTER: the frame's tables are held in ONE TRANSACTION OF THE WALK'S, kept
 * going by asking it how many rows there are, again and again, until it is let go. An erasing empties those rows
 * first, in a transaction of its own, which the browser does not start while this one goes on: the frame cannot
 * answer the dock until the walk lets go. `turns` counts the askings; `rows` is the last answer.
 */
const holdTables = (f) =>
    f.evaluate(
        ([tables, version, storeName]) =>
            new Promise((resolve, reject) => {
                const open = indexedDB.open(tables, version);
                // (THE STEP, A COPY as in `keptIn`: it runs inside the frame's document.)
                open.onupgradeneeded = (event) => (!open.result.objectStoreNames.contains(storeName) ? open.result.createObjectStore(storeName) : event.oldVersion < 2 ? open.transaction.objectStore(storeName).clear() : undefined);
                open.onerror = () => reject(open.error);
                open.onsuccess = () => {
                    const db = open.result;
                    db.onversionchange = () => db.close();
                    const tx = db.transaction(storeName, "readwrite");
                    const store = tx.objectStore(storeName);
                    const held = (window.__slotHold = { on: true, turns: 0, rows: -1, over: false });
                    const turn = () => {
                        const count = store.count();
                        count.onsuccess = () => {
                            held.rows = count.result;
                            held.turns++;
                            if (held.on) turn();
                        };
                    };
                    tx.oncomplete = tx.onabort = () => ((held.over = true), db.close());
                    turn();
                    resolve();
                };
            }),
        TABLES,
    );
const heldNow = (f) => f.evaluate(() => ({ ...window.__slotHold }));

await each(`"ERASE WHAT THIS BROWSER KEPT" IS IN HOME'S SETTINGS AND NOWHERE ELSE, AND THE FRAME OF THE SUPERVISOR'S HOST THAT THE DOCK HOLDS DOES IT: the sign-in page's accounts screen offers no erasing (at the top${APART ? "" : ", and in the dock's Keys slot"}); a table row, a host line and a background switch put in that frame's storage for ${A} are shown by Settings' "Apps"; the last card of "General" asks first, and a key pressed twice on it erases nothing; while the walk holds the frame's tables the press is busy, "Cancel" is not taken and nothing is said; "Erased" is said once the frame has answered, and nothing is left in the frame's document; "Apps" then shows neither the line nor the switch, with no load of the page`, async () => {
    const OFFER = /Erase what this browser kept/i;
    const manageDrawn = (x) => x.evaluate(() => !document.getElementById("view-manage")?.hidden && document.querySelectorAll("#mg-body button").length > 0).catch(() => false);

    // THE SIGN-IN PAGE'S ACCOUNTS SCREEN, AT THE TOP: no erasing is offered there.
    await page.goto(`${SUPERVISOR}/sign-in.html?${new URLSearchParams({ step: "manage", app: APP, path: "/" })}`);
    await carryOn(p, A, async () => new URL(page.url()).origin === SUPERVISOR && (await manageDrawn(page.mainFrame())), T);
    const top = await shown(page.mainFrame());
    check(top.text.includes(A), `the sign-in page's accounts screen, at the top, does not name ${A}: "${top.text.slice(0, 200)}"`);
    // FAULT CAUGHT: the sign-in page still offers the erasing (it would erase the storage of a page of its own).
    check(!OFFER.test(top.text) && (await page.locator("#mg-kept, #btn-erase").count()) === 0, `the sign-in page's accounts screen, at the top, offers to erase what this browser kept: "${top.text.slice(0, 300)}"`);

    await dockAt(`/@${APP}${at("plain")}`);
    await slotAt(APP, ready("plain"));
    // THE SAME SCREEN IN THE DOCK'S KEYS SLOT (where the frame is not kept apart; kept apart, nothing is drawn there: the step above).
    if (!APART) {
        await pressSeen("#me", "the bar's account button");
        await page.waitForSelector("#panel-me.open", { timeout: T });
        await pressSeen('#panel-me.open [data-do="manage"]:visible', `"Account & keys" in the account's panel`);
        const keys = await slotAt("supervisor", async (x) => new URL(x.url()).pathname === "/sign-in.html" && (await manageDrawn(x)));
        const framed = await shown(keys);
        check(framed.text.includes(A), `the dock's Keys view does not name ${A}: "${framed.text.slice(0, 200)}"`);
        // FAULT CAUGHT: the control is still offered where the page is framed by the dock.
        check(!OFFER.test(framed.text) && (await keys.locator("#mg-kept, #btn-erase").count()) === 0, `the dock's Keys view offers to erase what this browser kept: "${framed.text.slice(0, 300)}"`);
        await dockAt(`/@${APP}${at("plain")}`);
        await slotAt(APP, ready("plain"));
    }

    // (No load of the dock's page from here to the end: this mark of the walk's on its window is still there then.)
    await page.evaluate(() => void (window.__slotErase = "this load"));
    const host = await hostFrame();
    await putIn(host);
    const LINE = `${APP}: ${WALK_HOST}`;
    const has = (kept) => kept.rows >= 1 && kept.hosts.includes(LINE) && kept.switches.includes(APP);
    const before = await keptIn(host);
    check(has(before), `what the walk put in the frame's storage is not there: ${JSON.stringify(before)}`);

    // HOME'S SETTINGS, by the account's panel. Wide: "General" stands open beside the list of sections.
    const sectionShown = (id) =>
        page.waitForFunction((id) => document.querySelector("#settings .st-pane")?.dataset.section === id, id, { timeout: T }).catch(async () => {
            throw new Error(`Settings does not show "${id}": the dock's page is at ${page.url()} as ${JSON.stringify(await page.evaluate(() => ({ account: window.__home?.account ?? null, active: window.__home?.active ?? null })).catch(() => null))}`);
        });
    const toSection = async (id) => {
        await pressSeen(`#settings .st-list [data-settings-go="${id}"]`, `the list's row for "${id}"`);
        await sectionShown(id);
    };
    await pressSeen("#me", "the bar's account button");
    await page.waitForSelector("#panel-me.open", { timeout: T });
    await pressSeen('#panel-me.open [data-do="me-settings"]:visible', `"Settings" in the account's panel`);
    await sectionShown("general");

    // WHAT SETTINGS SHOWS OF THE SUPERVISOR'S RECORDS BEFORE: the line and the switch.
    await toSection("apps");
    const line = page.locator(`#settings [data-do="host-remove"][data-host="${WALK_HOST}"]`);
    const turned = page.locator(`#settings [data-do="background"][data-app="${APP}"]`);
    await line.waitFor({ state: "visible", timeout: T }).catch(() => undefined);
    await turned.waitFor({ state: "visible", timeout: T }).catch(() => undefined);
    check((await line.count()) === 1 && (await turned.count()) === 1, `Settings' "Apps" does not show what the frame keeps for ${A}: ${await line.count()} lines for ${WALK_HOST}, ${await turned.count()} switches for ${APP}; the frame keeps ${JSON.stringify(await keptIn(host))}`);
    await toSection("general");

    // THE CARD: the last of "General", and its press is taken (the frame said hello and named the word).
    const first = page.locator("#settings #erase-kept");
    await page.locator("#settings #erase-kept:not([disabled])").waitFor({ state: "visible", timeout: T }).catch(() => undefined);
    const card = await page.evaluate(() => {
        const press = document.querySelector("#settings #erase-kept");
        const cards = [...document.querySelectorAll('#settings .st-pane[data-section="general"] .st-card')];
        return { there: !!press, last: !!press && cards.at(-1)?.contains(press) === true, off: press?.hasAttribute("disabled") ?? null, said: (document.querySelector("#settings #erase-said")?.textContent ?? "").trim() };
    });
    // FAULT CAUGHT: the card is not drawn, or not where it is said to be; or the frame's hello does not name the word, and the press is disabled.
    check(card.there && card.last && card.off === false, `"Erase what this browser kept" in Settings' "General": ${JSON.stringify(card)}`);

    // THE KEYBOARD: the first press asks and the keyboard then stands on "Cancel". The same key again puts the question away. Nothing is erased.
    await first.scrollIntoViewIfNeeded();
    await first.focus();
    await page.keyboard.press("Enter");
    await page.locator("#settings #erase-confirm").waitFor({ state: "visible", timeout: T });
    const asked = await page.evaluate(() => ({ says: (document.querySelector("#settings #erase-ask")?.textContent ?? "").trim(), on: document.activeElement?.id ?? "" }));
    check(/every account/.test(asked.says), `the first press asks: "${asked.says}"`);
    // FAULT CAUGHT: the first press erases.
    check(has(await keptIn(host)), `THE FIRST PRESS ERASED: the frame keeps ${JSON.stringify(await keptIn(host))}`);
    // FAULT CAUGHT: after the first press the keyboard is on nothing, or on "Erase".
    check(asked.on === "erase-no", `after the first press the keyboard is on "${asked.on}", not on "Cancel"`);
    await page.keyboard.press("Enter");
    await first.waitFor({ state: "visible", timeout: T });
    check((await page.locator("#settings #erase-confirm").count()) === 0 && (await page.locator("#settings #erase-said").count()) === 0, "the same key again did not put the question away and say nothing");
    // FAULT CAUGHT: a key pressed twice on the first press erases.
    check(has(await keptIn(host)), `A KEY PRESSED TWICE ERASED: the frame keeps ${JSON.stringify(await keptIn(host))}`);

    // THE POINTER: the first press, then "Erase" on the question, WITH THE FRAME'S TABLES HELD BY THE WALK.
    await pressSeen("#settings #erase-kept", `"Erase what this browser kept"`);
    await page.locator("#settings #erase-yes").waitFor({ state: "visible", timeout: T });
    await shot("erase-asked");
    await holdTables(host);
    await pressSeen("#settings #erase-yes", `"Erase", on the question`);
    await page.locator('#settings #erase-yes[aria-busy="true"]').waitFor({ state: "visible", timeout: T }).catch(() => undefined);
    // (Four looks, each after the walk's hold has asked a hundred more times: nothing is counted in time.)
    const looks = [];
    for (let look = 0; look < 4; look++) {
        const from = (await heldNow(host)).turns;
        for (const end = Date.now() + T; (await heldNow(host)).turns < from + 100; ) {
            check(Date.now() < end, `the walk's hold on the frame's tables stopped: ${JSON.stringify(await heldNow(host))}`);
            await page.waitForTimeout(50);
        }
        const drawn = await page.evaluate(() => {
            const yes = document.querySelector("#settings #erase-yes");
            const no = document.querySelector("#settings #erase-no");
            return { busy: yes?.getAttribute("aria-busy") === "true" && yes.disabled === true, bar: !!yes?.querySelector("progress"), cancelOff: no?.disabled === true, said: (document.querySelector("#settings #erase-said")?.textContent ?? "").trim() };
        });
        looks.push({ ...drawn, rows: (await heldNow(host)).rows, hosts: (await host.evaluate((who) => window.outsideHosts.list(who), A)).length });
    }
    await shot("erase-running");
    check(looks.every((l) => l.rows >= 1 && l.hosts >= 1), `the walk's hold did not keep the erasing from ending: ${JSON.stringify(looks)}`);
    // FAULT CAUGHT: "Erased" (or anything) is said before the frame has answered: at the press, or on a clock.
    check(looks.every((l) => l.said === ""), `while the frame had not answered, Home said: ${JSON.stringify(looks.map((l) => l.said))}`);
    // FAULT CAUGHT: the press shows no progress on itself, or "Cancel" is still taken while the erasing runs.
    check(looks.every((l) => l.busy && l.bar && l.cancelOff), `while the erasing ran the two presses were: ${JSON.stringify(looks)}`);
    await host.evaluate(() => void (window.__slotHold.on = false));

    const said = page.locator("#settings #erase-said");
    await said.waitFor({ state: "visible", timeout: T });
    const words = (await said.innerText()).trim();
    const after = await keptIn(host);
    const keyboard = await page.evaluate(() => document.activeElement?.id ?? "");
    await shot("erased");
    // FAULT CAUGHT: the frame's answer is not taken, or a failure is said as done.
    check(words === "Erased. Nothing the apps saved is left in this browser.", `once the frame answered Home says: "${words}"`);
    // FAULT CAUGHT: "Erased" is said of a storage that still keeps something (the erasing ran somewhere else than in this frame's storage, or not at all).
    check(after.rows === 0 && after.hosts.length === 0 && after.switches.length === 0, `Home says "Erased" and the frame's document still keeps ${JSON.stringify(after)}`);
    // FAULT CAUGHT: the keyboard is left on nothing when the question goes.
    check(keyboard === "erase-kept", `after the answer the keyboard is on "${keyboard}", not on the first press`);

    // WHAT SETTINGS SHOWS OF THE SUPERVISOR'S RECORDS AFTER, with no load of the page: neither the line nor the switch.
    await toSection("apps");
    await line.waitFor({ state: "detached", timeout: 10000 }).catch(() => undefined);
    await turned.waitFor({ state: "detached", timeout: 10000 }).catch(() => undefined);
    const still = { lines: await line.count(), switches: await turned.count(), load: await page.evaluate(() => window.__slotErase ?? null) };
    check(still.load === "this load", "the dock's page was loaded anew on the way: what it shows now is no word on what it showed without a load");
    // FAULT CAUGHT: Home goes on showing what it read of the supervisor's records before the erasing (the lines are not marked unread; the list is not told).
    check(still.lines === 0 && still.switches === 0, `after "Erased", with no load of the page, Settings' "Apps" still shows ${still.lines} lines for ${WALK_HOST} and ${still.switches} switches for ${APP}`);
    return `no erasing on the sign-in page's accounts screen; before: ${before.rows} rows, ${before.hosts.length} lines, ${before.switches.length} switches in the frame's document, shown by "Apps"; the first press asked ("${asked.says}") and a key pressed twice erased nothing; held: ${looks.length} looks busy, "Cancel" off, nothing said, ${looks.at(-1).rows} rows still there; then "${words}" and the frame's document keeps ${JSON.stringify(after)}; "Apps" shows neither`;
});

await done();
