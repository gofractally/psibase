import { execFileSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";

if (!process.argv[2]) {
    console.log(
        [
            "usage: node walk.mjs <port>",
            "  The Producers page in a real browser, in Home's frame, on a running development chain (tools/page-load/boot-chain.sh).",
            "  An account that is no producer, held by a key file the walk makes, signs in with that key and walks every view:",
            "  what the page shows, that it moves within one loaded frame, that each view has at most one main button and no run",
            "  of hex, and that the page asks its client plugin with live queries only and sends nothing.",
            "  With BOOT_KEY (the key file the chain's producer account was booted with) the producer signs in with its account's",
            "  key, proposes a change that its yes alone decides, and is refused one: each send ends on its own page.",
            "  beside it: packages/user/Home/ui/e2e/lib.mjs, and playwright-core (PLAYWRIGHT_CORE: a folder that holds node_modules/playwright-core)",
            "  env: PSIBASE (the psibase command), CHAIN_DIR (the chain's folder, which holds its socket), PSIBASE_HOST, PSIBASE_CA,",
            "       BOOT_KEY, CHROME, SHOTS, VIEW (<width>x<height>)",
            "  Every step prints ok or FAIL. A failed step that later steps stand on ends the run.",
        ].join("\n"),
    );
    process.exit(2);
}

const CLI = process.env.PSIBASE;
const CHAIN = process.env.CHAIN_DIR;
const BOOT_KEY = process.env.BOOT_KEY;
if (!CLI || !CHAIN || !fs.existsSync(CLI) || !fs.existsSync(path.join(CHAIN, "socket")) || (BOOT_KEY && !fs.existsSync(BOOT_KEY))) {
    console.error("cannot run: PSIBASE names the psibase command, CHAIN_DIR the chain's folder (the one that holds its socket), and BOOT_KEY, where set, a key file");
    process.exit(2);
}

const { HOME, T, check, done, frameOf, originOf, person, rand, root, shots, step } = await import("./lib.mjs");

const NETWORK = process.env.PSIBASE_HOST ?? "psibase.localhost";
const who = `pw${rand()}`;
const PRODUCERS = originOf("producers");
const sized = /^(\d+)x(\d+)$/.exec(process.env.VIEW ?? "");
const viewport = sized ? { width: Number(sized[1]), height: Number(sized[2]) } : { width: 1280, height: 800 };
const size = `${viewport.width}x${viewport.height}`;
const SIGNS = /^[0-9A-HJKMNP-TV-Z]{4}-[0-9A-HJKMNP-TV-Z]{4}-[0-9A-HJKMNP-TV-Z]{4}$/;
const CODE_WORD = /\b[a-z]+_[a-z_]+\b|\b[a-z]+[A-Z][A-Za-z]*\b|\bkind [0-9]/;

const chain = (args) => {
    try {
        return execFileSync(CLI, [...args, "-a", `http://${NETWORK}/`, "--proxy", `unix:${path.join(CHAIN, "socket")}`], { encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] });
    } catch (e) {
        throw new Error(`psibase ${args[0]} failed: ${String(e.stderr ?? e.message).replace(/\s+/g, " ").trim().slice(-300)}`);
    }
};
const keys = fs.mkdtempSync(path.join(os.tmpdir(), "producers-walk-"));
process.on("exit", () => fs.rmSync(keys, { recursive: true, force: true }));
const heldByKeyFile = (name) => {
    const file = path.join(keys, `${name}.key`);
    execFileSync(CLI, ["key", "generate", "-o", file], { stdio: ["ignore", "pipe", "pipe"] });
    chain(["create", ...(BOOT_KEY ? ["--sign", BOOT_KEY] : []), "-k", file, name]);
    return fs.readFileSync(file, "utf8").trim();
};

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
const countLoads = (p) => {
    const seen = { n: 0 };
    p.page.on("request", (request) => {
        if (!request.isNavigationRequest()) return;
        const to = new URL(request.url());
        if (to.origin === PRODUCERS && !to.pathname.startsWith("/common/")) seen.n++;
    });
    return seen;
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
const words = (locator) =>
    locator.evaluate((node) => {
        const marks = [...node.querySelectorAll('[data-testid="info"]')];
        for (const mark of marks) mark.style.display = "none";
        const said = node.innerText.replace(/\s+/g, " ").trim();
        for (const mark of marks) mark.style.display = "";
        return said;
    });
const atHomeAs = async (page, name) => {
    const at = new URL(page.url());
    return at.host === `home.${root}` && !at.pathname.startsWith("/common/enter") && (await page.evaluate(() => window.__home?.account).catch(() => undefined)) === name;
};
const pageIn = (page, pathname, view) =>
    until(`the Producers page ${pathname} in Home's frame`, async () => {
        const frame = frameOf(page, "producers");
        if (!frame || new URL(frame.url()).pathname !== pathname) return undefined;
        return (await frame.locator(view ? `[data-view="${view}"]` : "[data-view]").count()) === 1 && (await frame.locator('[data-testid="reading"]').count()) === 0 && frame;
    });
const opened = async (p) => {
    await p.page.goto(`${HOME}/@producers/`);
    return pageIn(p.page, "/", "overview");
};
const through = async (p, link, pathname, id) => {
    let frame = frameOf(p.page, "producers");
    if (!frame || !(await frame.locator(`[data-testid="${link}"]`).isVisible().catch(() => false))) frame = await opened(p);
    await frame.click(`[data-testid="${link}"]`);
    return pageIn(p.page, pathname, id);
};
const saidByHome = async (page) => /\S+ cannot open (inside this page|here)\./.exec((await page.locator("body").innerText().catch(() => "")).replace(/\s+/g, " "))?.[0].trim();
const fromOutside = async (page, pathname, id) => {
    await page.goto(`${HOME}/@producers${pathname}`);
    const end = Date.now() + T;
    for (;;) {
        const frame = frameOf(page, "producers");
        const up =
            frame &&
            new URL(frame.url()).pathname === pathname &&
            (await frame.locator(`[data-view="${id}"]`).count().catch(() => 0)) === 1 &&
            (await frame.locator('[data-testid="reading"]').count().catch(() => 1)) === 0;
        if (up) return frame;
        const said = await saidByHome(page);
        if (said) throw new Error(`Home says "${said}"`);
        if (Date.now() > end) throw new Error("its view did not come up");
        await page.waitForTimeout(200);
    }
};
const eachFromOutside = async (p, places) => {
    const not = [];
    for (const [pathname, id, shows, name] of places) {
        try {
            const frame = await fromOutside(p.page, pathname, id);
            if (shows) await frame.locator(shows).first().waitFor({ timeout: T });
            await plain(frame, pathname);
            if (name) await shot(p, name);
        } catch (e) {
            not.push(`${pathname}: ${e.message.split("\n")[0]}`);
        }
    }
    check(not.length === 0, `${not.length} of ${places.length} did not open: ${not.join("; ")}`);
    return `${places.length} addresses`;
};
const mainsOf = (frame) => frame.locator("[data-main]").evaluateAll((list) => list.map((one) => one.dataset.testid));
const sendsOf = (frame) =>
    frame.locator("main button").evaluateAll((list) => list.map((one) => one.dataset.testid ?? "").filter((id) => !["info", "show-service", "look-up", "more-offers", "try-again"].includes(id)));
const hexIn = async (frame) => /[0-9a-fA-F]{16,}/.exec(await frame.locator("main").innerText())?.[0];
const plain = async (frame, pathname) => {
    const mains = await mainsOf(frame);
    check(mains.length <= 1, `${pathname} has the main buttons ${mains.join(", ")}`);
    check(!(await hexIn(frame)), `${pathname} shows a run of hex: ${await hexIn(frame)}`);
    const said = await frame.locator("main").innerText();
    check(!CODE_WORD.test(said), `${pathname} shows a word of the code: ${CODE_WORD.exec(said)?.[0]}`);
};
let taken = 0;
const shot = (p, name) => p.page.screenshot({ path: `${shots}/producers-${String(++taken).padStart(2, "0")}-${name}-${size}.png` });

const signInWithKey = async (p, name, key, to) => {
    const { page } = p;
    const did = [];
    const seen = (selector) => page.locator(selector).first().isVisible().catch(() => false);
    const proceed = page.locator("button.si-btn", { hasText: new RegExp(`^\\s*(Continue|Log in) as ${name}\\s*$`) });
    const byFile = page.locator("#below button", { hasText: "Sign in with a key file" });
    let asked = false, named = false, back = false, file = false, given = false, pressed = 0;
    await page.goto(to);
    const end = Date.now() + 150000;
    while (!(given && (await atHomeAs(page, name)))) {
        if (Date.now() > end) throw new Error(`the sign-in did not end in Home as ${name} (did: ${did.join(", ") || "nothing"})`);
        const host = new URL(page.url()).host;
        const signIn = host === `supervisor.${root}`;
        const vault = host === `vault.${root}`;
        if (host === `home.${root}` && !asked && (await seen('#welcome:not([hidden]) button[data-do="sign-in"]'))) {
            await page.click('#welcome button[data-do="sign-in"]');
            asked = true;
            did.push('pressed Home\'s "Sign in"');
        } else if (signIn && !given && (await seen("#import-key"))) {
            await page.fill("#import-for", name);
            await page.fill("#import-key", key);
            await page.click("#import-go");
            given = true;
            did.push("gave the account's name and its key");
        } else if (signIn && given && pressed < 3 && (await proceed.isVisible().catch(() => false))) {
            const label = (await proceed.innerText().catch(() => "")).trim();
            await proceed.click().catch(() => {});
            pressed++;
            did.push(`pressed "${label}"`);
        } else if (signIn && !file && (await byFile.isVisible().catch(() => false))) {
            await byFile.click();
            file = true;
            did.push('pressed "Sign in with a key file"');
        } else if (signIn && !named && (await seen("#view-welcome:not([hidden]) #start-name"))) {
            await page.fill("#start-name", name);
            await page.waitForSelector("#btn-create:not([disabled])", { timeout: T });
            const label = (await page.locator("#btn-create").innerText()).replace(/\s+/g, " ").trim();
            await page.click("#btn-create");
            named = true;
            did.push(`typed the name and pressed "${label}"`);
        } else if (vault && named && !back && (await seen("#cancel:not([hidden])"))) {
            const label = (await page.locator("#cancel").innerText()).trim();
            await page.click("#cancel");
            back = true;
            did.push(`no passkey of the account is on this device: pressed the vault page's "${label}"`);
        } else if (vault && file && (await seen("#act:not([hidden])"))) {
            await page.click("#act").catch(() => {});
        }
        await page.waitForTimeout(250);
    }
    return did;
};

const a = await person(viewport);
await record(a);
let loads;
let view;
let producer = process.env.PRODUCER ?? "prod";

await step(a, `${who}, an account held by a key file, signs in at the network's sign-in page with that key and arrives in Home`, async () => {
    const key = heldByKeyFile(who);
    return (await signInWithKey(a, who, key, `${HOME}/`)).join("; ");
});

await step(
    a,
    "Home's own screen has Producers on it, and a press on it opens the page in Home's frame",
    async () => {
        const icon = a.page.locator('#launcher button.launch[data-key="producers"]');
        const there = await until("Producers on Home's screen", () => icon.isVisible(), 30000).catch(() => false);
        await shot(a, "home");
        const names = await a.page.locator("#launcher button.launch").evaluateAll((list) => list.map((one) => one.dataset.key));
        check(there, `Home's screen has no Producers; it has: ${names.join(", ") || "nothing"}`);
        const label = await words(a.page.locator('#launcher .slot[data-key="producers"]'));
        await icon.click();
        view = await pageIn(a.page, "/", "overview");
        return `"${label}" among ${names.length}: ${names.join(", ")}`;
    },
    false,
);

await step(a, `opens Producers in Home (${size}): the producers in force, and the one next step of an account that is no producer`, async () => {
    await a.page.goto(`${HOME}/@producers/`);
    let said = "";
    view = await until("the Producers page / in Home's frame", async () => {
        const line = a.page.locator("#carried:not([hidden])");
        if (await line.isVisible().catch(() => false)) {
            said ||= await words(line);
            const add = a.page.locator("#carried-add:not([disabled])");
            if (await add.isVisible().catch(() => false)) await add.click().catch(() => {});
            return undefined;
        }
        const frame = frameOf(a.page, "producers");
        if (!frame || new URL(frame.url()).pathname !== "/") return undefined;
        return (await frame.locator('[data-view="overview"]').count()) === 1 && (await frame.locator('[data-testid="reading"]').count()) === 0 && frame;
    });
    loads = countLoads(a);
    const rows = await view.locator('[data-testid="producer-row"]').count();
    check(rows >= 1, "no producer in force is listed");
    producer = (await view.locator('[data-testid="producer-row"]').first().getAttribute("data-row")) ?? producer;
    const keyTexts = await view.locator('[data-testid="key"]').allInnerTexts();
    check(keyTexts.length >= 1 && keyTexts.every((key) => key === "no key" || SIGNS.test(key.trim())), `a key is not shown as twelve signs: ${keyTexts.join(", ")}`);
    check((await words(view.locator('[data-testid="whoami"]'))) === `@${who} · signed in`, `the page says "${await words(view.locator('[data-testid="whoami"]'))}" of who is signed in`);
    check((await mainsOf(view)).join() === "offer-a-node", `the main buttons are ${(await mainsOf(view)).join(", ")}`);
    check(await view.locator("[data-dock-hide]").isHidden(), "the page shows a bar of its own inside Home's");
    await plain(view, "/");
    await shot(a, "overview");
    return `${rows} in force (@${producer}); ${await words(view.locator('[data-testid="tile-needed"]'))}${said ? `; Home first said "${said}", and its "Add to Home" was pressed` : ""}`;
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
    for (const [link, pathname, id, shows] of PLACES) {
        await view.click(`[data-testid="${link}"]`);
        view = await pageIn(a.page, pathname, id);
        await view.locator(shows).first().waitFor({ timeout: T });
        await until(`Home's address for ${pathname}`, async () => new URL(a.page.url()).pathname === `/@producers${pathname}`);
        await plain(view, pathname);
        const sends = await sendsOf(view);
        check(sends.length === 0, `${pathname} offers a visitor ${sends.join(", ")}`);
        await shot(a, id);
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

await step(a, "the overview's one next step leads to offering a node, which asks for the node's own text and sends nothing until it is given", async () => {
    view = await through(a, "nav-overview", "/", "overview");
    await view.click('[data-testid="offer-a-node"]');
    view = await pageIn(a.page, "/node", "offer");
    check(await view.locator('[data-testid="offer-node"]').isDisabled(), "the offer can be sent with nothing typed");
    check((await mainsOf(view)).join() === "offer-node", `the main buttons are ${(await mainsOf(view)).join(", ")}`);
    await plain(view, "/node");
    await shot(a, "offer");
    return `"${await words(view.locator('[data-testid="title"]').first())}"`;
});

await step(a, "a producer's name in the list leads to that producer's own page", async () => {
    view = await through(a, "nav-producers", "/producers", "producers");
    await view.locator(`[data-testid="producer-row"][data-row="${producer}"] a`).first().click();
    view = await pageIn(a.page, `/producer/${producer}`, "producer");
    await plain(view, `/producer/${producer}`);
    const sends = await sendsOf(view);
    check(sends.length === 0, `a visitor is offered ${sends.join(", ")}`);
    await shot(a, "producer");
    return `"${await words(view.locator('[data-testid="title"]').first())}"`;
});

await step(a, "Settings answers whether an account is frozen, on the account's own page", async () => {
    view = await through(a, "nav-settings", "/settings", "settings");
    check((await view.locator('[data-testid="change"]').count()) === 0, "a visitor is offered Change");
    check(await view.locator('[data-testid="look-up"]').isDisabled(), "an account can be looked up with no name typed");
    await view.fill('[data-testid="frozen-account"]', "producers");
    await view.click('[data-testid="look-up"]');
    view = await pageIn(a.page, "/service/producers", "service");
    await plain(view, "/service/producers");
    const sends = await sendsOf(view);
    check(sends.length === 0, `a visitor is offered ${sends.join(", ")}`);
    await shot(a, "account");
    return words(view.locator("main"));
});

await step(a, 'an "i" opens its note, and the note leads to that part of how this works', async () => {
    view = await through(a, "nav-overview", "/", "overview");
    await view.locator('[data-testid="info"]').first().click();
    const note = view.locator('[data-testid="info-note"]');
    await note.waitFor({ timeout: T });
    const said = await words(note);
    await shot(a, "info-note");
    const to = await note.locator("a").getAttribute("href");
    check(/^\/about\/[a-z-]+$/.test(to ?? ""), `the note's link leads to ${to}`);
    await note.locator("a").click();
    view = await pageIn(a.page, to, "about");
    check((await view.locator(`[data-section="${to.slice("/about/".length)}"]`).count()) === 1, `${to} is no part of how this works`);
    await shot(a, "about-part");
    return `"${said}" leads to ${to}`;
});

await step(
    a,
    "each address of the page opens its view when it is opened from outside (a link, a reload, a bookmark), for an account that is no producer",
    () =>
        eachFromOutside(a, [
            ["/settings", "settings", '[data-testid="network-settings"]'],
            ["/decision/1", "decision", '[data-testid="for-producers"]', "decision-for-producers"],
            ["/propose", "propose", undefined, "propose-for-producers"],
            ["/release/000000000000", "release", '[data-testid="no-release"]', "release-none"],
            ["/upgrade/1", "upgrade", '[data-testid="no-upgrade"]', "upgrade-none"],
            ["/about/votes", "about", '[data-section="votes"]'],
            ["/node", "offer"],
            [`/producer/${producer}`, "producer"],
        ]),
    false,
);

const inATab = async (pathname) => {
    const tab = await a.context.newPage();
    const failed = [];
    tab.on("response", (reply) => {
        if (reply.request().isNavigationRequest() && reply.status() >= 400) failed.push(`${reply.url()} answered ${reply.status()}`);
    });
    try {
        await tab.goto(`${PRODUCERS}${pathname}`).catch(() => undefined);
        const proceed = tab.locator("button.si-btn", { hasText: new RegExp(`^\\s*Continue as ${who}\\s*$`) });
        let asked = "";
        const end = Date.now() + 30000;
        while (new URL(tab.url()).host !== `home.${root}`) {
            check(failed.length === 0, failed.join("; "));
            if (Date.now() > end) {
                const shows = (await tab.locator("body").innerText().catch(() => "")).replace(/\s+/g, " ").trim().slice(0, 240);
                throw new Error(`the tab stayed at ${tab.url()}, which shows: ${shows || "nothing"}`);
            }
            if (!asked && new URL(tab.url()).host === `supervisor.${root}` && (await proceed.isVisible().catch(() => false))) {
                asked = (await words(tab.locator("body"))).split(" Continue as ")[0];
                await proceed.click().catch(() => {});
            }
            await tab.waitForTimeout(200);
        }
        check(new URL(tab.url()).pathname === `/@producers${pathname}`, `the tab went to ${tab.url()}`);
        return `${asked ? `the network's sign-in page asked first ("${asked}"), and "Continue as ${who}" was pressed; ` : ""}the tab is at ${new URL(tab.url()).pathname}`;
    } finally {
        await tab.close();
    }
};
await step(a, "at its own address the page runs nothing: the tab goes to Home", () => inATab("/"), false);
await step(a, "and from a view's own address, to that view in Home", () => inATab("/settings"), false);

await step(
    a,
    "over the whole run the page made no call: everything it showed was a live query's answer",
    async () => {
        const { live, calls } = askedOf(a);
        check(live > 0, "the page opened no live query");
        check(calls.length === 0, `the page made ${calls.length} call(s): ${[...new Set(calls)].join(", ")}`);
        return `${live} live queries, 0 calls`;
    },
    false,
);

if (!BOOT_KEY) {
    console.log("NOT WALKED: the producer's steps (BOOT_KEY, the key file of the producer's account, is not set)");
    await done();
}

const b = await person(viewport);
await record(b);
let most;
let decision;

await step(b, `the producer @${producer} signs in with its ACCOUNT's key, the one the chain was booted with, and opens Producers in Home`, async () => {
    const did = await signInWithKey(b, producer, fs.readFileSync(BOOT_KEY, "utf8").trim(), `${HOME}/`);
    await b.page.goto(`${HOME}/@producers/`);
    view = await pageIn(b.page, "/", "overview");
    loads = countLoads(b);
    check((await words(view.locator('[data-testid="whoami"]'))) === `@${producer} · producer`, `the page says "${await words(view.locator('[data-testid="whoami"]'))}" of who is signed in`);
    await view.locator('[data-testid="next-alone"]').waitFor({ timeout: T });
    check((await words(view.locator('[data-testid="tile-needed"]'))).includes("1 of 1"), `a change needs: ${await words(view.locator('[data-testid="tile-needed"]'))}`);
    await plain(view, "/");
    await shot(b, "producer-overview");
    return did.join("; ");
});

await step(b, "the producer's Decisions: none is open, and the one main button proposes a change; the kinds of change", async () => {
    await view.click('[data-testid="nav-decisions"]');
    view = await pageIn(b.page, "/decisions", "decisions");
    await view.locator('[data-testid="none-open"]').waitFor({ timeout: T });
    check((await mainsOf(view)).join() === "propose", `the main buttons are ${(await mainsOf(view)).join(", ")}`);
    await shot(b, "producer-decisions");
    await view.click('[data-testid="propose"]');
    view = await pageIn(b.page, "/propose", "propose");
    await view.locator('[data-testid="kinds"]').waitFor({ timeout: T });
    await plain(view, "/propose");
    await shot(b, "producer-propose");
});

await step(b, "the producer proposes another number of producers at most: the send ends on its own page, and the only producer's yes has decided it", async () => {
    await view.click('[data-testid="nav-settings"]');
    view = await pageIn(b.page, "/settings", "settings");
    await view.locator('[data-testid="network-settings"]').waitFor({ timeout: T });
    await shot(b, "producer-settings");
    await view.locator('[data-testid="setting-most"] [data-testid="change"]').click();
    view = await pageIn(b.page, "/propose/most", "propose-most");
    const label = await words(view.locator("label", { has: view.locator('[data-testid="number"]') }));
    const said = /now ([0-9,]+); from ([0-9,]+) to ([0-9,]+)/.exec(label);
    check(said, `the field says "${label}"`);
    const [now, least, top] = said.slice(1).map((n) => Number(n.replace(/,/g, "")));
    most = now < top ? now + 1 : now - 1;
    check(most >= least && most <= top && most !== now, `no other number fits: now ${now}, from ${least} to ${top}`);
    check(await view.locator('[data-testid="propose-this"]').isDisabled(), "the change can be sent with no number typed");
    await view.fill('[data-testid="number"]', String(most));
    check((await mainsOf(view)).join() === "propose-this", `the main buttons are ${(await mainsOf(view)).join(", ")}`);
    await shot(b, "producer-propose-most");
    await view.click('[data-testid="propose-this"]');
    view = await pageIn(b.page, "/done", "done");
    check((await view.locator('[data-view="done"]').getAttribute("data-ok")) === "yes", `the send did not go through: ${await words(view.locator("main"))}`);
    check((await words(view.locator('[data-testid="title"]'))) === "Proposed", `the page's title is "${await words(view.locator('[data-testid="title"]'))}"`);
    check((await words(view.locator('[data-testid="done-line"]').first())) === `At most ${most} producers`, `the page says "${await words(view.locator('[data-testid="done-line"]').first())}"`);
    const state = await until("how the decision stands", async () => {
        const text = await words(view.locator('[data-testid="decision-state"]'));
        return /is closed: made, with 1 yes and 0 no/.test(text) && text;
    });
    decision = Number(/Decision ([0-9]+) /.exec(state)[1]);
    await until("Home's address for /done", async () => new URL(b.page.url()).pathname === "/@producers/done");
    await plain(view, "/done");
    const { calls } = askedOf(b);
    check(calls.join() === "propose_number", `the page's calls are: ${calls.join(", ") || "none"}`);
    await shot(b, "producer-done");
    return `${label}; proposed ${most}; ${state}`;
});

await step(b, "the done page leads to the decision, which is closed, and Settings shows the new number by itself: the frame was loaded once", async () => {
    await view.click('[data-testid="done-next"]');
    view = await pageIn(b.page, `/decision/${decision}`, "decision");
    await view.locator('[data-testid="closed"]').waitFor({ timeout: T });
    check((await sendsOf(view)).length === 0, `a closed decision offers ${(await sendsOf(view)).join(", ")}`);
    await plain(view, `/decision/${decision}`);
    await shot(b, "producer-decision-closed");
    const closed = await words(view.locator('[data-testid="closed"]'));
    await view.click('[data-testid="nav-settings"]');
    view = await pageIn(b.page, "/settings", "settings");
    await until("the new number in Settings", async () => (await words(view.locator('[data-testid="setting-most"]'))).includes(String(most)));
    check(loads.n === 0, `the frame was loaded ${loads.n} more time(s)`);
    return closed;
});

await step(b, `a change that cannot be made is refused on its own page, which says why and that nothing was changed: unfreezing @${who}, which no decision froze`, async () => {
    await view.click('[data-testid="nav-decisions"]');
    view = await pageIn(b.page, "/decisions", "decisions");
    await view.click('[data-testid="propose"]');
    view = await pageIn(b.page, "/propose", "propose");
    await view.locator('[data-testid="kinds"] a', { hasText: "Unfreeze an account" }).click();
    view = await pageIn(b.page, "/propose/unfreeze", "propose-unfreeze");
    await view.fill('[data-testid="account"]', who);
    await view.click('[data-testid="propose-this"]');
    view = await pageIn(b.page, "/done", "done");
    check((await view.locator('[data-view="done"]').getAttribute("data-ok")) === "no", `the send went through: ${await words(view.locator("main"))}`);
    const lines = (await view.locator('[data-testid="done-line"]').allInnerTexts()).map((line) => line.replace(/\s+/g, " ").trim());
    check(lines.length === 2 && /^It was refused: .+\.$/.test(lines[0]) && lines[1] === "Nothing was changed.", `the page says: ${lines.join(" | ")}`);
    await plain(view, "/done");
    const { calls } = askedOf(b);
    check(calls.join() === "propose_number,propose_account", `the page's calls are: ${calls.join(", ") || "none"}`);
    await shot(b, "producer-refused");
    return lines[0];
});

await step(
    b,
    "the producer's other views, by the page's own links: its node, its own page, what was decided, the whole set, a limit",
    async () => {
        const seen = [];
        const note = async (name) => {
            const at = new URL(view.url()).pathname;
            await plain(view, at);
            await shot(b, name);
            seen.push(`${at}: "${await words(view.locator('[data-testid="title"]').first())}"`);
        };
        view = await through(b, "nav-producers", "/producers", "producers");
        await view.click('[data-testid="my-node"]');
        view = await pageIn(b.page, "/node");
        await note("producer-node");
        view = await through(b, "nav-producers", "/producers", "producers");
        await view.locator(`[data-testid="producer-row"][data-row="${producer}"] a`).first().click();
        view = await pageIn(b.page, `/producer/${producer}`, "producer");
        await note("producer-own-page");
        view = await through(b, "nav-past", "/past", "past");
        await view.locator('[data-testid="past-list"]').waitFor({ timeout: T });
        await note("producer-past");
        for (const [title, kind] of [
            ["The form and the whole set", "set"],
            ["A limit", "limit"],
        ]) {
            view = await through(b, "nav-decisions", "/decisions", "decisions");
            await view.click('[data-testid="propose"]');
            view = await pageIn(b.page, "/propose", "propose");
            await view.locator('[data-testid="kinds"] a', { hasText: title }).click();
            view = await pageIn(b.page, `/propose/${kind}`, `propose-${kind}`);
            check((await mainsOf(view)).join() === "propose-this", `/propose/${kind} has the main buttons ${(await mainsOf(view)).join(", ")}`);
            await note(`producer-propose-${kind}`);
        }
        return seen.join("; ");
    },
    false,
);

await step(
    b,
    "each address of the page opens its view when it is opened from outside, for the producer",
    () =>
        eachFromOutside(b, [
            [`/decision/${decision}`, "decision", '[data-testid="closed"]'],
            ["/node/leave", "leave", undefined, "producer-leave"],
            ["/propose/set", "propose-set"],
            ["/past", "past", '[data-testid="past-list"]'],
        ]),
    false,
);

console.log("NOT WALKED: a vote on an open decision. This chain has one producer, whose yes decides a proposal in the transaction that opens it; a decision that stays open needs a chain of two producers or more.");

await done();
