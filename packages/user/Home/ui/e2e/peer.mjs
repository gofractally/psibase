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
// THIS WALK CANNOT PASS ON ANY NETWORK SINCE THE DOCK IS HANDED NO CONTACT LIST (Home ui/src/main.ts, the router's
// `isContact`: nobody is one), with Contacts and Chat installed too. It makes each account the other's contact
// through the Contacts app (`addContact`, below) and leans on that throughout: the dock now answers "are you there?"
// to nobody, so the first line that fails is the `must` on `seen.here === true` ("... is here for chat: yes");
// and a sender's fourth message in an hour is dropped unless it answers what this account's app just sent. It is
// left as it was, as the record of what the two docks do for contacts. WHAT WOULD LET IT PASS AGAIN: the dock
// learning from the account's own settings which of its apps answers for its contacts (not built).
//
//   CHAT_LIB=<…/notes/e2e/chat-lib.mjs> node packages/user/Home/ui/e2e/peer.mjs [out-dir]
//
// The node must have the introducer (`psibase install --local XIntro`) and this tree's CommonApi, Supervisor, Home
// and Profiles. What it asserts is printed as it goes; it exits 1 at the first thing that does not hold.
const libPath = process.env.CHAT_LIB;
if (!libPath) throw new Error("CHAT_LIB: the path of the scratch chain's e2e library (chat-lib.mjs)");
const { launch, newDevice, signUp, signIn, openApp, appFrame, originOf, testName, sleep, until } = await import(libPath);
const { mkdirSync, writeFileSync } = await import("node:fs");
const { leaveSettings, openSettingsAt } = await import(new URL("./settings-steps.mjs", import.meta.url).href);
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
    // (An app that is not open is not in the panel: "Home" there, and its icon on the home screen.)
    const open = await device.page.evaluate((app) => {
        const row = document.querySelector(`#panel-net.open [data-open="${app}"]`);
        (row ?? document.querySelector('#panel-net.open [data-do="desktop"]')).click();
        return !!row;
    }, app);
    if (!open) await device.page.locator(`#track .slot[data-key="${app}"] .launch`).click();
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

    // ---- An app that is not open. Chat may reach the account while closed BY DEFAULT (every other app: off until
    // the account says so, and no other app publishes a message schema yet): the dock is present for it, holds
    // what comes, says so in its bar and loads the page behind. Then the account turns it off in Settings.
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
        await openSettingsAt(b.page, "apps");
        const row = b.page.locator(`#settings [data-do="reach"][data-app="${APP}"]`);
        must((await row.getAttribute("aria-checked")) === "true", `${B}'s Settings list "May reach you when closed": ${APP}, on`);
        const box = await row.boundingBox();
        must(box.height >= 44, "the row is a touch target at phone width", `${box.height.toFixed(0)} px high at 393 wide`);
        if (out) await b.page.screenshot({ path: `${out}/settings-reach-phone.png` });
        await row.click();
        must((await b.page.locator(`#settings [data-do="reach"][data-app="${APP}"]`).getAttribute("aria-checked")) === "false", "pressed: off");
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
        await openSettingsAt(b.page, "apps");
        await b.page.locator(`#settings [data-do="reach"][data-app="${APP}"]`).click();
        await sleep(2000);
        await leaveSettings(b.page);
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
    console.log("PASS");
} finally {
    await browser.close();
}
