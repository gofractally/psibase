// The dock (gofractally/psibase#2444, an experiment), end to end in Chromium
// with a virtual passkey against a running node booted with DevDefault:
// someone signs up at www, goes to their desktop, opens every app in a frame
// beside the dock, does one signed thing in the wallet from inside it,
// moves the dock, switches account, and a page of another host that frames
// an app is refused.
//
//   PSIBASE_HOST=<the network's name> NODE_EXTRA_CA_CERTS=<ca.pem> node dock.mjs <port>
//
// Run from a directory that holds lib.mjs and node_modules/playwright-core.
// APPS=<accounts, comma separated> names the apps opened (default: every
// one the desktop shows). ONE=1 runs it with the spike on: the dock's one
// supervisor for every app. SHOTS=<dir>: where pictures go. Every step prints
// "ok" or "FAIL"; the first failure ends the run. What it measured is
// written to /tmp/home-dock/dock.json.
import fs from "node:fs";

import { HOME, T, WWW, browser, carryOn, check, counts, dockState, done, frameOf, originOf, person, rand, root, shots, signUpAtWww, step } from "./lib.mjs";

const A = `da${rand()}`;
const B = `db${rand()}`;
const NAMES = { tokens: "Wallet", ipfs: "Files", favor: "Favor", exchange: "Exchange", contacts: "Contacts", profiles: "Profile", cli: "Terminal", vserver: "Resources" };
const out = { root, accounts: [A, B], apps: {} };

// How each app's page shows that it runs as the account, inside its frame.
const UP = {
    tokens: () => !!document.querySelector('[data-testid="token-row"]'),
    ipfs: (who) => document.querySelector('[data-testid="whoami"]')?.textContent === who || !!document.querySelector('[data-testid="new-folder"]'),
    contacts: (who) => document.querySelector('[data-testid="whoami"]')?.textContent === who || !!document.querySelector('[data-testid="add"]'),
    profiles: (who) => document.getElementById("who")?.textContent === `@${who}`,
    exchange: (who) => (document.getElementById("account-name")?.textContent ?? "").includes(who),
    favor: (who) => document.querySelector("button.account strong")?.textContent === `@${who}` || /Overview/.test(document.querySelector(".page-heading")?.textContent ?? ""),
    cli: (who) => !!window.__cli?.ready && (window.__cli.text() ?? "").includes(who),
};

const p = await person();
const { page } = p;
const shot = (name) => page.screenshot({ path: `${shots}/${name}.png` }).catch(() => {});
const atHome = (who) => async () => new URL(page.url()).host === `home.${root}` && (await page.evaluate(() => window.__home?.account)) === who;
const address = () => page.evaluate(() => `${location.pathname}${location.search}${location.hash}`);

await step(p, "a visitor at the dock's address sees no apps and no frame: a welcome, and Sign in", async () => {
    await page.goto(`${HOME}/`);
    await page.waitForSelector("#welcome:not([hidden])", { timeout: T });
    check(!(await page.locator("#desktop").isVisible()), "the desktop shows to a visitor");
    check((await page.locator("iframe").count()) === 0 || (await page.locator("#stage iframe").count()) === 0, "a visitor's page has an app's frame");
    const csp = (await (await page.request.get(`${HOME}/`)).headers())["content-security-policy"] ?? "";
    check(/frame-ancestors 'none'/.test(csp), `the dock itself can be framed: ${csp}`);
    await shot("0-visitor");
});

await step(p, `signing up at www as ${A}: its signed-in page links to the desktop, and the desktop opens as ${A} with nothing asked`, async () => {
    await signUpAtWww(p, A);
    const link = page.locator("#desktop-link");
    await link.waitFor({ state: "visible", timeout: T });
    check((await link.getAttribute("href")) === `${HOME}/`, `the link is ${await link.getAttribute("href")}`);
    // www's public landing page has no such link.
    await link.click();
    const did = await carryOn(p, A, atHome(A), 60000);
    check(did.length === 0, `something was asked on the way: ${did.join(", ")}`);
    await page.waitForSelector("#tiles a.tile", { timeout: T });
    out.tiles = await page.locator("#tiles a.tile").evaluateAll((l) => l.map((a) => a.dataset.open));
    await shot("1-desktop");
    // ONE=1: the spike, the dock's one supervisor for every app (kept in the dock's own storage from here on).
    if (process.env.ONE === "1") {
        await page.goto(`${HOME}/?one=1`);
        await page.waitForFunction(() => window.__home?.oneSupervisor === true, null, { timeout: T });
        await page.waitForSelector("#tiles a.tile", { timeout: T });
    }
    return `tiles: ${out.tiles.join(", ")}${process.env.ONE === "1" ? "; the dock's one supervisor is on" : ""}`;
});

const APPS = (process.env.APPS ?? out.tiles.join(",")).split(",").filter(Boolean);

/** Opens `app` from the desktop and brings it up as `who`: the dock's own question, once, if the app was never opened as this account. */
const open = async (app, who) => {
    const t0 = Date.now();
    await page.click(`#dock [data-do="desktop"]`);
    await page.click(`#tiles a.tile[data-open="${app}"]`);
    check((await address()) === `/@${app}/` || (await address()).startsWith(`/@${app}/`), `the address is ${await address()}`);
    let asked = [];
    const up = async () => {
        const f = frameOf(page, app);
        // The app's own host says it runs as `who`, and its page shows it is up.
        return (
            !!f &&
            new URL(page.url()).host === `home.${root}` &&
            (await f.evaluate(() => fetch("/common/whoami", { cache: "no-store" }).then((r) => r.json()).then((a) => a.account)).catch(() => undefined)) === who &&
            (await f.evaluate(UP[app], who).catch(() => false))
        );
    };
    const end = Date.now() + T;
    while (!(await up())) {
        if (Date.now() > end) throw new Error(`${app} did not come up as ${who} in its frame`);
        const connect = page.locator('#note:not([hidden]) [data-do="connect"]');
        if (new URL(page.url()).host === `home.${root}` && (await connect.isVisible().catch(() => false))) {
            const says = (await page.locator("#note").innerText()).replace(/\s+/g, " ");
            await connect.click();
            // The network's sign-in page, at the top; then the app's own address; then here again.
            const did = await carryOn(p, who, async () => new URL(page.url()).host === `home.${root}`, 60000);
            asked = [`the dock said "${says.slice(0, 70)}"`, ...did];
        }
        await page.waitForTimeout(150);
    }
    return { asked, ms: Date.now() - t0 };
};

for (const app of APPS) {
    await step(p, `${NAMES[app]}: opens beside the dock at /@${app}/, in a frame of its own origin, as ${A}`, async () => {
        const { asked } = await open(app, A);
        const f = frameOf(page, app);
        const state = await dockState(page);
        check(state.active === app && state.open.includes(app), `the dock has ${JSON.stringify(state)}`);
        check(!(await page.locator("#note").isVisible()), "the dock still says the app is not open as this account");
        // The frame: sandboxed, the app's own origin, and the app's page knows it is in the dock.
        const el = page.locator(`#stage iframe[data-app="${app}"]`);
        const sandbox = await el.getAttribute("sandbox");
        check(/allow-same-origin/.test(sandbox) && !/allow-top-navigation|allow-popups/.test(sandbox), `sandbox: ${sandbox}`);
        const inside = await f.evaluate(() => ({ dock: document.documentElement.dataset.dock, origin: location.origin, top: window.top === window, ancestors: [...(location.ancestorOrigins ?? [])] }));
        check(inside.origin === originOf(app) && inside.dock === "1", `inside: ${JSON.stringify(inside)}`);
        // Its own host knows the session, with no redirect: the frame's document is the app's.
        const who = await f.evaluate(() => fetch("/common/whoami", { cache: "no-store" }).then((r) => r.json()));
        check(who.account === A, `the app's host says ${JSON.stringify(who)}`);
        // The chrome the dock provides is not shown twice.
        const shown = await f.evaluate(() => [...document.querySelectorAll("[data-dock-hide]")].filter((e) => e.getClientRects().length > 0).length);
        check(shown === 0, `${shown} element(s) marked for the dock to provide still show`);
        // The frame fills the stage beside the dock (the app scrolls inside it); the tab itself does not scroll.
        const box = await el.evaluate((e) => ({ h: e.offsetHeight, w: e.offsetWidth, stage: document.getElementById("stage").clientHeight, stageW: document.getElementById("stage").clientWidth, page: document.documentElement.scrollHeight, win: innerHeight }));
        check(box.h === box.stage && box.w === box.stageW && box.page <= box.win, `the frame is ${box.w}x${box.h} in a stage of ${box.stageW}x${box.stage}; the page is ${box.page} high in a window of ${box.win}`);
        // Height, route and title reached the dock.
        await page.waitForFunction((a) => window.__home.heights[a] > 0, app, { timeout: T });
        check(typeof state.routes[app] === "string" && state.routes[app].startsWith("/"), `no route was reported: ${JSON.stringify(state.routes)}`);
        const nested = page.frames().filter((x) => x.parentFrame() === f).map((x) => new URL(x.url()).host.split(".")[0] + new URL(x.url()).pathname);
        out.apps[app] = { asked, route: state.routes[app], title: state.titles[app], nested, frameHeight: box.h, stage: box.stage, said: (await dockState(page)).heights[app], documentTitle: await page.title() };
        await shot(`2-${app}`);
        return `${asked.length ? asked.join("; ") : "nothing was asked"}; route ${state.routes[app]}; title "${state.titles[app] ?? ""}"; its own frames: ${nested.join(", ") || "none"}`;
    });
}

if (APPS.includes("tokens")) {
    await step(p, "the wallet, inside the dock: PSI's terms accepted and the welcome claimed (one signed transaction), and the balance is there", async () => {
        await open("tokens", A);
        const f = frameOf(page, "tokens");
        const row = f.locator('[data-testid="token-row"]', { hasText: "PSI" }).first();
        await row.waitFor({ timeout: T });
        await row.click();
        // A link in the app that opens a tab of its own (the token's terms, on its issuer's site): the frame may
        // open no window, so the dock opens it.
        const terms = f.locator('a[target="_blank"][href*="/token/"]').first();
        let tab = "no such link on this screen";
        if (await terms.count()) {
            const [opened] = await Promise.all([page.context().waitForEvent("page", { timeout: 15000 }), terms.click()]);
            tab = new URL(opened.url() === "about:blank" ? await terms.getAttribute("href") : opened.url()).host;
            check(new URL(page.url()).host === `home.${root}` && frameOf(page, "tokens") !== undefined, "the link took the dock or the frame away");
            await opened.close();
        }
        const claim = f.getByRole("button", { name: /Accept PSI's terms to claim/ }).first();
        await claim.waitFor({ timeout: T });
        await claim.click();
        const submit = f.getByRole("button", { name: "Accept token and claim" });
        await submit.waitFor({ timeout: T });
        await submit.click();
        await f.locator('[data-testid="token-balance"]').getByText("100.0000", { exact: true }).waitFor({ timeout: 90000 });
        await shot("3-wallet-claimed");
        const state = await dockState(page);
        out.walletRoute = state.routes.tokens;
        check((await address()) === `/@tokens${state.routes.tokens}`, `the address ${await address()} is not the wallet's route ${state.routes.tokens}`);
        return `100.0000 PSI; the dock's address followed the wallet to ${await address()}; a link for a tab of its own was opened by the dock: ${tab}`;
    });

    await step(p, "Back, Forward, reload and a deep link: the address is the app's place, and the app goes where the address says", async () => {
        const deep = await address();
        check(deep !== "/@tokens/", "the wallet did not move within itself");
        await page.goBack();
        await page.waitForFunction((was) => `${location.pathname}${location.search}${location.hash}` !== was, deep, { timeout: T });
        const before = await address();
        check(before.startsWith("/@tokens"), `Back left the wallet: ${before}`);
        await page.goForward();
        await page.waitForFunction((to) => `${location.pathname}${location.search}${location.hash}` === to, deep, { timeout: T });
        await page.reload();
        await page.waitForFunction(() => window.__home?.active === "tokens", null, { timeout: T });
        const f = await (async () => {
            const end = Date.now() + T;
            for (;;) {
                const g = frameOf(page, "tokens");
                if (g && (await g.evaluate(() => `${location.pathname}${location.search}${location.hash}`).catch(() => "")) === deep.slice("/@tokens".length)) return g;
                if (Date.now() > end) throw new Error(`after a reload the wallet's frame is at ${g?.url()}, not ${deep}`);
                await page.waitForTimeout(150);
            }
        })();
        await f.locator('[data-testid="token-balance"]').waitFor({ timeout: T });
        check((await address()) === deep, `after a reload the address is ${await address()}`);
        return `Back: ${before}; Forward and reload: ${deep}`;
    });
}

if (APPS.includes("ipfs"))
    await step(p, "Files, inside the dock: a folder made (a signed transaction of the file store's own)", async () => {
        await open("ipfs", A);
        const f = frameOf(page, "ipfs");
        await f.locator('[data-testid="new-folder"]').click();
        await f.locator('[data-testid="name-field"]').fill("from-the-dock");
        await f.locator('[data-testid="name-field"]').press("Enter");
        await f.locator('[data-testid="file-row"][data-name="from-the-dock"]').waitFor({ state: "visible", timeout: T });
        await shot("3-files-folder");
        return "the folder from-the-dock is listed";
    });

if (APPS.includes("profiles"))
    await step(p, "Profile, inside the dock: the display name saved (a signed transaction), and there after the frame loads again", async () => {
        await open("profiles", A);
        let f = frameOf(page, "profiles");
        await f.waitForFunction(() => !document.getElementById("display-name").disabled, null, { timeout: T });
        await f.locator("#display-name").fill("Set from the dock");
        await f.locator("#save").click();
        await f.waitForFunction(() => document.getElementById("save-status")?.textContent === "Saved", null, { timeout: T });
        await page.reload();
        const end = Date.now() + T;
        for (;;) {
            f = frameOf(page, "profiles");
            if (f && (await f.evaluate(() => document.getElementById("display-name")?.value).catch(() => "")) === "Set from the dock") break;
            if (Date.now() > end) throw new Error("the name is not there after a reload");
            await page.waitForTimeout(200);
        }
        return "Saved; still there after a reload of the dock at /@profiles/";
    });

if (APPS.includes("contacts"))
    await step(p, "Contacts, inside the dock: a contact added (kept on this device by the app's plugin)", async () => {
        await open("contacts", A);
        const f = frameOf(page, "contacts");
        await f.locator('[data-testid="add"]').click();
        await f.locator('[data-testid="add-form"] #account').fill("prod");
        await f.locator('[data-testid="add-form"] #nickname').fill("The producer");
        await f.locator('[data-testid="add-form"] button[type="submit"]').click();
        const row = f.locator('[data-testid="contact-row"]').first();
        await row.waitFor({ state: "visible", timeout: T });
        return (await row.innerText()).replace(/\s+/g, " ").slice(0, 60);
    });

await step(p, "the dock on each side, and at a phone's width", async () => {
    await page.goto(`${HOME}/@${APPS.includes("ipfs") ? "ipfs" : APPS[0]}/`);
    await page.waitForFunction(() => !!window.__home?.active, null, { timeout: T });
    const sides = {};
    for (const side of ["left", "right", "top", "bottom"]) {
        await page.click('#dock [data-do="settings"]');
        await page.click(`#sheet [data-side="${side}"]`);
        await page.click("#veil", { position: { x: 5, y: 5 } });
        const box = await page.evaluate(() => {
            const d = document.getElementById("dock").getBoundingClientRect();
            const f = document.querySelector("#stage iframe.on").getBoundingClientRect();
            return { side: document.body.dataset.side, dock: [Math.round(d.left), Math.round(d.top), Math.round(d.width), Math.round(d.height)], frame: [Math.round(f.left), Math.round(f.top), Math.round(f.width)], vw: innerWidth, vh: innerHeight };
        });
        check(box.side === side, `the dock is ${box.side}`);
        const [l, t, w, h] = box.dock;
        if (side === "left") check(l === 0 && h === box.vh && box.frame[0] === w, JSON.stringify(box));
        if (side === "right") check(l + w === box.vw && h === box.vh && box.frame[0] === 0 && box.frame[2] === box.vw - w, JSON.stringify(box));
        if (side === "top") check(t === 0 && w === box.vw && box.frame[1] === h, JSON.stringify(box));
        if (side === "bottom") check(t + h === box.vh && w === box.vw && box.frame[1] === 0, JSON.stringify(box));
        sides[side] = box.dock;
        await page.waitForTimeout(400);
        await shot(`4-dock-${side}`);
    }
    // Kept for this account: there after a reload.
    await page.reload();
    await page.waitForFunction(() => document.body.dataset.side === "bottom", null, { timeout: T });
    // Wide: names beside the icons. Medium: icons only.
    await page.click('#dock [data-do="settings"]');
    await page.click('#sheet [data-side="left"]');
    await page.click("#veil", { position: { x: 5, y: 5 } });
    await page.setViewportSize({ width: 1600, height: 900 });
    await page.waitForFunction(() => document.body.dataset.width === "wide", null, { timeout: T });
    check(await page.locator("#dock .item .label").first().isVisible(), "wide: the names do not show");
    await shot("4-dock-wide");
    await page.setViewportSize({ width: 1280, height: 900 });
    await page.waitForFunction(() => document.body.dataset.width === "medium", null, { timeout: T });
    check(!(await page.locator("#dock .item .label").first().isVisible()), "medium: the names show");
    // Narrow: a bar along the bottom, and the rest in a drawer.
    await page.setViewportSize({ width: 390, height: 844 });
    await page.waitForFunction(() => document.body.dataset.width === "narrow", null, { timeout: T });
    check(await page.locator("#foot").isVisible(), "narrow: no bar along the bottom");
    await page.waitForTimeout(500);
    await shot("4-phone");
    if (APPS.includes("tokens")) {
        await page.click('#foot [data-open="tokens"]');
        await page.waitForTimeout(1500);
        await shot("4-phone-wallet");
    }
    await page.click('#foot [data-do="drawer"]');
    await page.waitForTimeout(400);
    check(await page.locator("#dock .me").isVisible(), "narrow: the drawer does not open");
    await shot("4-phone-drawer");
    await page.click("#shade", { position: { x: 20, y: 300 } });
    await page.setViewportSize({ width: 1280, height: 900 });
    return JSON.stringify(sides);
});

await step(p, `another account, ${B}: the dock unloads ${A}'s frames and shows ${B}'s own desktop; back as ${A}, its open apps and places are as they were`, async () => {
    const before = await dockState(page);
    check(before.open.length >= 1, "nothing is open");
    // A second account in this browser: made at the network's sign-up service, on the way to the dock
    // (where "New here?" on the sign-in page's first screen leads).
    await page.goto(`https://x-signup.${root}/?${new URLSearchParams({ app: "home", path: "/" })}`);
    const did = await carryOn(p, B, atHome(B), 120000);
    const mine = await dockState(page);
    check(mine.account === B && mine.open.length === 0 && mine.frames.length === 0, `${B}'s desk: ${JSON.stringify(mine)}`);
    check((await page.locator("#stage iframe").count()) === 0, `a frame of ${A}'s is still loaded`);
    await page.waitForSelector("#tiles a.tile", { timeout: T });
    await shot("5-other-account");
    // One app as B, so that the two desks differ.
    const app = APPS.includes("contacts") ? "contacts" : APPS[0];
    const { asked } = await open(app, B);
    const asB = await dockState(page);
    check(JSON.stringify(asB.open) === JSON.stringify([app]), `${B} has open: ${asB.open}`);
    // Back as A, by the dock's own account sheet: A is listed there (the dock was open as A in this browser).
    await page.click("#dock .me");
    const row = page.locator(`#sheet [data-switch="${A}"]`);
    await row.waitFor({ state: "visible", timeout: T });
    const listed = true;
    const [popup] = await Promise.all([page.context().waitForEvent("page", { timeout: 8000 }).catch(() => null), row.click()]);
    let how = "by a visit to the sign-in page";
    if (popup) {
        // The supervisor's switching page, in a window of its own: it asks, once.
        how = "in the switching page's own window";
        const end = Date.now() + 30000;
        while (!popup.isClosed() && Date.now() < end) {
            const go = popup.locator("#ask-switch:not([disabled])");
            if (await go.isVisible().catch(() => false)) await go.click().catch(() => {});
            await page.waitForTimeout(250);
        }
    }
    await carryOn(p, A, atHome(A), 90000);
    await page.waitForFunction((n) => window.__home?.account === n, A, { timeout: T });
    const again = await dockState(page);
    check(JSON.stringify(again.open) === JSON.stringify(before.open), `${A}'s open apps are ${again.open}, were ${before.open}`);
    check(JSON.stringify(again.routes) === JSON.stringify(before.routes), `${A}'s places are ${JSON.stringify(again.routes)}, were ${JSON.stringify(before.routes)}`);
    out.switch = { did, asked, listed, how };
    return `${B}: ${did.join(", ")}; opened ${NAMES[app]} (${asked.join("; ") || "nothing asked"}); ${A} again (${how}): ${again.open.join(", ")}`;
});

await step(p, "a page of another host that frames an app is refused: by the node (403 for the frame's document) and by the app's policy", async () => {
    const app = APPS.includes("tokens") ? "tokens" : APPS[0];
    // What the node sends with the app's page: only itself and the dock may frame it.
    const csp = (await (await page.request.get(`${originOf(app)}/`)).headers())["content-security-policy"] ?? "";
    const ancestors = /frame-ancestors ([^;]*)/.exec(csp)?.[1] ?? "";
    check(ancestors === `'self' home.${root}`, `frame-ancestors is "${ancestors}"`);
    // A page of ANOTHER HOST OF THIS NETWORK frames it (a page this test serves at such a host, with no policy of
    // its own to stop it): the node refuses the frame's document, 403, whatever the app's policy says.
    const q = await person();
    const answers = [];
    q.page.on("response", (r) => {
        if (new URL(r.url()).host === `${app}.${root}`) answers.push(r.status());
    });
    await q.context.addCookies((await page.context().cookies()).filter((c) => c.domain.endsWith(root.replace(/:\d+$/, ""))));
    const other = `https://notthedock.${root}/`;
    await q.page.route(other, (route) => route.fulfill({ contentType: "text/html", body: `<!doctype html><iframe id="framed" src="${originOf(app)}/"></iframe>` }));
    await q.page.goto(other);
    await q.page.waitForTimeout(3000);
    const drawn = await q.page.frameLocator("#framed").locator('[data-testid="tabbar"]').count().catch(() => 0);
    check(drawn === 0, "the app's page was drawn inside another host's page");
    check(answers.length === 1 && answers[0] === 403, `the node answered ${JSON.stringify(answers)} to a frame asked for by another host's page`);
    const refusal = ((await q.page.frameLocator("#framed").locator("body").innerText().catch(() => "")) || "").slice(0, 90);
    await q.page.screenshot({ path: `${shots}/6-refused.png` });
    await q.context.close();
    // And a page that is not of this network at all, with the app's document handed to it whole (as if the node had let it through).
    const r = await person();
    const body = await (await page.request.get(`${originOf(app)}/`)).text();
    await r.page.route("https://framer.example/", (route) => route.fulfill({ contentType: "text/html", body: `<!doctype html><iframe id="framed" src="${originOf(app)}/"></iframe>` }));
    await r.page.route(`${originOf(app)}/`, (route) => route.fulfill({ contentType: "text/html", headers: { "content-security-policy": csp }, body }));
    await r.page.goto("https://framer.example/");
    await r.page.waitForTimeout(2500);
    const blocked = r.log.filter((l) => /frame-ancestors/i.test(l));
    check(blocked.length > 0, `the browser drew the app's page under framer.example: ${r.log.slice(-5).join(" | ")}`);
    await r.context.close();
    return `frame-ancestors ${ancestors}; another host of this network: the node answers 403 (${refusal}); another site, were the document to reach it: ${blocked[0].slice(16, 150)}`;
});

fs.writeFileSync("/tmp/home-dock/dock.json", JSON.stringify(out, null, 2));
void counts;
await done();
