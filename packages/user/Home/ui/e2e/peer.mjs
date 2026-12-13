// THE PEER INTRODUCER, END TO END, on a running chain: two accounts in two browser contexts, each in its own dock,
// an app's page in each (Profiles: any page of the network has the page library, `/common/common-lib.js`), and a
// blob from the one to the other and back WITH NO TRANSACTION.
//
//   CHAT_LIB=<…/notes/e2e/chat-lib.mjs> node packages/user/Home/ui/e2e/peer.mjs [out-dir]
//
// The node must have the introducer (`psibase install --local XIntro`) and this tree's CommonApi, Supervisor, Home
// and Profiles. What it asserts is printed as it goes; it exits 1 at the first thing that does not hold.
const libPath = process.env.CHAT_LIB;
if (!libPath) throw new Error("CHAT_LIB: the path of the scratch chain's e2e library (chat-lib.mjs)");
const { launch, newDevice, signUp, openApp, appFrame, originOf, testName, sleep, until } = await import(libPath);
const { mkdirSync, writeFileSync } = await import("node:fs");
const out = process.argv[2];
if (out) mkdirSync(out, { recursive: true });

const APP = "profiles";
const OTHER = "contacts";
const ok = (what, more = "") => console.log(`ok   ${what}${more ? `  (${more})` : ""}`);
const must = (cond, what, more = "") => {
    if (!cond) {
        console.log(`FAIL ${what}  ${more}`);
        process.exit(1);
    }
    ok(what, more);
};
const explorer = async (query) => (await (await fetch(`${originOf("explorer")}/graphql`, { method: "POST", headers: { "Content-Type": "application/graphql" }, body: query })).json()).data;
// WHAT SAYS A BLOCK HOLDS NO TRANSACTION. The explorer's query gives a block's size and its header's size and no
// list of its transactions; what is left when the header is taken away (the transactions, what their subjective
// calls returned, the proof hash and the optional sections) is 105 or 106 bytes in a block with no transaction on
// this chain, and at least 168 in every block that holds one (measured over 400 blocks of the scratch chain,
// 2026-12-12: 378 of 105/106 bytes, the other 22 from 168 to 1.7 MB). So: a block whose body is at most
// `EMPTY_BODY` bytes holds none. (A packed transaction alone is more than the difference.)
const EMPTY_BODY = 106;
const blocks = async (n) => (await explorer(`{ blocks(last: ${n}) { edges { node { size headerSize header { blockNum } } } } }`)).blocks.edges.map((e) => ({ num: e.node.header.blockNum, body: e.node.size - e.node.headerSize }));
const fuel = (device) => device.page.evaluate(() => window.__home.fuelNow());
const peerOfDock = (device) => device.page.evaluate(() => window.__home.peer);

/** In an app's frame: the page library's introducer, what it hears kept on the window, and everything the dock says to this frame about it. */
const listen = (frame) =>
    frame.evaluate(async () => {
        const lib = await import("/common/common-lib.js");
        window.__peer = lib.dock.peer;
        window.__got = [];
        window.__raw = [];
        window.addEventListener("message", (event) => {
            if (event.data && event.data.dock === 1 && typeof event.data.type === "string" && event.data.type.startsWith("peer-message")) window.__raw.push(event.data.from);
        });
        window.__peer.onMessage((m) => window.__got.push({ from: m.from, text: new TextDecoder().decode(m.data), at: performance.timeOrigin + performance.now() }));
    });
const present = (frame) => frame.evaluate(() => window.__peer.present().then(() => true, (e) => `${e.code}: ${e.message}`));
const send = (frame, to, text) =>
    frame.evaluate(async ([to, text]) => {
        const at = performance.timeOrigin + performance.now();
        try {
            await window.__peer.send(to, new TextEncoder().encode(text));
            return { at, took: performance.timeOrigin + performance.now() - at };
        } catch (e) {
            return { at, error: `${e.code}: ${e.message}` };
        }
    }, [to, text]);
const isPresent = (frame, account) =>
    frame.evaluate(async (account) => {
        const at = performance.now();
        const here = await window.__peer.isPresent(account);
        return { here, took: performance.now() - at };
    }, account);
const got = (frame) => frame.evaluate(() => window.__got);
const addContact = async (device, other) => {
    const frame = await openApp(device, OTHER);
    const done = await frame.evaluate(async (other) => {
        const lib = await import("/common/common-lib.js");
        try {
            return await lib.clientPlugin().call("add", { account: other, nickname: "", note: "" });
        } catch (e) {
            return { problem: String(e && e.message) };
        }
    }, other);
    must(!done.problem, `${device.account} has ${other} in its contacts`, JSON.stringify(done));
};
/** Another of the dock's apps brought to the front WITHOUT loading the dock again: the frames already made stay. */
const alsoOpen = async (device, app) => {
    await device.page.click("#net");
    await device.page.waitForSelector("#panel-net.open");
    // (The row's own press, sent to it directly: the panel is still sliding down when a pointer would be aimed at it.)
    await device.page.evaluate((app) => document.querySelector(`#panel-net.open [data-open="${app}"]`).click(), app);
    return until(`${app} beside the first`, async () => appFrame(device, app));
};

const browser = await launch();
try {
    const a = await newDevice(browser, { width: 1280, height: 800, label: "A" });
    const b = await newDevice(browser, { width: 393, height: 852, label: "B" });
    const A = testName("peera");
    const B = testName("peerb");
    await signUp(a, A);
    await signUp(b, B);
    ok(`two accounts, two browser contexts: ${A} (1280 wide), ${B} (393 wide)`);

    // ---- An app at its own address has no introducer.
    {
        const own = await a.context.newPage();
        await own.goto(`${originOf(APP)}/`);
        const said = await own.evaluate(async () => {
            const lib = await import("/common/common-lib.js");
            const tried = {};
            for (const [name, call] of [["present", () => lib.dock.peer.present()], ["send", () => lib.dock.peer.send("alice", new Uint8Array(1))], ["isPresent", () => lib.dock.peer.isPresent("alice")], ["iceServers", () => lib.dock.peer.iceServers()]])
                tried[name] = await call().then(() => "resolved", (e) => `${e.name} ${e.code}`);
            return tried;
        });
        must(Object.values(said).every((v) => v === "PeerError not-in-dock"), "outside the dock every call of dock.peer is refused: PeerError not-in-dock", JSON.stringify(said));
        await own.close();
    }

    // ---- Each has the other in its contacts (kept on the device by the Contacts plugin).
    await addContact(a, B);
    await addContact(b, A);

    // ---- Both online: the app's page in each dock; B has another app's page open too.
    const fa = await openApp(a, APP);
    const fb = await openApp(b, APP);
    await listen(fa);
    await listen(fb);
    must((await present(fa)) === true, `${A}'s ${APP} page is present`);
    must((await present(fb)) === true, `${B}'s ${APP} page is present`);
    const fo = await alsoOpen(b, OTHER);
    await listen(fo);
    must((await present(fo)) === true, `${B}'s ${OTHER} page is present too (another app, the same account, the same dock)`);
    const ice = await fa.evaluate(() => window.__peer.iceServers());
    must(JSON.stringify(ice) === '{"stun":[],"turn":[]}', "iceServers: empty lists, and no request", JSON.stringify(ice));

    // (Everything before this made its transactions, if any: they are in blocks by now.)
    await sleep(4000);
    const head0 = (await blocks(1))[0].num;
    const fuel0 = [await fuel(a), await fuel(b)];
    const cost0 = [await peerOfDock(a), await peerOfDock(b)];

    const seen = await isPresent(fa, B);
    must(seen.here === true, `${A} asks whether ${B} is here for ${APP}: yes (${B} has ${A} in its contacts)`, `${seen.took.toFixed(0)} ms`);
    const offer = await send(fa, B, "offer: " + "x".repeat(1200));
    must(!offer.error, `${A} sends a blob of 1207 bytes to ${B}`, offer.error ?? `the node took it in ${offer.took.toFixed(0)} ms`);
    const atB = await until("the blob at B", async () => (await got(fb))[0], 10000, 20);
    must(atB.from === A && atB.text.startsWith("offer: "), `${B}'s ${APP} page has it, from ${A}`, `${(atB.at - offer.at).toFixed(0)} ms after the send was called`);
    const answer = await send(fb, A, "answer");
    must(!answer.error, `${B} answers`, answer.error ?? `${answer.took.toFixed(0)} ms`);
    const atA = await until("the answer at A", async () => (await got(fa))[0], 10000, 20);
    must(atA.from === B && atA.text === "answer", `${A}'s ${APP} page has the answer, from ${B}`, `${(atA.at - answer.at).toFixed(0)} ms after; ${(atA.at - offer.at).toFixed(0)} ms from A's send to A holding the answer`);
    await sleep(500);
    const other = await fo.evaluate(() => ({ got: window.__got, raw: window.__raw }));
    must(other.got.length === 0 && other.raw.length === 0, `${B}'s ${OTHER} page was handed nothing: no blob for ${APP} reaches another app's frame`);
    const there = await isPresent(fa, B);
    must(there.here === true, "and presence still says yes");

    // ---- ZERO TRANSACTIONS: every block made while that went on is an empty one, and nobody paid anything.
    await sleep(3000);
    const head1 = (await blocks(1))[0].num;
    const made = (await blocks(head1 - head0 + 2)).filter((x) => x.num > head0 && x.num <= head1);
    const notEmpty = made.filter((x) => x.body > EMPTY_BODY);
    const busiest = (await blocks(400)).filter((x) => x.body > EMPTY_BODY).map((x) => x.body).sort((p, q) => p - q)[0];
    must(made.length === head1 - head0 && made.length >= 3 && notEmpty.length === 0, `ZERO TRANSACTIONS: blocks ${head0 + 1} to ${head1}, every block made from before the first question to after the answer (${made.length} of them), hold none`, notEmpty.length ? JSON.stringify(notEmpty) : `bodies ${[...new Set(made.map((x) => x.body))].sort().join("/")} bytes; the smallest block WITH a transaction in the last 400 has ${busiest ?? "?"}`);
    const fuel1 = [await fuel(a), await fuel(b)];
    must(JSON.stringify(fuel0) === JSON.stringify(fuel1), "both accounts' fuel is what it was", JSON.stringify(fuel1.map((f) => f && f.balance)));
    const cost1 = [await peerOfDock(a), await peerOfDock(b)];
    const spent = (i) => Object.fromEntries(Object.keys(cost1[i].cost).map((k) => [k, cost1[i].cost[k] - cost0[i].cost[k]]));
    console.log(`cost on the sockets for: 2 presence questions and their answers, 1 blob of 1207 bytes, 1 answer of 6 bytes\n     ${A}: ${JSON.stringify(spent(0))}\n     ${B}: ${JSON.stringify(spent(1))}`);

    // ---- Presence says nothing of another app: A's page of the OTHER app asks about B, who is present for it; then B leaves it.
    {
        const fao = await alsoOpen(a, OTHER);
        await listen(fao);
        await present(fao);
        must((await isPresent(fao, B)).here === true, `${A}'s ${OTHER} page asks about ${B} in ${OTHER}: yes`);
        await fo.evaluate(() => window.__peer.absent());
        await sleep(300);
        const gone = await isPresent(fao, B);
        must(gone.here === false, `${B} leaves ${OTHER}: ${A}'s ${OTHER} page is told no`, `${gone.took.toFixed(0)} ms`);
        must((await isPresent(fa, B)).here === true, `while ${A}'s ${APP} page is still told yes: one app's presence says nothing of another's`);
    }

    // ---- An app that is not open. First without the setting (Profiles is not `chat`: off until the account says so).
    await b.page.goto(`${originOf("home")}/`);
    await until("B's dock at its desktop", async () => (await b.page.evaluate(() => window.__home?.account ?? null)) === B && !(await b.page.evaluate(() => window.__home.active)));
    await sleep(1500);
    must(!(await peerOfDock(b)).reach.includes(APP), `${B}'s dock, with no app open: ${APP} may not reach it while closed (the default for every app but chat)`, JSON.stringify((await peerOfDock(b)).reach));
    must((await isPresent(fa, B)).here === false, `${A} asks whether ${B} is here for ${APP}: no`);
    const lost = await send(fa, B, "nobody home");
    must(!lost.error, `${A} sends anyway: the node says the same as ever`, `${lost.took.toFixed(0)} ms`);
    await sleep(800);
    must((await peerOfDock(b)).held.length === 0 && !appFrame(b, APP), `nothing is held at ${B} and no page was loaded`);

    // ---- With the setting: the account says Profiles may reach it while closed (its page has asked to be present here before, so Settings lists it).
    {
        const f = await openApp(b, APP);
        await listen(f);
        await present(f);
        await b.page.click("#me");
        await b.page.click('#panel-me [data-do="me-settings"]');
        const row = b.page.locator(`#panel-me [data-do="reach"][data-app="${APP}"]`);
        must((await row.getAttribute("aria-checked")) === "false", `${B}'s Settings list "May reach you when closed": ${APP}, off`);
        const box = await row.boundingBox();
        must(box.height >= 44, "the row is a touch target at phone width", `${box.height.toFixed(0)} px high at 393 wide`);
        if (out) await b.page.screenshot({ path: `${out}/settings-reach-phone.png` });
        await row.click();
        must((await b.page.locator(`#panel-me [data-do="reach"][data-app="${APP}"]`).getAttribute("aria-checked")) === "true", "pressed: on");
        if (out) await b.page.screenshot({ path: `${out}/settings-reach-on-phone.png` });
        // (The setting is the account's: written to its file, sealed, when the vault can. Either way it holds on this device.)
        await sleep(4000);
    }
    await b.page.goto(`${originOf("home")}/`);
    await until("B's dock at its desktop again", async () => (await b.page.evaluate(() => window.__home?.account ?? null)) === B && (await peerOfDock(b)).reach.includes(APP));
    await sleep(1500);
    must(!appFrame(b, APP), `${B} has no app open`);
    must((await isPresent(fa, B)).here === true, `${A} asks whether ${B} is here for ${APP}: yes (reachable while closed)`);
    const ring = await send(fa, B, "ring");
    must(!ring.error, `${A} sends to ${B}, whose ${APP} page is closed`);
    const held = await until("held at B", async () => ((await peerOfDock(b)).held.length ? (await peerOfDock(b)).held : undefined), 10000, 50);
    must(held.length === 1 && held[0].app === APP && held[0].from === A && held[0].count === 1, `${B}'s dock holds it`, JSON.stringify(held));
    const badge = b.page.locator("#intro");
    must(await badge.isVisible(), "the dock's bar says so", `"${await badge.getAttribute("aria-label")}"`);
    must(!(await b.page.evaluate(() => window.__home.active)), "nothing was brought to the front: the desktop is still what is shown");
    const woken = await until("the app's page loaded behind", async () => appFrame(b, APP), 15000, 100);
    ok(`${APP}'s page was loaded in the background`);
    if (out) await b.page.screenshot({ path: `${out}/held-bar-phone.png` });
    await badge.click();
    await sleep(400);
    const rowBox = await b.page.locator(`#panel-intro [data-open="${APP}"]`).boundingBox();
    must(rowBox && rowBox.height >= 44, "its panel drops from under the bar: who, and which app", (await b.page.locator("#panel-intro").innerText()).replace(/\s+/g, " "));
    if (out) await b.page.screenshot({ path: `${out}/held-panel-phone.png` });
    await b.page.keyboard.press("Escape");
    await until("the woken page's library", async () => woken.evaluate(() => !!document.body).catch(() => false));
    await listen(woken);
    must((await present(woken)) === true, `the page says it is present`);
    const late = await until("the held blob at the page", async () => (await got(woken))[0], 5000, 20);
    must(late.from === A && late.text === "ring", `and is handed what was held, from ${A}`);
    must((await peerOfDock(b)).held.length === 0 && !(await badge.isVisible()), "the dock's bar is clear again");

    // ---- Who may reach the account: B takes A out of its contacts.
    {
        const f = await alsoOpen(b, OTHER);
        const removed = await f.evaluate(async (other) => (await import("/common/common-lib.js")).clientPlugin().call("remove", { account: other }), A);
        must(!removed.problem, `${B} removes ${A} from its contacts`, JSON.stringify(removed));
        // (The dock hears the plugin's event; it would also ask again within half a minute.)
        const told = await until("presence refused", async () => ((await isPresent(fa, B)).here === false ? true : undefined), 45000, 500);
        must(told === true, `${A} asks whether ${B} is here for ${APP}: no, as if ${B} were away`);
    }
    console.log("PASS");
} finally {
    await browser.close();
}
