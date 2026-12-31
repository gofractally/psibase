if (!process.argv[2]) {
    console.log(
        [
            "usage: node walk.mjs <port>",
            "  The Producers page in a real browser, in Home's frame, on a running development chain whose sign-up is open.",
            "  A new account that is no producer walks every view: what the page shows, that it moves within one loaded",
            "  frame, that each view has at most one main button and no run of hex, and that the page asks its client",
            "  plugin with live queries only and sends nothing.",
            "  beside it: packages/user/Home/ui/e2e/lib.mjs, and playwright-core",
            "  env: PSIBASE_HOST, PSIBASE_CA, NODE_EXTRA_CA_CERTS, SHOTS, VIEW (<width>x<height>)",
            "  Every step prints ok or FAIL; the first failure ends the run.",
        ].join("\n"),
    );
    process.exit(2);
}

const { HOME, T, carryOn, check, done, frameOf, originOf, person, rand, root, shots, signUpAtWww, step } = await import("./lib.mjs");

const who = `pw${rand()}`;
const PRODUCERS = originOf("producers");
const sized = /^(\d+)x(\d+)$/.exec(process.env.VIEW ?? "");
const viewport = sized ? { width: Number(sized[1]), height: Number(sized[2]) } : { width: 1280, height: 800 };
const size = `${viewport.width}x${viewport.height}`;
const SIGNS = /^[0-9A-HJKMNP-TV-Z]{4}-[0-9A-HJKMNP-TV-Z]{4}-[0-9A-HJKMNP-TV-Z]{4}$/;

const record = async (p) => {
    p.asked = [];
    await p.context.exposeBinding("__e2eNote", (_source, note) => void (note?.asked && p.asked.push(note)));
    await p.context.addInitScript(() => {
        window.addEventListener("message", (e) => {
            if (e.data?.type !== "CLIENT_PLUGIN_REQUEST" || typeof e.data.action !== "string") return;
            window.__e2eNote?.({ asked: e.data.action, method: typeof e.data.method === "string" ? e.data.method : "", from: e.origin });
        });
    });
};
const askedOf = (p) => {
    const mine = p.asked.filter((x) => x.from === PRODUCERS);
    return { live: mine.filter((x) => x.asked === "live").length, calls: mine.filter((x) => x.asked === "call").map((x) => x.method) };
};
const until = async (what, fn, ms = T) => {
    const end = Date.now() + ms;
    let last;
    for (;;) {
        try {
            last = await fn();
            if (last) return last;
        } catch (e) {
            last = e.message;
        }
        if (Date.now() > end) throw new Error(`waited for ${what} (last: ${JSON.stringify(last)?.slice(0, 200)})`);
        await new Promise((r) => setTimeout(r, 200));
    }
};
const words = async (locator) => (await locator.innerText()).replace(/\s+/g, " ").trim();
const pageIn = (page, path, view) =>
    until(`the Producers page ${path} in Home's frame`, async () => {
        const frame = frameOf(page, "producers");
        if (!frame || new URL(frame.url()).pathname !== path) return undefined;
        return (await frame.locator(`[data-view="${view}"]`).count()) === 1 && (await frame.locator('[data-testid="reading"]').count()) === 0 && frame;
    });
const mainsOf = (frame) => frame.locator("[data-main]").evaluateAll((list) => list.map((one) => one.dataset.testid));
const sendsOf = (frame) =>
    frame.locator("main button").evaluateAll((list) => list.map((one) => one.dataset.testid ?? "").filter((id) => !["info", "show-service", "look-up", "more-offers", "try-again"].includes(id)));
const hexIn = async (frame) => /[0-9a-fA-F]{16,}/.exec(await frame.locator("main").innerText())?.[0];

const a = await person(viewport);
await record(a);
const loads = { n: 0 };
let view;

await step(a, `${who} makes an account at the network's landing page`, async () => {
    await signUpAtWww(a, who);
});

await step(a, `opens Producers in Home (${size}): the producers in force, and the one next step of an account that is no producer`, async () => {
    await a.page.goto(`${HOME}/@producers/`);
    await carryOn(a, who, async () => new URL(a.page.url()).host === `home.${root}` && (await a.page.evaluate(() => window.__home?.account)) === who, 90000);
    view = await pageIn(a.page, "/", "overview");
    a.page.on("framenavigated", (frame) => {
        if (frame.parentFrame() === a.page.mainFrame() && frame.url().startsWith(PRODUCERS)) loads.n++;
    });
    const rows = await view.locator('[data-testid="producer-row"]').count();
    check(rows >= 1, "no producer in force is listed");
    const keys = await view.locator('[data-testid="key"]').allInnerTexts();
    check(keys.length >= 1 && keys.every((key) => key === "no key" || SIGNS.test(key.trim())), `a key is not shown as twelve signs: ${keys.join(", ")}`);
    check((await words(view.locator('[data-testid="whoami"]'))) === `@${who} · signed in`, "the page does not say who is signed in");
    check((await mainsOf(view)).join() === "offer-a-node", `the main buttons are ${(await mainsOf(view)).join(", ")}`);
    check(await view.locator("[data-dock-hide]").isHidden(), "the page shows a bar of its own inside Home's");
    await a.page.screenshot({ path: `${shots}/producers-1-overview-${size}.png` });
    return `${rows} in force; ${await words(view.locator('[data-testid="tile-needed"]'))}`;
});

await step(a, "its views are live queries: the page opened them, and made no call", async () => {
    const { live, calls } = askedOf(a);
    check(live >= 3, `the overview opened ${live} live queries (who is signed in, the producers and the offered nodes are three)`);
    check(calls.length === 0, `the page made calls: ${calls.join(", ")}`);
    return `${live} live queries, 0 calls`;
});

const PLACES = [
    ["nav-decisions", "/decisions", "decisions", '[data-testid="for-producers"]'],
    ["nav-producers", "/producers", "producers", '[data-testid="in-force"]'],
    ["nav-releases", "/releases", "releases", '[data-testid="naming-not-here"]'],
    ["nav-settings", "/settings", "settings", '[data-testid="network-settings"]'],
    ["nav-repair", "/repair", "repair", '[data-testid="repair-chain"]'],
    ["nav-past", "/past", "past", '[data-testid="past-list"], [data-testid="nothing-decided"]'],
    ["nav-about", "/about", "about", '[data-testid="about-section"]'],
];

await step(a, "walks the row of links: each address is its view, in Home's address too, with at most one main button, no run of hex, no button that sends, and the frame loaded once", async () => {
    const loaded = loads.n;
    for (const [link, path, id, shows] of PLACES) {
        await view.click(`[data-testid="${link}"]`);
        view = await pageIn(a.page, path, id);
        await view.locator(shows).first().waitFor({ timeout: T });
        await until(`Home's address for ${path}`, async () => new URL(a.page.url()).pathname === `/@producers${path}`);
        const mains = await mainsOf(view);
        check(mains.length <= 1, `${path} has the main buttons ${mains.join(", ")}`);
        check(!(await hexIn(view)), `${path} shows a run of hex: ${await hexIn(view)}`);
        const sends = await sendsOf(view);
        check(sends.length === 0, `${path} offers a visitor ${sends.join(", ")}`);
        await a.page.screenshot({ path: `${shots}/producers-2-${id}-${size}.png` });
    }
    check(loads.n === loaded, `the frame was loaded ${loads.n - loaded} more time(s)`);
    return `${PLACES.length} views`;
});

await step(a, "Back returns to the view before, in the same loaded frame", async () => {
    const loaded = loads.n;
    await a.page.goBack();
    view = await pageIn(a.page, "/past", "past");
    check(loads.n === loaded, "the frame was loaded again");
});

await step(a, "an address of the page opened from outside shows its view", async () => {
    await a.page.goto(`${HOME}/@producers/settings`);
    view = await pageIn(a.page, "/settings", "settings");
    await view.locator('[data-testid="network-settings"]').waitFor({ timeout: T });
    check((await view.locator('[data-testid="change"]').count()) === 0, "a visitor is offered Change");
    return words(view.locator('[data-testid="setting-most"]'));
});

await step(a, "a decision's address tells an account that is no producer that open decisions are for the producers", async () => {
    await a.page.goto(`${HOME}/@producers/decision/1`);
    view = await pageIn(a.page, "/decision/1", "decision");
    await view.locator('[data-testid="for-producers"]').waitFor({ timeout: T });
    check((await sendsOf(view)).length === 0, "a visitor is offered a button that sends");
});

await step(a, "offering a node asks for the node's own text, and sends nothing until it is given", async () => {
    await a.page.goto(`${HOME}/@producers/node`);
    view = await pageIn(a.page, "/node", "offer");
    check(await view.locator('[data-testid="offer-node"]').isDisabled(), "the offer can be sent with nothing typed");
    check((await mainsOf(view)).join() === "offer-node", `the main buttons are ${(await mainsOf(view)).join(", ")}`);
    await a.page.screenshot({ path: `${shots}/producers-3-offer-${size}.png` });
});

await step(a, "at its own address the page runs nothing: the tab goes to Home, to the same place", async () => {
    const tab = await a.context.newPage();
    try {
        await tab.goto(`${PRODUCERS}/settings`);
        await until("Home", async () => new URL(tab.url()).host === `home.${root}`);
        check(new URL(tab.url()).pathname === "/@producers/settings", `the tab went to ${tab.url()}`);
    } finally {
        await tab.close();
    }
});

await step(a, "over the whole run the page made no call: everything it showed was a live query's answer", async () => {
    const { live, calls } = askedOf(a);
    check(live > 0, "the page opened no live query");
    check(calls.length === 0, `the page made ${calls.length} call(s): ${[...new Set(calls)].join(", ")}`);
    return `${live} live queries, 0 calls`;
});

await done();
