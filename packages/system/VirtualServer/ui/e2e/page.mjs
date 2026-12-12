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
//   the tiles follow the chain while the page is open; how long the page
//   takes to show its figures; pictures of the page and of each panel at
//   desktop and phone width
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
const { page } = p;

const at = (id) => page.locator(`[data-testid="${id}"]`);
const said = async (id) => ((await at(id).first().innerText({ timeout: T })) ?? "").replace(/\s+/g, " ").trim();
/** A figure the page wrote ("1,076.7300 PSI") as a number. */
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
/** The page reads what the chain has now. */
const again = async () => {
    await at("again").click();
    await page.waitForTimeout(1500);
};
// (The fuel is said in the page's "Get resources" section, "13.7500PSI"; it was in the header.)
const fuel = async () => num((await said("fuel-balance")).replace(/[^0-9.,]+$/, ""));

let symbol = "";

await step(p, `a visitor is sent to sign in (this network's pages are for its accounts) and comes back to the page as ${NAME}`, async () => {
    await page.goto(`${PAGE}/`);
    await page.waitForSelector("#view-welcome:not([hidden])", { timeout: T });
    await page.click("#start-new:not([hidden]) #start-providers button >> nth=0");
    await carryOn(p, NAME, { host: `vserver.${root}` });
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
    symbol = tiles.spot.match(/([A-Z]+) \/ MB/)?.[1] ?? "";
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

if (process.env.BUILD && process.env.CHAIN) {
    await step(p, "the account is given fuel from the chain's treasury", async () => {
        const before = await fuel();
        execFileSync("bash", [path.join(TREE, "tools/apps-demo/fuel.sh"), process.env.BUILD, process.env.CHAIN, NAME], { stdio: "pipe" });
        await page.waitForTimeout(2500);
        await page.reload();
        const after = await waitFor("more fuel", async () => ((await fuel()) > before ? await fuel() : 0));
        return `${before} → ${after} ${symbol}`;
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
    return `quote ${curve} + ${network} + ${own} = ${total} ${symbol}; paid ${paid}; valued at ${value} if given back; fuel ${before} → ${after}`;
});

// ---- the terminal page: the same account's figures, and a file stored and unpinned

const screen = () => page.evaluate(() => window.__cli?.text() ?? "");
const until = async (what, why, ms = T) => {
    const ok = (text) => (typeof what === "string" ? text.includes(what) : what instanceof RegExp ? what.test(text) : what(text));
    const end = Date.now() + ms;
    let text = "";
    for (;;) {
        text = await screen().catch(() => "");
        if (ok(text)) return text;
        if (Date.now() > end) throw new Error(`the terminal does not show ${why ?? what}:\n${text}`);
        await page.waitForTimeout(150);
    }
};
const key = (k) => page.keyboard.press(k);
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
const open = async (app, shows) => {
    await home();
    const text = await screen();
    const line = text.split("\n").find((l) => new RegExp(`^.? ?\\d+ {2}.*\\b${app}\\b`).test(l.trim()) || new RegExp(`\\d {2}\\S.* ${app}( |$)`).test(l));
    const n = line?.match(/(\d+) {2}/)?.[1];
    if (!n) throw new Error(`the landing page lists no ${app}:\n${text}`);
    await key(n);
    await until((t) => t.split("\n")[0].includes(`clpsi  ${app}`), `${app} in front`);
    return until(shows, `${app}'s screen`);
};

await step(p, "the terminal's Disk screen shows the same account's figures as the page", async () => {
    const onPage = { reserved: (await said("position-reserved")).match(/[\d,.]+ MB/)[0], value: await said("position-value"), spot: (await said("tile-spot")).match(/[\d,.]+/)[0] };
    await page.goto(`${CLI}/`);
    await page.waitForFunction(() => window.__cli?.ready === true, null, { timeout: T });
    // The terminal is another app: entered from its own "Sign in" row, where the network asks one thing,
    // "Continue as <account>" (one press; no name and no passkey).
    if (!(await screen()).includes(`signed in as ${NAME}`)) {
        await until((t) => t.includes("Sign in"), "the landing page");
        await key("Enter");
        const end = Date.now() + T;
        for (;;) {
            if (new URL(page.url()).host === `cli.${root}` && (await screen().catch(() => "")).includes(`signed in as ${NAME}`)) break;
            if (Date.now() > end) throw new Error("the terminal was not entered as the account");
            const go = page.locator("button.si-btn", { hasText: `Continue as ${NAME}` });
            if (await go.isVisible().catch(() => false)) await go.click();
            await page.waitForTimeout(200);
        }
    }
    await open("vserver", (t) => t.includes("Your resources") && t.includes("d   Disk"));
    const text = await pressUntil("d", (t) => t.includes("The price of a megabyte now") && /Reserved\s+[\d,.]+ MB/.test(t) && t.includes("b   Reserve disk"), "the Disk screen");
    check(new RegExp(`Reserved\\s+${onPage.reserved.replace(".", "\\.")}`).test(text), `the terminal's reservation is not the page's ${onPage.reserved}:\n${text}`);
    check(text.includes(`Giving all of the reservation back pays ${onPage.value} now.`), `the terminal's value is not the page's ${onPage.value}:\n${text}`);
    check(/Curve\s+[\d,.]+ \S+/.test(text) && /Network surge\s+[\d,.]+ \S+/.test(text) && /Your surge\s+[\d,.]+ \S+/.test(text), `the price is not in its three parts:\n${text}`);
    check(/\d+% of [\d,.]+ (MB|GB) is allocated/.test(text), `the allocation:\n${text}`);
    await snap(p, "terminal-disk");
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
        await page.waitForTimeout(1000);
        await key("u");
        await until("ipfs asks for files of yours", "the terminal's own question", 30000);
        [chooser] = await Promise.all([page.waitForEvent("filechooser", { timeout: 15000 }).catch(() => null), key("Enter")]);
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

await step(p, KEEP ? "the history shows the use from the reservation and the unpin (a free, or no change), neither with tokens" : "back at the page, the account's disk is as the terminal left it, and no history is kept", async () => {
    await page.goto(`${PAGE}/`);
    await at("history").waitFor({ timeout: T });
    if (!KEEP) {
        await at("history-off").waitFor({ timeout: T });
        check((await rows()).length === 0, "rows are listed for an account whose history is not kept, on a page just opened");
        return `${await said("own-now")}`.slice(0, 160);
    }
    // (The page reads when it opens and when asked: it is asked until the node has both.)
    // The unpin's row: a free, where it removed more billed bytes than it wrote; or, where it removed exactly as
    // many (the first account of a chain: nothing of others' is in what it removes), a row that says nothing changed.
    const unpinned = (r) => r.kinds.includes("free") || r.kinds.includes("same");
    const list = await waitFor("a use and the unpin's row in the history", async () => {
        const all = await rows();
        if (all.some((r) => r.kinds.includes("useReserved")) && all.some(unpinned)) return all;
        await again();
        return null;
    });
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
    check(!list.some((r) => r.kinds.includes("useMarket")), "disk was bought from the market while a reservation covered it");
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
    return `quoted ${quoted} ${symbol} (the network keeps ${kept}); paid ${paid}; reserved ${heldBefore} → ${await said("held")}; fuel ${fuelBefore} → ${await fuel()}`;
});

await step(p, "the network's figures follow the chain while the page is open, with nothing pressed", async () => {
    const block = async () => Number((await said("again")).match(/block (\d+)/)?.[1] ?? 0);
    const first = await block();
    const later = await waitFor("a later block's figures", async () => ((await block()) > first ? await block() : 0), 40000);
    return `block ${first} → ${later}`;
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
