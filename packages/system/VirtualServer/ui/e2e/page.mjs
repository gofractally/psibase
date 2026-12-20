// The Resources page (vserver.<network>, gofractally/psibase#2445) end to
// end, in Chromium with a virtual passkey against a running node booted
// with DevDefault and billing on (tools/apps-demo/demo-chain.sh). What is
// asserted is WHAT THE PAGE SHOWS:
//
//   a visitor is sent to sign in (the network's identity gate) and comes
//     back to the page as the new account
//   the tiles with the network's own figures, the parts not built saying so
//   the network keeps no history unless asked: the page says so and offers
//     it; the account asks (HISTORY=0: it does not, and the rows asserted
//     on are those the page saw from the account's billing while open)
//   reserve N MB (the quote's three parts add up to its total;
//     afterwards the positions and the history show it, and the fuel paid
//     what the history says)
//   a file stored from the terminal page (cli.<network>) draws on the
//     reservation: a Use with no tokens; unpinned, a Free at what the
//     bytes cost and no tokens
//   the same account's figures on the terminal's Disk screen
//   give back: what the page quoted is what was paid (the estimate's rule:
//     nothing moved the curve in between, so the same to the last digit
//     shown, and never more than the quote)
//   EVERYTHING SHOWN IS A LIVE QUERY'S ANSWER (gofractally/psibase#2583):
//     the page opens live queries and reads nothing with a call, over the
//     whole run; a refill made elsewhere (the treasury) and a storage write
//     from another tab (the terminal) show on the open page with nothing
//     pressed and no load; the network's figures say their block and are
//     read again on a press; the plugin's file refused by the node shows
//     the reason and "Try again", and one press recovers
//   how long the page takes to show its figures; pictures of the page and
//   of each panel at desktop and phone width (VIEW=<width>x<height>: the
//   whole walk in a window of that size)
//
//   PSIBASE_HOST=<the network's name> NODE_EXTRA_CA_CERTS=<its CA>/ca.pem \
//   BUILD=<build dir> CHAIN=<chain dir> SHOTS=<dir> \
//   node page.mjs <port> [account]
//
// Run from a directory that holds this file, signin-lib.mjs (of
// packages/user/Supervisor/ui/e2e) and node_modules/playwright-core.
// BUILD and CHAIN are for tools/apps-demo/fuel.sh: the account is given
// fuel from the chain's treasury so that it can reserve more than the
// buffer a sign-up gives. Every step prints "ok" or "FAIL"; the first
// failure ends the run.
import { execFileSync } from "node:child_process";
import path from "node:path";
import { fileURLToPath } from "node:url";

process.env.APP = "vserver";
const { S, carryOn, check, done, person, port, rand, root, shots, snap, step } = await import("./signin-lib.mjs");

const PAGE = `${S}://vserver.${root}`;
const CLI = `${S}://cli.${root}`;
const NAME = process.argv[3] ?? `disk${rand()}`;
const T = 60000;
/** The megabytes reserved, and given back at the end. */
const RESERVE = process.env.RESERVE ?? "2";
const GIVE_BACK = process.env.GIVE_BACK ?? "1";
/** Whether the account has the network keep its history. */
const KEEP = process.env.HISTORY !== "0";
const TREE = process.env.TREE ?? path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../../../../..");

const p = await person("resources", true);
// (THE VISITOR'S PAGE: a sign-up goes on in the window the vault opens, which is the visitor's page from then on
// (signup-steps.mjs `carryOn` puts it in `p.page` and closes the first): `page` is taken again after it.)
let { page } = p;
// (VIEW=<width>x<height>: the page's window, e.g. 1280x800 or 390x844; otherwise the window `person` makes.)
const sized = /^(\d+)x(\d+)$/.exec(process.env.VIEW ?? "");

// WHAT THE PAGE ASKS OF ITS CLIENT PLUGIN, as the supervisor's host frame is sent it: a call of a method, or a live
// query opened (packages/user/Tokens/ui/e2e/wallet.mjs records the same). The page shows only answers of live
// queries (gofractally/psibase#2583): over the whole run it makes NO READ BY A CALL.
p.asked = [];
await p.context.exposeBinding("__e2eNote", ({ page: from, frame }, note) => {
    if (!note?.asked) return;
    const by = new URL(frame.parentFrame()?.url() || from.url());
    p.asked.push({ asked: note.asked, method: note.method, by: by.pathname, byHost: by.host });
});
await p.context.addInitScript(() => {
    if (window.top === window || window.location.pathname !== "/host.html" || !window.location.hostname.startsWith("supervisor.")) return;
    window.addEventListener("message", (e) => {
        const asked = e.data?.type === "CLIENT_PLUGIN_REQUEST" ? e.data.action : undefined;
        if (typeof asked === "string") window.__e2eNote?.({ asked, method: typeof e.data.method === "string" ? e.data.method : "" });
    });
    // For the step that says so (`hostInFrame`): the host in the frame itself, as in a browser with no SharedWorker,
    // so that what the host asks of the node is this page's own request, which the walk can answer in its place.
    try {
        if (window.localStorage.getItem("__e2e-host-frame") === "in-frame") window.history.replaceState(null, "", "/host.html?host=frame");
    } catch {
        // No storage here: the frame is left as it is.
    }
});
/** The page's intents: the only calls it makes. Everything else it has of the plugin is a live query's answer. */
const INTENTS = new Set(["read_again", "reserve", "give_back", "keep_history", "fill", "set_auto_fill"]);
const askedOfPage = () => {
    const mine = p.asked.filter((x) => x.byHost === `vserver.${root}`);
    return { live: mine.filter((x) => x.asked === "live").length, reads: mine.filter((x) => x.asked === "call" && !INTENTS.has(x.method)).map((x) => x.method), calls: mine.filter((x) => x.asked === "call").length };
};
/** How many times the Resources page was loaded (a step that says "with nothing pressed" holds this at what it was). */
let loads = 0;
const countLoads = (of) =>
    of.on("framenavigated", (frame) => {
        if (frame === of.mainFrame() && frame.url().startsWith(`${S}://vserver.${root}`)) loads++;
    });

const at = (id) => page.locator(`[data-testid="${id}"]`);
const said = async (id) => ((await at(id).first().innerText({ timeout: T })) ?? "").replace(/\s+/g, " ").trim();
/** A figure the page wrote ("1,076.7300 psi") as a number. */
const num = (text) => parseFloat(text.replace(/,/g, "").replace(/^[^\d.+-]*/, ""));
/** The history's rows: what each did (`kinds`), and its cells: when, action, disk, tokens, reserved after, in use after, average cost after, detail. */
const rows = () => page.locator('[data-testid="history-row"]').evaluateAll((list) => list.map((row) => ({ kinds: (row.dataset.kind ?? "").split(" "), cells: Array.from(row.children, (cell) => cell.textContent.trim()) })));
const waitFor = async (what, test, ms = T) => {
    const end = Date.now() + ms;
    let last;
    for (;;) {
        try {
            last = await test();
            if (last) return last;
        } catch (e) {
            last = e.message;
        }
        if (Date.now() > end) throw new Error(`${what} did not happen (last: ${JSON.stringify(last)?.slice(0, 300)})`);
        await page.waitForTimeout(300);
    }
};
// (The fuel is said in the page's "Get resources" section, "13.7500psi"; it was in the header.)
const fuel = async () => num(await said("fuel-balance"));

let tokenLabel = "";

await step(p, `a visitor is sent to sign in (this network's pages are for its accounts) and comes back to the page as ${NAME}`, async () => {
    await page.goto(`${PAGE}/`);
    await page.waitForSelector("#view-welcome:not([hidden])", { timeout: T });
    await page.click("#start-new:not([hidden]) #start-providers button >> nth=0");
    await carryOn(p, NAME, { host: `vserver.${root}` });
    page = p.page;
    countLoads(page);
    if (sized) await page.setViewportSize({ width: Number(sized[1]), height: Number(sized[2]) });
    await waitFor("the account in the header", async () => (await said("whoami")).startsWith(NAME));
    // The page holds no credential: nothing of one is in what a page can read.
    const kept = await page.evaluate(() => JSON.stringify([{ ...localStorage }, { ...sessionStorage }, document.cookie]));
    check(!/PRIVATE KEY|"token"|Bearer /i.test(kept), `the page holds a credential: ${kept.slice(0, 200)}`);
    return await said("whoami");
});

await step(p, "the tiles show the network's own figures, the charts the days the node has, and the parts not built say so", async () => {
    await at("tiles").waitFor({ timeout: T });
    const tiles = {};
    for (const id of ["cpu", "net", "spot", "surge", "allocated", "index"]) tiles[id] = await said(`tile-${id}`);
    check(/^CPU\s*[\d,.]+\s*\S+ \/ ms/.test(tiles.cpu), `the CPU tile: ${tiles.cpu}`);
    check(/^Network\s*[\d,.]+\s*\S+ \/ kB/.test(tiles.net), `the network tile: ${tiles.net}`);
    check(/^Disk, spot\s*[\d,.]+\s*\S+ \/ MB/.test(tiles.spot) && num(tiles.spot.replace("Disk, spot", "")) > 0, `the spot tile: ${tiles.spot}`);
    check(/^Disk surge\s*[\d,.]+\s*\S+ \/ MB/.test(tiles.surge), `the surge tile: ${tiles.surge}`);
    check(/^Disk allocated\s*\d+%\s*of [\d,.]+ (MB|GB)/.test(tiles.allocated) && /in use, .* reserved, .* system/.test(tiles.allocated), `the allocation tile: ${tiles.allocated}`);
    check(/^Disk index\s*[\d,.]+\s*\S+ \/ MB/.test(tiles.index), `the index tile: ${tiles.index}`);
    tokenLabel = tiles.spot.match(/(\S+) \/ MB/)?.[1] ?? "";
    // The charts drew the days the node has (a new chain: today).
    for (const chart of ["allocated", "spot", "surge", "cpu", "net"]) check(/\d/.test(await said(`${chart}-figures`)), `the ${chart} chart shows no figures`);
    check(!/\d{7,}/.test(await page.locator("main").innerText()), "a count of bytes is shown");
    check(num(await said("quote-total")) > 0, "no price is quoted");
    for (const part of ["index-market", "trade", "fund", "proposals", "changes"]) check((await at(part).innerText()).includes("Not available yet."), `${part} does not say it is not built`);
    check((await page.locator('[data-testid="param"]').count()) >= 10, "the parameters are not listed");
    await at("position-reserved").waitFor({ timeout: T });
    check((await said("position-reserved")).includes("0.0 MB"), `a new account holds a reservation: ${await said("position-reserved")}`);
    // The network keeps no record of a transaction unless the account asks: said, with the offer.
    check((await said("history-off")).includes("The network keeps no history of your disk"), `a new account's history: ${await said("history")}`);
    check((await said("own-now")).includes("In use") && (await said("own-now")).includes("Reserved"), "the account's disk as it is now is not shown");
    await snap(p, "new-account");
    return Object.values(tiles).join(" | ");
});

await step(p, "what the page shows is asked as live queries: it opened them, and read nothing with a call", async () => {
    const { live, reads } = askedOfPage();
    check(live > 0, "the page opened no live query");
    check(reads.length === 0, `the page read with a call: ${[...new Set(reads)].join(", ")}`);
    return `${live} live queries opened so far; 0 reads by a call`;
});

if (process.env.BUILD && process.env.CHAIN) {
    await step(p, "the account is given fuel from the chain's treasury, and the open page shows it with nothing pressed", async () => {
        const before = await fuel();
        // A REFILL MADE ELSEWHERE (the treasury moves tokens into the account's fuel): the open page shows it by
        // itself. Nothing is pressed and the page is not loaded again.
        const loaded = loads;
        execFileSync("bash", [path.join(TREE, "tools/apps-demo/fuel.sh"), process.env.BUILD, process.env.CHAIN, NAME], { stdio: "pipe" });
        const after = await waitFor("more fuel on the open page, with nothing pressed", async () => ((await fuel()) > before ? await fuel() : 0));
        check(loads === loaded, "the page was loaded again");
        return `${before} → ${after} ${tokenLabel}, on the open page`;
    });
}

if (KEEP) {
    await step(p, "the account has the network keep its history", async () => {
        const offer = await said("history-off");
        await at("keep-history").click();
        await waitFor("the history kept", async () => !(await at("history-off").count()) || Promise.reject(new Error(await said("history-problem").catch(() => "waiting"))), 90000);
        check((await said("history")).includes("The network keeps a record of each of your transactions."), `the history's card: ${await said("history")}`);
        return offer.match(/Each kept record costs [^.]+\.\d+ \S+|Keeping it costs nothing[^.]*/)?.[0] ?? offer;
    });
}

let reserved = { total: 0, curve: 0 };
await step(p, `reserve ${RESERVE} MB: the three parts of the price add up to the total, and the positions and the history show it`, async () => {
    await at("amount").fill(RESERVE);
    await waitFor("the quote for the amount", async () => (await said("send")) === `Reserve ${Number(RESERVE).toFixed(1)} MB`);
    const [curve, network, own, total] = [num(await said("quote-curve")), num(await said("quote-network-surge")), num(await said("quote-account-surge")), num(await said("quote-total"))];
    check(curve > 0 && Math.abs(curve + network + own - total) < 1e-9 + total * 1e-12, `curve ${curve} + network surge ${network} + own surge ${own} is not the total ${total}`);
    check((await said("estimate")).startsWith("An estimate"), "the quote is not said to be an estimate");
    check((await said("reserve-note")).includes("The surge fee is not returned."), "the note on the surge is missing");
    const before = await fuel();
    await at("send").click();
    await waitFor("the reservation applied", async () => (await said("reserve-done").catch(() => "")).startsWith("Reserved") || Promise.reject(new Error(await said("reserve-problem").catch(() => "waiting"))), 90000);
    await waitFor("the reservation in the positions", async () => (await said("position-reserved")).includes(`${Number(RESERVE).toFixed(1)} MB`));
    const first = await waitFor("the reserve in the history", async () => {
        const list = await rows();
        return list[0]?.kinds.includes("reserve") ? list[0] : null;
    });
    check(first.cells[2] === `+${Number(RESERVE).toFixed(1)} MB`, `the history's disk: ${first.cells[2]}`);
    const paid = -num(first.cells[3]);
    // The estimate's rule: what was charged is the quote unless the curve moved; never off by more than a fiftieth.
    check(paid > 0 && Math.abs(paid - total) <= total / 50, `the history says ${paid} was paid; the quote was ${total}`);
    check(/^Reserved [\d,.]+ (MB|GB): [\d,.]+ \S+ \(curve [\d,.]+ \S+ \+ surge [\d,.]+ \S+\)$/.test(first.cells[7]), `the history's detail: ${first.cells[7]}`);
    check(first.cells[4] === `${Number(RESERVE).toFixed(1)} MB`, `reserved after: ${first.cells[4]}`);
    // The reservation's value is what giving it back pays: under what it cost, not its bytes at the market's price.
    const value = num(await said("position-value"));
    check(value > 0 && value < paid, `the reservation is valued at ${value}; it cost ${paid}`);
    const after = await waitFor("the fuel after it", async () => ((await fuel()) < before ? await fuel() : 0));
    reserved = { total: paid, curve };
    await snap(p, "reserved");
    return `quote ${curve} + ${network} + ${own} = ${total} ${tokenLabel}; paid ${paid}; valued at ${value} if given back; fuel ${before} → ${after}`;
});

// ---- the terminal page: the same account's figures, and a file stored and unpinned

// (THE TERMINAL IS ANOTHER TAB of the same browser: the Resources page stays open in the first.)
let term = page;
const screen = () => term.evaluate(() => window.__cli?.text() ?? "");
const until = async (what, why, ms = T) => {
    const ok = (text) => (typeof what === "string" ? text.includes(what) : what instanceof RegExp ? what.test(text) : what(text));
    const end = Date.now() + ms;
    let text = "";
    for (;;) {
        text = await screen().catch(() => "");
        if (ok(text)) return text;
        if (Date.now() > end) throw new Error(`the terminal does not show ${why ?? what}:\n${text}`);
        await term.waitForTimeout(150);
    }
};
const key = (k) => term.keyboard.press(k);
const pressUntil = async (k, what, why) => {
    for (let i = 0; ; ++i) {
        await key(k);
        try {
            return await until(what, why, 8000);
        } catch (e) {
            if (i >= 4) throw e;
        }
    }
};
const home = async () => {
    if (!(await screen()).split("\n")[0].includes("clpsi  www")) await key("F1");
    await until((t) => t.split("\n")[0].includes("clpsi  www") && /Your apps|Apps on this network/.test(t), "the landing page");
};
/** What the landing page calls each app (it lists them by their titles). */
const TITLES = { vserver: "Resources", ipfs: "Files" };
const open = async (app, shows) => {
    await home();
    const text = await screen();
    const named = (l) => new RegExp(`^.? ?\\d+ {2}(${app}|${TITLES[app] ?? app})\\b`).test(l.trim());
    const line = text.split("\n").find((l) => named(l) || new RegExp(`^.? ?\\d+ {2}.*\\b${app}\\b`).test(l.trim()) || new RegExp(`\\d {2}\\S.* ${app}( |$)`).test(l));
    const n = line?.match(/(\d+) {2}/)?.[1];
    if (!n) throw new Error(`the landing page lists no ${app}: ${text.replace(/\s*\n\s*/g, " | ").slice(0, 900)}`);
    await key(n);
    await until((t) => t.split("\n")[0].includes(`clpsi  ${app}`), `${app} in front`);
    return until(shows, `${app}'s screen`);
};

await step(p, "the terminal's Disk screen shows the same account's figures as the page", async () => {
    const onPage = { reserved: (await said("position-reserved")).match(/[\d,.]+ MB/)[0], value: await said("position-value"), spot: (await said("tile-spot")).match(/[\d,.]+/)[0] };
    // (In a tab of its own: the Resources page stays open, and is looked at again below without being loaded.)
    term = await p.context.newPage();
    await term.goto(`${CLI}/`);
    await term.waitForFunction(() => window.__cli?.ready === true, null, { timeout: T });
    // The terminal is another app: entered from its own "Sign in" row, where the network asks one thing,
    // "Continue as <account>" (one press; no name and no passkey).
    if (!(await screen()).includes(`signed in as ${NAME}`)) {
        await until((t) => t.includes("Sign in"), "the landing page");
        await key("Enter");
        const end = Date.now() + T;
        for (;;) {
            if (new URL(term.url()).host === `cli.${root}` && (await screen().catch(() => "")).includes(`signed in as ${NAME}`)) break;
            if (Date.now() > end) throw new Error("the terminal was not entered as the account");
            const go = term.locator("button.si-btn", { hasText: `Continue as ${NAME}` });
            if (await go.isVisible().catch(() => false)) await go.click();
            await term.waitForTimeout(200);
        }
    }
    await open("vserver", (t) => t.includes("Your resources") && t.includes("d   Disk"));
    const text = await pressUntil("d", (t) => t.includes("The price of a megabyte now") && /Reserved\s+[\d,.]+ MB/.test(t) && t.includes("b   Reserve disk"), "the Disk screen");
    check(new RegExp(`Reserved\\s+${onPage.reserved.replace(".", "\\.")}`).test(text), `the terminal's reservation is not the page's ${onPage.reserved}:\n${text}`);
    check(text.includes(`Giving all of the reservation back pays ${onPage.value} now.`), `the terminal's value is not the page's ${onPage.value}:\n${text}`);
    check(/Curve\s+[\d,.]+ \S+/.test(text) && /Network surge\s+[\d,.]+ \S+/.test(text) && /Your surge\s+[\d,.]+ \S+/.test(text), `the price is not in its three parts:\n${text}`);
    check(/\d+% of [\d,.]+ (MB|GB) is allocated/.test(text), `the allocation:\n${text}`);
    await term.screenshot({ path: path.join(shots, "terminal-disk.png"), fullPage: true }).catch(() => undefined);
    await key("Escape");
    return text.split("\n").filter((l) => /Reserved|Giving all|Curve|Network surge|Your surge|allocated/.test(l)).map((l) => l.trim().replace(/\s+/g, " ")).join(" | ");
});

await step(p, "a file stored from the terminal draws on the reservation, and unpinning it frees the disk", async () => {
    await open("ipfs", (t) => /no files yet|Your files|↑↓ Enter open/i.test(t));
    await until((t) => /u upload/.test(t), "the view's keys on the status bar");
    // The terminal asks in its own words before any chooser; the browser's chooser follows its answer. (A
    // chooser the headless browser did not raise leaves "Nothing was chosen": asked again, as a person would.)
    let chooser;
    for (let i = 0; !chooser; ++i) {
        await term.waitForTimeout(1000);
        await key("u");
        await until("ipfs asks for files of yours", "the terminal's own question", 30000);
        [chooser] = await Promise.all([term.waitForEvent("filechooser", { timeout: 15000 }).catch(() => null), key("Enter")]);
        if (!chooser && i >= 3) throw new Error("the browser's file chooser did not open");
    }
    await chooser.setFiles([{ name: "hello.txt", mimeType: "text/plain", buffer: Buffer.from("hello from the resources test\n".repeat(20)) }]);
    await until(/hello\.txt/, "the chosen file, before it is uploaded");
    await until(/Enter:? upload/i, "what the upload costs", 60000);
    await key("Enter");
    await until((t) => /hello\.txt/.test(t) && !/reading|ready /.test(t) && /stored|hello\.txt +\d/.test(t), "the file in the list", 120000);
    await until((t) => !/Uploading 1 file/.test(t), "the upload done", 120000);
    await pressUntil("x", "u: unpin", "what unpinning gives back");
    await key("u");
    await until(/"hello\.txt" left your files/, "the file gone from the list", 120000);
    return "hello.txt stored, then unpinned";
});

await step(p, "the Resources page, open all the while in its own tab, shows what the terminal did (the use from the reservation and the unpin: a free, or no change; neither with tokens) with nothing pressed and no load", async () => {
    // WHAT WAS DONE ELSEWHERE (a storage write from another page) IS ON THE OPEN PAGE: the service's billing
    // events said it to the plugin, and the plugin answered the page's queries again. The page was not loaded
    // again and nothing on it is pressed.
    const loaded = loads;
    await term.close();
    term = page;
    await page.bringToFront();
    await at("history").waitFor({ timeout: T });
    // The unpin's row: a free, where it removed more billed bytes than it wrote; or, where it removed exactly as
    // many (the first account of a chain: nothing of others' is in what it removes), a row that says nothing changed.
    const unpinned = (r) => r.kinds.includes("free") || r.kinds.includes("same");
    const list = await waitFor("a use and the unpin's row in the history", async () => {
        const all = await rows();
        if (all.some((r) => r.kinds.includes("useReserved")) && all.some(unpinned)) return all;
        return null;
    });
    check(loads === loaded, "the page was loaded again");
    const use = list.find((r) => r.kinds.includes("useReserved"));
    const after = list.find(unpinned);
    check(use.cells[1].includes("Use") && use.cells[3] === "—" && /^Stored [\d,.]+ (B|MB)/.test(use.cells[7]) && use.cells[7].includes("from your reserved disk"), `the use: ${use.cells.join(" | ")}`);
    if (after.kinds.includes("free")) {
        check(after.cells[1].includes("Free") && after.cells[3] === "—" && /emoved [\d,.]+ (B|MB)/.test(after.cells[7]) && after.cells[7].includes("returned to your reserved disk"), `the free: ${after.cells.join(" | ")}`);
    } else {
        check(after.cells[1] === "No change" && after.cells[2] === "—" && after.cells[3] === "—", `the row of no change: ${after.cells.join(" | ")}`);
        const said = /^Wrote ([\d,.]+ (?:B|MB)), removed ([\d,.]+ (?:B|MB)): no change to your disk$/.exec(after.cells[7]);
        check(said && said[1] === said[2], `the row of no change says: ${after.cells[7]}`);
    }
    // (Of the rows SINCE the reservation was made, newest first: what the account stored before it reserved
    // anything, the transaction that asked for its history to be kept, was bought from the market, rightly.)
    const sinceReserved = list.findIndex((r) => r.kinds.includes("reserve"));
    const bought = list.slice(0, sinceReserved < 0 ? list.length : sinceReserved).filter((r) => r.kinds.includes("useMarket"));
    check(bought.length === 0, `disk was bought from the market while a reservation covered it: ${bought.map((r) => r.cells.join(" | ")).join(" ;; ")} (all: ${list.map((r) => `${r.kinds.join("+")}: ${r.cells[7]}`).join(" ;; ").slice(0, 900)})`);
    // Every row says when.
    check(list.every((r) => /\d{4}/.test(r.cells[0])), `a row has no time: ${list.map((r) => r.cells[0]).join(", ")}`);
    return `${use.cells.slice(1, 8).join(" | ")} ;; ${after.cells.slice(1, 8).join(" | ")}`;
});

await step(p, `give back ${GIVE_BACK} MB: what the page quoted is what is paid`, async () => {
    await at("mode-give-back").click();
    await at("amount").fill(GIVE_BACK);
    await waitFor("the quote for the amount", async () => (await said("send")) === `Give back ${Number(GIVE_BACK).toFixed(1)} MB`);
    const [quoted, kept] = [num(await said("quote-paid")), num(await said("quote-fee"))];
    check(quoted > 0, `nothing is quoted: ${await said("quote-paid")}`);
    // Never more than nine tenths of what those bytes cost.
    check(quoted <= (reserved.curve * Number(GIVE_BACK)) / Number(RESERVE) + 1e-9, `giving back ${GIVE_BACK} MB is quoted ${quoted}; all ${RESERVE} cost ${reserved.curve} on the curve`);
    const [fuelBefore, heldBefore] = [await fuel(), await said("held")];
    await at("send").click();
    await waitFor("the give-back applied", async () => (await said("reserve-done").catch(() => "")).startsWith("Given back") || Promise.reject(new Error(await said("reserve-problem").catch(() => "waiting"))), 90000);
    const first = await waitFor("the give-back in the history", async () => {
        const list = await rows();
        return list[0]?.kinds.includes("giveBack") ? list[0] : null;
    });
    const paid = num(first.cells[3]);
    check(first.cells[3].startsWith("+") && first.cells[2] === `-${Number(GIVE_BACK).toFixed(1)} MB`, `the history's row: ${first.cells.join(" | ")}`);
    // Nothing moved the curve between the quote and the transaction on this chain: the same to the last digit, and never more.
    check(paid <= quoted + 1e-9 && quoted - paid <= quoted / 50, `the history says ${paid} was paid; the quote was ${quoted}`);
    await waitFor("the smaller reservation", async () => (await said("held")) !== heldBefore);
    await snap(p, "given-back");
    return `quoted ${quoted} ${tokenLabel} (the network keeps ${kept}); paid ${paid}; reserved ${heldBefore} → ${await said("held")}; fuel ${fuelBefore} → ${await fuel()}`;
});

// (The network's figures of EVERY block need the service's block event, which it does not emit yet:
// gofractally/psibase#2451. Until then they are as of the block they were read at, the page says which, and a
// person's press reads them again. The page asks nothing by itself: the step that waited for the block to rise
// with nothing pressed is gone with the loop that asked for it.)
await step(p, "the network's figures say the block they are as of, and \"read again\" (a press) brings a later block's", async () => {
    const block = async () => Number((await said("again")).match(/block (\d+)/)?.[1] ?? 0);
    const first = await block();
    await page.waitForTimeout(3000);
    await at("again").click();
    const later = await waitFor("a later block's figures after the press", async () => ((await block()) > first ? await block() : 0), 40000);
    return `block ${first} → ${later}`;
});

/** The supervisor's host frame of the page. */
const hostFrame = () => page.frames().find((f) => f.parentFrame() === page.mainFrame() && f.url().startsWith(`${S}://supervisor.${root}/host.html`));
const hostInFrame = async (on) => {
    const frame = hostFrame();
    if (!frame) throw new Error("the page has no host frame of the supervisor's");
    await frame.evaluate((on) => (on ? window.localStorage.setItem("__e2e-host-frame", "in-frame") : window.localStorage.removeItem("__e2e-host-frame")), on);
};
await step(p, "the client plugin cannot be had (the node does not give its file): the page says why and offers Try again, not \"Reading\" for ever; once the node gives the file, one press shows the page", async () => {
    let refuse = true;
    const asked = [];
    const answer = async (route) => {
        asked.push(refuse ? 503 : 200);
        return refuse ? route.fulfill({ status: 503, contentType: "text/plain", body: "not now" }) : route.continue();
    };
    const file = `${S}://vserver.${root}/client/client-plugin.wasm`;
    await p.context.route(file, answer);
    await hostInFrame(true);
    try {
        await page.reload();
        const failed = at("page-failed");
        await failed.waitFor({ timeout: T });
        check(asked.length > 0, "the plugin's file was not asked for where the walk could answer");
        const words = (await failed.innerText()).replace(/\s+/g, " ");
        check(words.includes("This could not be read:") && /client plugin|503/.test(words), `the page does not say why: ${words}`);
        check((await at("tiles").count()) === 0, "figures are shown beside the failure");
        await snap(p, "page-failed");
        const loaded = loads;
        refuse = false;
        await failed.getByRole("button", { name: "Try again" }).click();
        await at("tiles").waitFor({ timeout: T });
        await at("fuel-balance").waitFor({ timeout: T });
        check((await failed.count()) === 0, "the failure is still shown");
        check(loads === loaded, "the page was loaded again");
        return `"${words.slice(0, 140)}"; then the page, after one press (the file was asked for ${asked.length} time(s))`;
    } finally {
        await p.context.unroute(file, answer).catch(() => undefined);
        await hostInFrame(false).catch(() => undefined);
        await page.reload();
        await at("tiles").waitFor({ timeout: T }).catch(() => undefined);
    }
});

await step(p, "over the whole run the page read nothing with a call: every figure it showed, its own and what was done elsewhere, was a live query's answer", async () => {
    const { live, reads, calls } = askedOfPage();
    check(live > 0, "the page opened no live query");
    check(reads.length === 0, `the page read with a call ${reads.length} time(s): ${[...new Set(reads)].join(", ")}`);
    return `${live} live queries, ${calls} calls (all of them commands), 0 reads by a call`;
});

const PANELS = ["tiles", "cpu-price", "net-price", "disk-allocated", "disk-spot", "disk-surge", "own-disk", "index-market", "reserve", "trade", "fund", "positions", "history", "proposals", "params", "changes"];

await step(p, "the page shows its figures soon after it is opened (the target is 2 s)", async () => {
    const times = [];
    for (let i = 0; i < 3; i++) {
        const from = Date.now();
        await page.goto(`${PAGE}/`);
        await at("tiles").waitFor({ timeout: T });
        const tiles = Date.now() - from;
        await at("position-reserved").waitFor({ timeout: T });
        times.push([tiles, Date.now() - from]);
    }
    const said = times.map(([tiles, all]) => `${tiles} ms to the tiles, ${all} ms to the account's positions`).join("; ");
    const worst = Math.max(...times.slice(1).map(([, all]) => all));
    return `${said}${worst > 2000 ? "  OVER THE 2 s TARGET" : ""}`;
});

await step(p, "pictures of the finished page and of each panel, at desktop and phone width", async () => {
    await at("mode-reserve").click();
    const taken = [];
    for (const [name, width, height] of [["desktop", 1280, 1000], ["phone", 390, 844]]) {
        await page.setViewportSize({ width, height });
        await page.waitForTimeout(500);
        if (name === "phone") {
            // Nothing is wider than the phone's screen.
            const wide = await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
            check(wide <= 1, `the page is ${wide}px wider than a phone's screen`);
        }
        await page.screenshot({ path: `${shots}/resources-${name}.png`, fullPage: true });
        taken.push(`${shots}/resources-${name}.png`);
        for (const panel of PANELS) {
            await at(panel).first().scrollIntoViewIfNeeded();
            await at(panel).first().screenshot({ path: `${shots}/${name}-${panel}.png` });
        }
    }
    return `${taken.join(", ")}, and ${shots}/{desktop,phone}-<panel>.png for ${PANELS.length} panels`;
});

await done();
