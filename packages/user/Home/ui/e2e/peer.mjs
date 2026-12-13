// THE PEER INTRODUCER, END TO END, on a running chain: two accounts in two browser contexts, each in its own dock,
// an app's page in each, and a message from the one to the other and back WITH NO TRANSACTION.
//
// THE APP IS CHAT: only an app that PUBLISHES A MESSAGE SCHEMA (`/message-schema` of its site) sends anything
// through the dock, and Chat is the first. What is sent here is an envelope of Chat's schema (type `knock`, a
// clear type) whose BODY IS THE WALK'S OWN TEXT: the dock checks the envelope's header and never reads a body, so
// it passes; Chat's own page, which is also listening, hands it to its plugin, which drops it (it is no knock).
// The envelopes are packed by the dock's own records (`window.__home.envelope`). Then: what the dock refuses
// (not an envelope, another app's label, an unknown type, a sealed type sent clear, an app with no schema), and
// INSTANCES (a second browser context signed in as B): a call reaches both, both replies come back labelled, a
// follow-up reaches one, and a reply from an instance that was never asked is refused.
//
//   CHAT_LIB=<…/notes/e2e/chat-lib.mjs> node packages/user/Home/ui/e2e/peer.mjs [out-dir]
//
// The node must have the introducer (`psibase install --local XIntro`) and this tree's CommonApi, Supervisor, Home
// and Profiles. What it asserts is printed as it goes; it exits 1 at the first thing that does not hold.
const libPath = process.env.CHAT_LIB;
if (!libPath) throw new Error("CHAT_LIB: the path of the scratch chain's e2e library (chat-lib.mjs)");
const { launch, newDevice, signUp, signIn, openApp, appFrame, originOf, testName, sleep, until } = await import(libPath);
const { mkdirSync, writeFileSync } = await import("node:fs");
const out = process.argv[2];
if (out) mkdirSync(out, { recursive: true });

const APP = "chat";
const OTHER = "contacts";
/** An app with a page and no message schema. */
const MUTE = "profiles";
/** The type the walk's own text rides in: a clear type of Chat's schema. */
const TYPE = "knock";
/** An envelope of `app`'s, as bytes (an array): packed by the dock's own records. */
const envelope = (device, type, text, more = {}) => device.page.evaluate(([app, type, more]) => window.__home.envelope(app, type, more), [more.app ?? APP, type, { ...more, text }]);
/** The text of an envelope's body, as the page that got it reads it (the body is the last of the record: after the two names). */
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
// (On the node of head, measured 2026-12-13 over 700 blocks of the scratch chain: 109 to 112 bytes with no transaction, 128
// for the newest block while it is the head, at least 323 with one. The node's own periodic block is 174.)
const EMPTY_BODY = 128;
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
        // (The envelope's bytes as text: the walk's own text is at the end of it, after the header.)
        window.__peer.onMessage((m) => window.__got.push({ from: m.from, instance: m.instance, text: new TextDecoder().decode(m.data), at: performance.timeOrigin + performance.now() }));
    });
const present = (frame) => frame.evaluate(() => window.__peer.present().then(() => true, (e) => `${e.code}: ${e.message}`));
/** Sends bytes (an array) as they are. */
const sendBytes = (frame, to, bytes, instance) =>
    frame.evaluate(async ([to, bytes, instance]) => {
        const at = performance.timeOrigin + performance.now();
        try {
            await window.__peer.send(to, new Uint8Array(bytes), instance ?? undefined);
            return { at, took: performance.timeOrigin + performance.now() - at };
        } catch (e) {
            return { at, error: `${e.code}: ${e.message}`, code: e.code };
        }
    }, [to, bytes, instance ?? null]);
/** Sends the walk's text in an envelope of the app's schema, from the page in `device`'s dock. */
const send = async (device, frame, to, text, more = {}) => sendBytes(frame, to, await envelope(device, more.type ?? TYPE, text, more), more.instance);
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
    must(JSON.stringify(ice) === '{"stun":[],"turn":[],"relayOnly":false,"hostFailure":null}', "iceServers: the dock's answer, empty for an account that added no server of its own (e2e/connections.mjs walks one that did)", JSON.stringify(ice));

    // (Everything before this made its transactions, if any. The app's own page works on after it opens - Chat
    // publishes keys and keeps its settings - so the measure starts only when the chain has been quiet: six
    // blocks in a row with nothing in them.)
    await until("six empty blocks in a row", async () => (await blocks(6)).every((x) => x.body <= EMPTY_BODY), 90000, 1000);
    const head0 = (await blocks(1))[0].num;
    const fuel0 = [await fuel(a), await fuel(b)];
    const cost0 = [await peerOfDock(a), await peerOfDock(b)];

    const seen = await isPresent(fa, B);
    must(seen.here === true, `${A} asks whether ${B} is here for ${APP}: yes (${B} has ${A} in its contacts)`, `${seen.took.toFixed(0)} ms`);
    const offer = await send(a, fa, B, "offer: " + "x".repeat(1200));
    must(!offer.error, `${A} sends a blob of 1207 bytes to ${B}`, offer.error ?? `the node took it in ${offer.took.toFixed(0)} ms`);
    const atB = await until("the blob at B", async () => (await got(fb))[0], 10000, 20);
    must(atB.from === A && atB.text.includes("offer: xxxx") && /^[0-9a-f]{16}$/.test(atB.instance), `${B}'s ${APP} page has it, from ${A} and the instance of ${A} that sent it`, `${(atB.at - offer.at).toFixed(0)} ms after the send was called`);
    const answer = await send(b, fb, A, "answer");
    must(!answer.error, `${B} answers`, answer.error ?? `${answer.took.toFixed(0)} ms`);
    const atA = await until("the answer at A", async () => (await got(fa))[0], 10000, 20);
    must(atA.from === B && atA.text.endsWith("answer"), `${A}'s ${APP} page has the answer, from ${B}`, `${(atA.at - answer.at).toFixed(0)} ms after; ${(atA.at - offer.at).toFixed(0)} ms from A's send to A holding the answer`);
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
    console.log(`cost on the sockets for: 2 presence questions and their answers, 1 envelope with a body of 1207 bytes, 1 with a body of 6 bytes\n     ${A}: ${JSON.stringify(spent(0))}\n     ${B}: ${JSON.stringify(spent(1))}`);

    // ---- THE ENVELOPE: what the app's published schema does not name does not pass.
    {
        const tried = [
            ["bytes that are no envelope", Array.from(new TextEncoder().encode("raw bytes")), "bad-envelope"],
            [`an envelope that says it is ${MUTE}'s, from ${APP}'s page`, await envelope(a, TYPE, "x", { app: MUTE }), "bad-envelope"],
            ["a type the schema does not have", await envelope(a, "letter", "x"), "unknown-type"],
            ["a sealed type (mail) sent clear", await envelope(a, "mail", "x", { sealed: false }), "unknown-type"],
            ["a clear type that claims to be sealed", await envelope(a, TYPE, "x", { sealed: true }), "unknown-type"],
            ["a type that is only ever inside a sealed one", await envelope(a, "message", "x"), "unknown-type"],
            ["a version of the schema that is not published", await envelope(a, TYPE, "x", { version: 99 }), "unknown-type"],
        ];
        const before = (await got(fb)).length;
        for (const [what, bytes, code] of tried) {
            const said = await sendBytes(fa, B, bytes);
            must(said.code === code, `refused by ${A}'s dock: ${what}`, said.error ?? "it was sent");
        }
        const sealed = await send(a, fa, B, "what only the two ends read", { type: "mail", sealed: true });
        must(!sealed.error, "a sealed type sent sealed passes, its body never read", sealed.error ?? "");
        await until("the sealed one at B", async () => ((await got(fb)).length === before + 1 ? true : undefined), 10000, 20);
        // An app that publishes no schema sends nothing.
        const fm = await alsoOpen(a, MUTE);
        await listen(fm);
        must((await present(fm)) === true, `${A}'s ${MUTE} page is present`);
        const mute = await sendBytes(fm, B, await envelope(a, TYPE, "x", { app: MUTE }));
        must(mute.code === "no-schema", `${MUTE} publishes no message schema: its page sends nothing`, mute.error ?? "it was sent");
    }

    // ---- INSTANCES: B signs in in a second browser context. One account, two docks, two connections.
    {
        const b2 = await newDevice(browser, { width: 1280, height: 800, label: "B2" });
        await signIn(b2, B);
        const fb2 = await openApp(b2, APP);
        await listen(fb2);
        must((await present(fb2)) === true, `${B}'s second instance is present for ${APP}`);
        const instance = (frame) => frame.evaluate(() => window.__peer.instance());
        const [ia, ib, ib2] = [await instance(fa), await instance(fb), await instance(fb2)];
        must(new Set([ia, ib, ib2]).size === 3 && [ia, ib, ib2].every((i) => /^[0-9a-f]{16}$/.test(i)), "each dock's connection has its own instance id, the node's word", `${ia} ${ib} ${ib2}`);
        const count = async (frame) => (await got(frame)).length;
        const [nb, nb2] = [await count(fb), await count(fb2)];
        // A CALL to the account: the request reaches BOTH instances.
        const request = await envelope(a, "knock", "who is there", { id: 7 });
        const calling = fa.evaluate(async ([to, bytes]) => {
            const heard = [];
            const call = window.__peer.call(to, new Uint8Array(bytes), { onReply: (r) => heard.push(r.instance) });
            window.__call = call;
            const all = await call.replies.then((r) => r.map((m) => ({ from: m.from, instance: m.instance, text: new TextDecoder().decode(m.data) })), (e) => `${e.code}: ${e.message}`);
            return { heard, all };
        }, [B, request]);
        await until("the request at both instances of B", async () => ((await count(fb)) === nb + 1 && (await count(fb2)) === nb2 + 1 ? true : undefined), 10000, 20);
        const asked = [(await got(fb)).at(-1), (await got(fb2)).at(-1)];
        must(asked.every((m) => m.from === A && m.instance === ia), `a broadcast reaches both instances of ${B}, each told it is from ${A}'s instance`, JSON.stringify(asked.map((m) => m.instance)));
        // BOTH answer, to the instance that asked.
        const r1 = await send(b, fb, A, "from the phone", { type: "welcome", id: 7, instance: ia });
        const r2 = await send(b2, fb2, A, "from the laptop", { type: "welcome", id: 7, instance: ia });
        must(!r1.error && !r2.error, "both instances answer the call", `${r1.error ?? ""} ${r2.error ?? ""}`);
        await sleep(600);
        await fa.evaluate(() => window.__call.close());
        const done = await calling;
        must(Array.isArray(done.all) && done.all.length === 2 && done.all.every((m) => m.from === B), "BOTH replies are delivered: the dock picked neither", JSON.stringify(done));
        must(new Set(done.all.map((m) => m.instance)).size === 2 && done.all.find((m) => m.text.includes("from the phone")).instance === ib && done.all.find((m) => m.text.includes("from the laptop")).instance === ib2, "each labelled with the instance that sent it");
        // The same instance answering again: its own dock refuses (the request is answered).
        const twice = await send(b, fb, A, "again", { type: "welcome", id: 7, instance: ia });
        must(twice.code === "unsolicited-reply", "a second reply of the same instance is refused: unsolicited-reply", twice.error ?? "it was sent");
        // A FOLLOW-UP TO ONE INSTANCE reaches that one only.
        const [mb, mb2] = [await count(fb), await count(fb2)];
        const only = await send(a, fa, B, "only the laptop", { instance: ib2 });
        must(!only.error, `${A} writes to one instance of ${B}`, only.error ?? "");
        await until("the follow-up at the laptop", async () => ((await count(fb2)) === mb2 + 1 ? true : undefined), 10000, 20);
        await sleep(500);
        must((await count(fb)) === mb, "the other instance was handed nothing");
        // A REPLY FROM AN INSTANCE THAT WAS NEVER SENT THE REQUEST is refused.
        const one = await send(a, fa, B, "you alone", { type: "knock", id: 8, instance: ib });
        must(!one.error, `a request to one instance of ${B}`, one.error ?? "");
        await until("the request at the phone", async () => ((await count(fb)) === mb + 1 ? true : undefined), 10000, 20);
        const stray = await send(b2, fb2, A, "me too", { type: "welcome", id: 8, instance: ia });
        must(stray.code === "unsolicited-reply", "the instance that was not asked cannot answer: unsolicited-reply", stray.error ?? "it was sent");
        // An instance that is not there.
        const nobody = await send(a, fa, B, "x", { instance: "00000000000000aa" });
        must(nobody.code === "no-instance", "an instance that is no connection of the account: no-instance", nobody.error ?? "it was sent");
        await b2.context.close();
    }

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

    // ---- An app that is not open. NO APP may reach the account while closed until the account says so (not Chat
    // either: an app is a name on the chain). The app's page asked to be present, so Settings has a row for it, off;
    // the account turns it on. Then the dock is present for it, holds what comes, says so in its bar and loads the
    // page behind. Then the account turns it off again.
    {
        must(!(await peerOfDock(b)).reach.includes(APP), `before ${B} said anything, ${APP} may not reach it while closed`);
        await b.page.click("#me");
        await b.page.click('#panel-me [data-do="me-settings"]');
        const row = b.page.locator(`#panel-me [data-do="reach"][data-app="${APP}"]`);
        await until("the row for the app whose page asked to be present", () => row.isVisible());
        must((await row.getAttribute("aria-checked")) === "false", `${B}'s Settings list "May reach you when closed": ${APP}, OFF until pressed`);
        await row.click();
        must((await b.page.locator(`#panel-me [data-do="reach"][data-app="${APP}"]`).getAttribute("aria-checked")) === "true", "pressed: on");
        await b.page.keyboard.press("Escape");
        await sleep(4000);
    }
    await b.page.goto(`${originOf("home")}/`);
    await until("B's dock at its desktop again", async () => (await b.page.evaluate(() => window.__home?.account ?? null)) === B && (await peerOfDock(b)).reach.includes(APP));
    await sleep(1500);
    must(!appFrame(b, APP), `${B} has no app open`);
    must((await isPresent(fa, B)).here === true, `${A} asks whether ${B} is here for ${APP}: yes (reachable while closed)`);
    // (Chat's own page takes what is held the moment it has loaded, sooner than a walk can look: its document is
    // kept waiting here until the bar and the panel have been seen.)
    let letIn;
    const gate = new Promise((go) => (letIn = go));
    const waits = async (route) => {
        if (route.request().resourceType() === "document") await gate;
        await route.continue().catch(() => {});
    };
    await b.context.route(`${originOf(APP)}/**`, waits);
    await b.context.addInitScript(() => {
        window.__told = [];
        window.addEventListener("message", (event) => {
            const said = event.data;
            if (said && said.dock === 1 && said.type === "peer-message") window.__told.push({ from: said.from, text: new TextDecoder().decode(said.data) });
        });
    });
    const ring = await send(a, fa, B, "ring");
    must(!ring.error, `${A} sends to ${B}, whose ${APP} page is closed`);
    const held = await until("held at B", async () => ((await peerOfDock(b)).held.length ? (await peerOfDock(b)).held : undefined), 10000, 50);
    must(held.length === 1 && held[0].app === APP && held[0].from === A && held[0].count === 1, `${B}'s dock holds it`, JSON.stringify(held));
    const badge = b.page.locator("#intro");
    must(await badge.isVisible(), "the dock's bar says so", `"${await badge.getAttribute("aria-label")}"`);
    must(!(await b.page.evaluate(() => window.__home.active)), "nothing was brought to the front: the desktop is still what is shown");
    if (out) await b.page.screenshot({ path: `${out}/held-bar-phone.png` });
    await badge.click();
    await sleep(400);
    const rowBox = await b.page.locator(`#panel-intro [data-open="${APP}"]`).boundingBox();
    must(rowBox && rowBox.height >= 44, "its panel drops from under the bar: who, and which app", (await b.page.locator("#panel-intro").innerText()).replace(/\s+/g, " "));
    if (out) await b.page.screenshot({ path: `${out}/held-panel-phone.png` });
    await b.page.keyboard.press("Escape");
    letIn();
    await sleep(300);
    await b.context.unroute(`${originOf(APP)}/**`, waits);
    const woken = await until("the app's page loaded behind", async () => appFrame(b, APP), 15000, 100);
    ok(`${APP}'s page was loaded in the background`);
    // (Chat's page says it is present by itself and is handed what was held at once: what the dock told the
    // frame is read from the record the walk put in every document of this context before the page ran.)
    const late = await until("the held blob at the page", async () => woken.evaluate(() => (window.__told ?? [])[0]).catch(() => undefined), 15000, 50);
    must(late.from === A && late.text.endsWith("ring"), `and is handed what was held, from ${A}`);
    must((await peerOfDock(b)).held.length === 0 && !(await badge.isVisible()), "the dock's bar is clear again");

    // ---- The account turns it off: Settings list Chat under "May reach you when closed", on.
    {
        await b.page.click("#me");
        await b.page.click('#panel-me [data-do="me-settings"]');
        const row = b.page.locator(`#panel-me [data-do="reach"][data-app="${APP}"]`);
        must((await row.getAttribute("aria-checked")) === "true", `${B}'s Settings list "May reach you when closed": ${APP}, on`);
        const box = await row.boundingBox();
        must(box.height >= 44, "the row is a touch target at phone width", `${box.height.toFixed(0)} px high at 393 wide`);
        if (out) await b.page.screenshot({ path: `${out}/settings-reach-phone.png` });
        await row.click();
        must((await b.page.locator(`#panel-me [data-do="reach"][data-app="${APP}"]`).getAttribute("aria-checked")) === "false", "pressed: off");
        await sleep(4000);
        await b.page.goto(`${originOf("home")}/`);
        await until("B's dock at its desktop, chat not reachable while closed", async () => (await b.page.evaluate(() => window.__home?.account ?? null)) === B && !(await b.page.evaluate(() => window.__home.active)) && !(await peerOfDock(b)).reach.includes(APP));
        await sleep(1500);
        must((await isPresent(fa, B)).here === false, `${A} asks whether ${B} is here for ${APP}: no`);
        const lost = await send(a, fa, B, "nobody home");
        must(!lost.error, `${A} sends anyway: the node says the same as ever`, `${lost.took.toFixed(0)} ms`);
        await sleep(800);
        must((await peerOfDock(b)).held.length === 0 && !appFrame(b, APP), `nothing is held at ${B} and no page was loaded`);
        // (On again, for what follows.)
        await b.page.click("#me");
        await b.page.click('#panel-me [data-do="me-settings"]');
        await b.page.locator(`#panel-me [data-do="reach"][data-app="${APP}"]`).click();
        await sleep(2000);
        await openApp(b, APP);
    }

    // ---- Who may reach the account: B takes A out of its contacts.
    {
        const f = await alsoOpen(b, OTHER);
        const removed = await f.evaluate(async (other) => (await import("/common/common-lib.js")).clientPlugin().call("remove", { account: other }), A);
        must(!removed.problem, `${B} removes ${A} from its contacts`, JSON.stringify(removed));
        // (The dock hears the plugin's event; it would also ask again within half a minute.)
        const told = await until("presence refused", async () => ((await isPresent(fa, B)).here === false ? true : undefined), 45000, 500);
        must(told === true, `${A} asks whether ${B} is here for ${APP}: no, as if ${B} were away`);
    }
    // ---- THE DOCK'S RING (ring.ts), its wiring in the dock's page: who is heard, what is shown, when a press is taken.
    // (Chat's frame is behind Contacts'. The asking is the walk's own, through the page library, as an app's page asks.)
    {
        const fc = appFrame(b, APP);
        const fo = appFrame(b, OTHER);
        must(fc && fo && (await b.page.evaluate(() => window.__home.active)) === OTHER, `${B} has ${OTHER} in front and ${APP} behind it`);
        const bar = b.page.locator("#ring");
        const allowed = (frame) => frame.evaluate(async () => (await import("/common/common-lib.js")).dock.ring.allowed());
        const ringNow = (frame, id, kind = "video") => frame.evaluate(async ([id, from, kind]) => (await import("/common/common-lib.js")).dock.ring.start({ id, from, kind }), [id, A, kind]);
        const ringLater = (frame, id, kind = "video") => frame.evaluate(([id, from, kind]) => void (window.__ring = import("/common/common-lib.js").then((lib) => lib.dock.ring.start({ id, from, kind }))), [id, A, kind]);
        const held = (id) => b.page.evaluate((id) => document.getElementById(id).classList.contains("hold"), id);
        const ringSwitch = () => b.page.locator(`#panel-me [data-do="ring"][data-app="${APP}"]`);
        const flat = (text) => text.replace(/\s+/g, " ").trim();
        // NO GRANT: nothing rings.
        must((await allowed(fc)) === false && (await ringNow(fc, "walk-1")) === "not-allowed" && !(await bar.isVisible()), `without the grant ${APP} is told it may not ring, and nothing is shown`);
        // THE PERSON TURNS IT ON, in Settings they opened themselves (no app asked: the switch takes the press at once).
        await b.page.click("#me");
        await b.page.click('#panel-me [data-do="me-settings"]');
        const row = flat(await ringSwitch().innerText());
        must(row.startsWith(`@${APP}`), `the row under "May ring you" names the app BY ITS ACCOUNT FIRST`, row);
        must(flat(await b.page.locator(`#panel-me [data-do="reach"][data-app="${APP}"]`).innerText()).startsWith(`@${APP}`), `and so does its row under "May reach you when closed"`);
        must(!(await held("panel-me")), "Settings the person opened take a press at once");
        await ringSwitch().click();
        must((await ringSwitch().getAttribute("aria-checked")) === "true", `pressed: ${APP} may ring`);
        await b.page.keyboard.press("Escape");
        await sleep(300);
        // WHO IS HEARD: the app is the frame's. Another app's frame, with no grant of its own, rings for nothing;
        // a message that is no frame's (the dock's own window, any origin) is not heard at all.
        must((await allowed(fo)) === false && (await ringNow(fo, "walk-2")) === "not-allowed" && !(await bar.isVisible()), `${OTHER}'s frame, which has no grant, cannot ring (and cannot ring as ${APP})`);
        await b.page.evaluate((from) => window.postMessage({ dock: 1, type: "ring", op: "start", id: 1, ring: "walk-3", from, kind: "voice" }, "*"), A);
        await sleep(300);
        must(!(await bar.isVisible()), "a ring message that comes from no app's frame is not heard");
        // THE APP BEHIND RINGS: the dock's own bar and title, the app first; no press for a moment.
        must((await allowed(fc)) === true, `${APP} is told it may ring`);
        const titleWas = await b.page.title();
        await ringLater(fc, "walk-4");
        await until("the dock's bar", () => bar.isVisible(), 5000, 20);
        const said = flat(await bar.innerText());
        must(said.startsWith(`@${APP}`) && said.includes(`@${A} is calling, with video. Accept answers without your camera`) && said.includes(`Stop @${APP} ringing`), "the dock's bar: the app by its account first, who it says is calling, and that Accept answers without the camera", said);
        must((await b.page.title()) === `@${APP}: @${A} is calling`, "the tab's title names the app first", await b.page.title());
        must(await held("ring"), "the bar is held as it comes up");
        await b.page.locator('#ring [data-do="ring-accept"]').click();
        await sleep(150);
        must((await bar.isVisible()) && (await b.page.evaluate(() => window.__home.active)) === OTHER, "a press on Accept that lands as the bar comes up does nothing");
        if (out) await b.page.screenshot({ path: `${out}/ring-bar-phone.png` });
        await until("the bar to take a press", async () => !(await held("ring")), 5000, 50);
        await b.page.locator('#ring [data-do="ring-decline"]').click();
        must((await fc.evaluate(() => window.__ring)) === "decline" && !(await bar.isVisible()), `Decline, a moment later: ${APP} is told, and the bar goes`);
        must((await b.page.title()) === titleWas, "the tab's title is what it was", await b.page.title());
        // A PAGE THAT IS SHOWN rings for itself: the dock puts no bar over it.
        await openApp(b, APP);
        await sleep(300);
        must((await ringNow(appFrame(b, APP), "walk-5")) === "not-allowed" && !(await bar.isVisible()), `${APP} in front asks: no bar of the dock's over what the person is looking at`);
        // THE APP IN FRONT ASKS FOR THE DOCK'S SETTINGS (`dock.settings()`): it chose the moment, so the switches
        // take no press at first.
        await appFrame(b, APP).evaluate(async () => (await import("/common/common-lib.js")).dock.settings());
        await until("the dock's Settings", () => ringSwitch().isVisible(), 5000, 20);
        must(await held("panel-me"), "Settings that came up at an app's asking are held");
        await ringSwitch().click();
        await sleep(150);
        must((await ringSwitch().getAttribute("aria-checked")) === "true", "a press on the app's own switch that lands as they come up changes nothing");
        await until("the switches to take a press", async () => !(await held("panel-me")), 5000, 50);
        await ringSwitch().click();
        must((await ringSwitch().getAttribute("aria-checked")) === "false" && (await b.page.locator(`#panel-me [data-do="reach"][data-app="${APP}"]`).getAttribute("aria-checked")) === "true", "a moment later the press is taken: ring off, and reach as it was");
        await b.page.keyboard.press("Escape");
    }
    console.log("PASS");
} finally {
    await browser.close();
}
