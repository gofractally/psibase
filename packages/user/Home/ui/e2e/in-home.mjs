// AN APP'S PAGE WHEREVER IT IS, for a walk: the tab's own document, or Home's frame of the app.
//
// An app is used in Home, never at its own address (gofractally/psibase#2892): a tab sent to
// `https://<app>.<network>/<path>` ends at `https://home.<network>/@<app>/<path>` with the app's page in Home's
// frame. A walk written for an app at its own address drove the TAB'S document, and finds nothing there now. What
// is here lets one walk drive the app's page in either place, so the same file passes on a network whose app still
// draws at its own address and on one whose app hands its tab to Home.
//
//   import { appIn } from "<...>/Home/ui/e2e/in-home.mjs";
//   const wallet = appIn(page, "tokens", root);     // `root`: the network's host, "psibase.localhost:8080"
//   await wallet.open("/token/3");                  // the address as a person types it; waits for the app's page
//   await wallet.locator("main").waitFor();         // in the app's document, wherever it is
//   wallet.at()                                     // the app's own address now (a URL), or undefined: not open here
//   wallet.where()                                  // "home" | "tab" | undefined
//   const loads = wallet.loads();                   // counts, from here on, each load of the app's page as a document
//
//   const page = appIn(tab, "tokens", root).asPage();   // FOR A LONG WALK: `tab`, answering as the app's document
//
// `asPage()` is the tab with one difference: what a DOCUMENT answers (a locator, `evaluate`, `url()`, a wait for a
// selector) is answered by the app's document while the tab shows it, in Home's frame or as the tab itself, and by
// the tab's own document otherwise (the sign-in page, another site). What a TAB answers (a screenshot, the
// keyboard, the window's size, its events, its frames) is the tab's as ever, and `page.tab` is the tab itself.
// `goto` of the app's own address is the address typed into the tab; it returns when the app's page has drawn,
// in either place, or the tab has come to rest somewhere else (the sign-in page). `waitForURL` is of the app's own
// address too, AND OF A PAGE THAT HAS DRAWN THERE: an app's address at the top of the tab, in the moment before
// that document hands the tab to Home, is not yet the place (a walk that typed its next address then was overtaken
// by the hand-over still on its way, and ended where the step before had sent it).
//
// TWO THINGS THIS LEAVES TO THE WALK. A page that moves on from the address typed (an app whose `/` goes to a place
// of the account's) is opened with `goto` and waited for with `shown()`: `open(path)` waits for that very place.
// And a page that comes up INSTEAD of the app (the sign-in page, the store's "Add it to open the link") is the
// walk's to answer, in the `between` that `open` and `shown` call while they wait.
//
// A LOCATOR IS BOUND WHERE IT IS MADE: one made while the tab is Home is in Home's frame of the app and is found
// again whenever Home makes that frame again; one made while the tab is anywhere else is in the tab. So make a
// locator after the page is open, not before the `goto` that opens it.
//
// A QUESTION'S SHEET (an app's `/approve.html` that Home shows over the app that asked) is not the app's page and is
// never what `appIn` answers. A walk that presses in one waits for it with `sheetIn`, at the foot of this file:
//
//   import { sheetIn } from "<...>/Home/ui/e2e/in-home.mjs";
//   const sheet = await sheetIn(page, "tokens", root);   // the sheet's frame, once Home lets a press through to it
//   await sheet.locator("#decline").click();             // and then the walk checks that the answer landed
//
// It needs a Playwright Page and nothing else: no library of Home's and no browser of its own. `sheetIn` is held
// by a check of its own with no chain, in-home.selftest.mjs.

const hostOf = (url) => {
    try {
        return new URL(url).host;
    } catch {
        return "";
    }
};
const pathOf = (url) => {
    try {
        return new URL(url).pathname;
    } catch {
        return "";
    }
};

/** How long `open` and a `goto` wait for the app's page before saying where the tab is instead. */
const OPEN_MS = 60000;
/** How often the tab is looked at while waiting. */
const LOOK_MS = 150;

// What a document answers, of a Playwright Page: made in it (a locator) ...
const MADE_IN_IT = new Set(["locator", "getByRole", "getByText", "getByTestId", "getByLabel", "getByPlaceholder", "getByTitle", "getByAltText", "frameLocator"]);
// ... or asked of it.
const ASKED_OF_IT = new Set([
    "evaluate",
    "evaluateHandle",
    "waitForFunction",
    "waitForSelector",
    "waitForLoadState",
    "$",
    "$$",
    "$eval",
    "$$eval",
    "content",
    "title",
    "click",
    "dblclick",
    "tap",
    "fill",
    "type",
    "press",
    "check",
    "uncheck",
    "hover",
    "focus",
    "selectOption",
    "setInputFiles",
    "dispatchEvent",
    "textContent",
    "innerText",
    "innerHTML",
    "inputValue",
    "getAttribute",
    "isVisible",
    "isHidden",
    "isEnabled",
    "isDisabled",
    "isChecked",
    "isEditable",
    "addScriptTag",
    "addStyleTag",
]);

/**
 * `app`'s page in the tab `page`, on the network whose host is `root`.
 *
 * `home`: the account of the network's Home (its dock), `"home"` unless the network was set up otherwise.
 */
export const appIn = (page, app, root, { home = "home" } = {}) => {
    const appHost = `${app}.${root}`;
    const homeHost = `${home}.${root}`;
    // Home's frame of an app (Home/ui/src/main.ts: `frame.dataset.app`, appended to `#stage`). A sheet Home shows
    // over it at the app's own host (`SHEETS`) is not under `#stage` by that mark, and is never this.
    const FRAME = `#stage > iframe[data-app="${app}"]`;
    // The documents at an app's host that are not the app's page: the question's sheet and the ask's.
    const SHEETS = new Set(["/approve.html", "/ask.html"]);

    /** Home's frame of the app (a Playwright Frame), while the tab is Home and has it. */
    const frame = () => {
        if (hostOf(page.url()) !== homeHost) return undefined;
        // (The app's own page, and never a sheet at its host: with only a sheet in the tab, the app is not shown.)
        return page.frames().find((f) => f.parentFrame() === page.mainFrame() && !f.isDetached() && hostOf(f.url()) === appHost && !SHEETS.has(pathOf(f.url())));
    };

    /** Where the app's document is: in Home's frame, the tab itself, or (undefined) not in this tab now. */
    const where = () => {
        const host = hostOf(page.url());
        if (host === homeHost) return frame() ? "home" : undefined;
        // (`/common/...` at an app's host is the node's own page, on the way in: not the app's.)
        if (host === appHost && !pathOf(page.url()).startsWith("/common/")) return "tab";
        return undefined;
    };

    /** The app's document (a Frame, or the tab), or undefined. */
    const view = () => {
        const at = where();
        return at === "home" ? frame() : at === "tab" ? page : undefined;
    };

    /** The app's own address now, or undefined. */
    const at = () => {
        const shown = view();
        try {
            return shown ? new URL(shown.url()) : undefined;
        } catch {
            return undefined;
        }
    };

    /** Where a locator is made: Home's frame of the app while the tab is Home, the tab otherwise. */
    const scope = () => (hostOf(page.url()) === homeHost ? page.frameLocator(FRAME) : page);

    /** Whether the app's page has drawn anything, where it is. */
    const drawn = async () => {
        const shown = view();
        if (!shown) return false;
        return shown.evaluate(() => document.readyState === "complete" && (document.body?.innerText ?? "").trim().length > 0).catch(() => false);
    };

    /**
     * Waits until the app's page has drawn, in either place, and answers its document. `between(tab)`: called each
     * time the tab is looked at and the page is not there yet (a caller answers the sign-in page with it).
     */
    const shown = async ({ ms = OPEN_MS, between } = {}) => {
        const end = Date.now() + ms;
        for (;;) {
            if (await drawn()) return view();
            if (Date.now() > end) throw new Error(`${app}'s page was not shown in ${ms} ms; the tab is at ${page.url()}`);
            if (between) await between(page);
            await page.waitForTimeout(LOOK_MS);
        }
    };

    /**
     * After the tab was sent somewhere: returns when the app's page has drawn (in either place), or the tab has
     * come to rest on another site (the sign-in page), or `ms` have passed. It does not fail: what the walk waits
     * for next says what is missing.
     */
    const settled = async (ms = OPEN_MS) => {
        const end = Date.now() + ms;
        let elsewhere = 0;
        while (Date.now() < end) {
            if (await drawn()) return;
            const host = hostOf(page.url());
            const resting = host !== appHost && host !== homeHost && (await page.evaluate(() => document.readyState === "complete").catch(() => false));
            elsewhere = resting ? elsewhere + 1 : 0;
            // (Seen at rest on another site several times running: nothing is taking the tab on.)
            if (elsewhere >= 8) return;
            await page.waitForTimeout(LOOK_MS);
        }
    };

    /** The tab is sent to `address`. A load that another navigation takes over (the hand-over is one) is not an error. */
    const send = (address, options) =>
        page.goto(address, options).catch((e) => {
            if (/interrupted by another navigation|net::ERR_ABORTED|NS_BINDING_ABORTED|Navigation.*superseded|frame was detached/i.test(String(e?.message))) return null;
            throw e;
        });

    /**
     * The app's own address typed into the tab, `https://<app>.<network><path>`, unless the app's page is already
     * at that place. Waits until the app's page has drawn at that place, wherever it is, and answers its document.
     * A PLACE IS THE PATH WITH ITS QUERY (compared as what it says, not as it is written: `a%20b` and `a+b` are one
     * place, and the hand-over to Home writes the second), and with what follows `#` where `path` has any.
     */
    const open = async (path = "/", { ms = OPEN_MS, between } = {}) => {
        const to = new URL(`https://${appHost}${path.startsWith("/") ? path : `/${path}`}`);
        const says = (url) => new URLSearchParams(url.search).toString();
        const there = () => {
            const now = at();
            return !!now && now.pathname === to.pathname && says(now) === says(to) && (!to.hash || now.hash === to.hash);
        };
        if (!there()) await send(to.href);
        const end = Date.now() + ms;
        for (;;) {
            if (there() && (await drawn())) return view();
            if (Date.now() > end) throw new Error(`${app}'s page was not shown at ${to.pathname}${to.search}${to.hash} in ${ms} ms; the tab is at ${page.url()}${at() ? ` and ${app} at ${at().href}` : ""}`);
            if (between) await between(page);
            await page.waitForTimeout(LOOK_MS);
        }
    };

    const matches = (want, url) => (typeof want === "string" ? url === want : want instanceof RegExp ? want.test(url) : !!want(new URL(url)));

    const asPage = () => {
        const here = () => view() ?? page;
        const own = {
            /** The tab itself. */
            tab: page,
            /** The app's own address while the tab shows the app, the tab's otherwise. */
            url: () => here().url(),
            goto: async (address, options) => {
                // (The app's own address, or Home's address of a place of the app, `/@<app>/...`: either ends with
                // the app's page shown, and is waited for. Any other address is the tab's own affair.)
                const ofApp = hostOf(address) === appHost || (hostOf(address) === homeHost && (pathOf(address) === `/@${app}` || pathOf(address).startsWith(`/@${app}/`)));
                if (!ofApp) return page.goto(address, options);
                const response = await send(address, options);
                await settled();
                return response;
            },
            reload: async (options) => {
                const response = await page.reload(options).catch(() => null);
                await settled();
                return response;
            },
            goBack: async (options) => {
                const response = await page.goBack(options).catch(() => null);
                await settled();
                return response;
            },
            waitForURL: async (want, { timeout = 30000 } = {}) => {
                const end = Date.now() + timeout;
                // (The app's address counts once its page has drawn there. While the tab shows no page of the app,
                // the address is the tab's own and counts as it stands.)
                const reached = async () => matches(want, here().url()) && (!view() || (await drawn()));
                while (!(await reached())) {
                    if (Date.now() > end) throw new Error(`the address waited for was not reached in ${timeout} ms; at ${here().url()}`);
                    await page.waitForTimeout(LOOK_MS);
                }
            },
        };
        return new Proxy(page, {
            get: (tab, key) => {
                if (typeof key === "string") {
                    if (key in own) return own[key];
                    if (MADE_IN_IT.has(key)) return (...said) => scope()[key](...said);
                    if (ASKED_OF_IT.has(key)) return (...said) => here()[key](...said);
                }
                const member = Reflect.get(tab, key, tab);
                return typeof member === "function" ? member.bind(tab) : member;
            },
        });
    };

    /**
     * Counts, from this call on, each time the app's page is loaded as a document, wherever it is: a document asked
     * of the app's host by the tab itself or by a frame in it. (Not a sheet at its host, and not the node's own page
     * on the way in, `/common/...`. Not the page's own moves within itself, which ask for no document.) A hand-over
     * counts as what it is: the address typed is one load, and Home's frame of the app the next. Answers
     * `{ n }`, which a walk reads and may set back to 0.
     */
    const loads = () => {
        const seen = { n: 0 };
        page.on("request", (request) => {
            if (!request.isNavigationRequest() || hostOf(request.url()) !== appHost) return;
            const path = pathOf(request.url());
            if (!SHEETS.has(path) && !path.startsWith("/common/")) seen.n++;
        });
        return seen;
    };

    return {
        where,
        view,
        frame,
        at,
        shown,
        open,
        loads,
        asPage,
        /** A locator in the app's document: see "A LOCATOR IS BOUND WHERE IT IS MADE" above. */
        locator: (selector, options) => scope().locator(selector, options),
        getByRole: (role, options) => scope().getByRole(role, options),
        getByText: (text, options) => scope().getByText(text, options),
        getByTestId: (id) => scope().getByTestId(id),
        getByLabel: (text, options) => scope().getByLabel(text, options),
    };
};

/**
 * A QUESTION'S SHEET, ONCE IT CAN TAKE A PRESS: the frame of `app`'s question page (`/approve.html`, or `/ask.html`)
 * that Home shows over the app that asked. Resolves with the Playwright Frame when
 *
 *   - the tab is Home and has that frame, and
 *   - HOME LETS A PRESS THROUGH TO IT: `#ask` has not the class `hold`, Home's one mark of a sheet it holds (in the
 *     sheet's first moment, and whenever Home holds it again).
 *
 * WHY EVERY WALK THAT PRESSES IN A SHEET WAITS HERE FIRST (gofractally/psibase#2945). Home takes no press for a
 * sheet in its first moment (`#ask.hold`: the frame has `pointer-events: none`) and slides the sheet's box in while
 * that moment begins. Playwright waits for a frame that cannot take the pointer, EXCEPT while the frame or anything
 * above it is transformed: then it does not ask, sends the press, the browser gives it to Home's own page, and
 * `click()` returns as if the press were made. A button that is live the instant its question is drawn (a
 * "Decline") loses its press that way once in a while, and nothing says so.
 *
 * AND THEN CHECK THAT THE ANSWER LANDED (the question gone, or the asking page saying its sentence): this waits for
 * the sheet, it does not vouch for what the sheet did with the press.
 *
 *   const sheet = await sheetIn(tab, "tokens", root);
 *   await sheet.locator("#decline").click();
 *
 * `path`: the question page's path, where it is not `/approve.html`. `timeout`: how long to wait, in ms.
 * It throws, saying what it was waiting for, when the time is over.
 */
export const sheetIn = async (page, app, root, { home = "home", path = "/approve.html", timeout = OPEN_MS } = {}) => {
    const appHost = `${app}.${root}`;
    const homeHost = `${home}.${root}`;
    const until = Date.now() + timeout;
    let waiting = "the tab to be Home";
    for (;;) {
        if (hostOf(page.url()) === homeHost) {
            const frame = page.frames().find((f) => f.parentFrame() === page.mainFrame() && !f.isDetached() && hostOf(f.url()) === appHost && pathOf(f.url()) === path);
            if (!frame) waiting = `Home to show ${app}'s ${path} in its sheet`;
            else {
                // (In Home's sheet, and the sheet not held. Read in one look of Home's own document.)
                const state = await frame
                    .frameElement()
                    .then((el) =>
                        el.evaluate((el) => {
                            const ask = el.closest("#ask");
                            return ask ? (ask.classList.contains("hold") ? "held" : "free") : "elsewhere";
                        }),
                    )
                    .catch(() => "gone");
                if (state === "free") return frame;
                waiting = state === "held" ? "Home to let a press through to the sheet (#ask still has hold)" : state === "elsewhere" ? `${app}'s ${path} to be in Home's sheet (it is in another frame)` : "the sheet's frame, which went away";
            }
        }
        if (Date.now() >= until) throw new Error(`sheetIn: ${timeout} ms waiting for ${waiting}; the tab is at ${page.url()}`);
        await page.waitForTimeout(LOOK_MS);
    }
};
