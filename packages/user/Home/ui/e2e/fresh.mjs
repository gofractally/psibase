// THE DOCK FRAMES AT ONCE FROM WHAT THE DEVICE REMEMBERS ONLY WHEN THE CHAIN SAYS IT STILL HOLDS (src/fresh.ts), on a
// running chain. One account on two devices, Chat (in every dock from the start), the camera and microphone given.
//
//   1. BOTH FACTS HOLD: opened by its address, Chat's frame is made BEFORE the store has answered and before the
//      settings file was read, with exactly what the remembered settings allow it (the microphone);
//   2. NO STAMP (the node as it is today, which has no such query): the frame waits for the store, as before;
//   3. A NODE THAT IS BEHIND what this device has seen: not believed, the frame waits;
//   3b. THE NODE REFUSES THE QUESTION (401): the frame waits; asked once, and the dock says and shows nothing;
//   4. A GRANT WITHDRAWN ON THE OTHER DEVICE: the settings file is another one, so the frame waits for its reading
//      and may NOT ask for the microphone, though this device's copy still said it may; the time after, the device
//      remembers the new file and frames at once, without the microphone;
//   5. THE APP REMOVED ON THE OTHER DEVICE: the stamp is later than what this device remembers, the dock waits for
//      the store, and no frame of the app is made at any moment;
//   6. A CHANGE MADE ON THIS DEVICE forgets the file it remembered: the next opening reads the file, the one after
//      frames at once again.
//
// THE STORE'S STAMP QUERY IS NOT ON THIS CHAIN YET (fresh.ts `askListStamp`). This walk answers that one request itself,
// as the query will: the block of the account's last change to its dock (kept here: set to the chain's head each
// time this walk changes the dock; 1 before any change, "long ago"), with the node's block. Everything else is the
// node's own answer, the settings file's handle among it.
//
// So that "before the store has answered" can be seen on one machine, the supervisor's frame (which the long way
// goes through) is held back by HOLD_MS on the device under test. Nothing else is slowed.
//
//   CHAT_LIB=<…/notes/e2e/chat-lib.mjs> node packages/user/Home/ui/e2e/fresh.mjs
const libPath = process.env.CHAT_LIB;
if (!libPath) throw new Error("CHAT_LIB: the path of the scratch chain's e2e library (chat-lib.mjs)");
const { launch, newDevice, signUp, signIn, openApp, appFrame, originOf, testName, sleep, until, HOST } = await import(libPath);

const APP = "chat";
const STORE = "appstore";
const HOLD_MS = 1500;
const ok = (what, more = "") => console.log(`ok   ${what}${more ? `  (${more})` : ""}`);
const must = (cond, what, more = "") => {
    if (!cond) {
        console.log(`FAIL ${what}  ${more}`);
        process.exit(1);
    }
    ok(what, more);
};
const home = (d) => d.page.evaluate(() => ({ store: window.__home?.store, frames: window.__home?.frames, settings: window.__home?.settings, fresh: window.__home?.fresh, active: window.__home?.active }));
const headBlock = async () => Number((await fetch(`${originOf("home")}/common/rootdomain`, { redirect: "manual" })).headers.get("psibase-block"));

/**
 * What the stand-in for the store's stamp says: the account's last change, and how the node answers:
 * "true"; "behind" (a block before what the device has seen); "none" (the request goes to this chain's own store,
 * which has no such query yet and says so); "refuses" (401: a node that lets nobody through without a session it
 * knows). `asked`: how many times the dock asked.
 */
const stamp = { changed: 1, node: "true", asked: 0 };
const standIn = async (d) => {
    // (The dock asks the stamp only where it is told the request is answered: fresh.ts `LIST_STAMP_ASKED`.)
    await d.context.addInitScript(() => { window.__homeAsksListStamp = true; });
    // (The store's query, through the dock's own host; the dock's other questions to that address pass untouched.)
    await d.context.route((u) => u.hostname === `home.${HOST}` && u.pathname === `/proxy/${STORE}/graphql`, async (route) => {
        const request = route.request();
        if (request.method() !== "POST" || !(request.postData() ?? "").includes("myAppsStamp(")) return route.continue();
        stamp.asked++;
        if (stamp.node === "none") return route.continue();
        if (stamp.node === "refuses") return route.fulfill({ status: 401, headers: { "Content-Type": "text/plain" }, body: "Sign in." });
        const block = stamp.node === "behind" ? 1 : await headBlock();
        await route.fulfill({ status: 200, headers: { "Content-Type": "application/json", "Psibase-Block": String(block) }, body: JSON.stringify({ data: { myAppsStamp: stamp.changed } }) });
    });
};
/** The long way is held back on this device: the supervisor's frame comes HOLD_MS late. */
const holdLongWay = (d) =>
    d.context.route((u) => u.hostname === `supervisor.${HOST}` && u.pathname === "/host.html", async (route) => {
        await sleep(HOLD_MS);
        await route.continue();
    });

/**
 * The dock opened at the app's address. Polled from the navigation until well after the store has answered: whether a
 * frame of the app was there BEFORE the store's answer, whether one was there at all, what the first frame may ask
 * for, and what the dock says of the two facts.
 */
const open = async (d) => {
    await d.page.goto("about:blank");
    await d.page.goto(`${originOf("home")}/@${APP}`, { waitUntil: "commit" });
    let early = false;
    let seen = false;
    let mic;
    let answered = 0;
    const end = Date.now() + 40000;
    for (;;) {
        const f = appFrame(d, APP);
        const said = await home(d).catch(() => ({}));
        const read = said.store?.read === true;
        if (f) {
            seen = true;
            if (!read) early = true;
            if (mic === undefined) mic = await f.evaluate(() => document.featurePolicy?.allowsFeature("microphone")).catch(() => undefined);
        }
        if (read && !answered) answered = Date.now();
        if (answered && Date.now() - answered > 2500 && (mic !== undefined || !seen)) return { early, seen, mic, fresh: said.fresh, frames: said.frames ?? [], active: said.active };
        if (Date.now() > end) throw new Error(`the dock did not settle: ${JSON.stringify(said)}`);
        await sleep(10);
    }
};
const remembers = (d, what) => until(`${d.label} to remember ${what}`, async () => { const k = (await home(d)).fresh?.kept ?? {}; return what === "both" ? k.list && k.settings : k[what]; }, 30000, 200);
const openSettings = async (d) => {
    if (!(await d.page.$("#panel-me.open"))) await d.page.click("#me");
    await d.page.waitForSelector("#panel-me.open");
    if (!(await d.page.$("#me-connections"))) await d.page.evaluate(() => document.querySelector('#panel-me [data-do="me-settings"]').click());
    await d.page.waitForSelector("#me-connections");
};
const media = (d) => d.page.locator(`#panel-me [data-do="media"][data-app="${APP}"]`);
const setMedia = async (d, on) => {
    await openApp(d, APP);
    await sleep(1500);
    await openSettings(d);
    await until("Chat's row", () => media(d).isVisible(), 20000);
    if (((await media(d).getAttribute("aria-checked")) === "true") !== on) await media(d).click();
    await d.page.keyboard.press("Escape");
    await until("the settings in the account's files", async () => { const s = (await home(d)).settings; return s?.synced === true && s?.unwritten === false; }, 30000, 300);
    await sleep(1500);
};
const inStore = async (d, method) => {
    const f = await openApp(d, STORE);
    const done = await f.evaluate(async ([method, app]) => {
        try {
            return { said: await (await import("/common/common-lib.js")).clientPlugin().call(method, { account: app }) };
        } catch (e) {
            return { problem: String(e && e.message) };
        }
    }, [method, APP]);
    must(!done.problem, `on ${d.label}, the App Store ${method === "remove" ? "takes" : "puts"} ${APP} ${method === "remove" ? "out of" : "back into"} the account's dock`, JSON.stringify(done));
    await sleep(2500);
    // (What the store's stamp will say from now on: the block of this change.)
    stamp.changed = await headBlock();
};

const browser = await launch({ fakeMedia: true });
try {
    const a = await newDevice(browser, { label: "A" });
    const name = testName("fresh");
    await signUp(a, name);
    await openApp(a, APP);
    await sleep(2500);
    await setMedia(a, true);
    const b = await newDevice(browser, { label: "B" });
    await signIn(b, name);
    await openApp(b, APP);
    await standIn(a);
    await holdLongWay(a);
    // (Two openings the long way: the first reads the file this device just wrote, the second finds it unchanged.)
    await open(a);
    await open(a);
    await remembers(a, "both");
    const kept0 = (await home(a)).fresh.kept;
    must(kept0.settings.handle.length > 10 && kept0.list > 1, `${name}'s device A remembers the list's block and the settings file's handle`, JSON.stringify(kept0));

    // ---- 1. Both facts hold.
    let got = await open(a);
    must(got.fresh.list === true && got.fresh.settings === true, "BOTH FACTS HOLD: the dock says so", JSON.stringify({ list: got.fresh.list, settings: got.fresh.settings }));
    must(got.early === true, `${APP}'s frame was made BEFORE the store had answered (the long way held back ${HOLD_MS} ms)`);
    must(got.mic === true, "that first frame has exactly what the remembered settings allow: it may ask for the microphone", `microphone allowed: ${got.mic}`);

    // ---- 2. No stamp: the node as it is today.
    stamp.node = "none";
    got = await open(a);
    must(got.fresh.list === false && got.early === false && got.seen === true, "NO STAMP (today's node has no such query): the frame waits for the store's answer, and is made then", JSON.stringify({ list: got.fresh.list, early: got.early }));
    must(got.fresh.settings === true && got.mic === true, "the settings' fact stands on its own: it held, and the frame may ask for the microphone");

    // ---- 3. A node that is behind.
    stamp.node = "behind";
    got = await open(a);
    must(got.fresh.list === false && got.early === false && got.seen === true, "A NODE BEHIND what this device has seen is not believed: the frame waits for the store's answer", JSON.stringify({ list: got.fresh.list, early: got.early }));

    // ---- 3b. The node refuses the question (401).
    // (What the dock's page says and what its console holds after an opening where the stamp held: to compare.)
    const said = async (from) => ({ text: (await a.page.evaluate(() => document.body.innerText)).replace(/\s+/g, " ").replace(/[0-9][0-9.,]*/g, "#"), lines: [...new Set(a.log.slice(from).filter((l) => /^\[(console\.(error|warning)|pageerror)\]/.test(l)).map((l) => l.replace(/[0-9]+/g, "#")))] });
    stamp.node = "true";
    let from = a.log.length;
    await open(a);
    const usual = await said(from);
    stamp.node = "refuses";
    stamp.asked = 0;
    from = a.log.length;
    got = await open(a);
    const refused = await said(from);
    must(got.fresh.list === false && got.early === false && got.seen === true, "THE NODE REFUSES THE QUESTION (401, a node that lets nobody through without a session it knows): the long way, the frame is made by the store's answer", JSON.stringify({ list: got.fresh.list, early: got.early }));
    must(stamp.asked === 1, "asked once: no second try", `${stamp.asked} request(s)`);
    const browsers = (l) => /Failed to load resource: the server responded with a status of # \(Unauthorized\)/.test(l);
    const own = refused.lines.filter((l) => !browsers(l) && !usual.lines.includes(l));
    must(own.length === 0, "the dock writes nothing about it to the console", `new lines: ${JSON.stringify(own)}; the browser's own note of the refused request: ${refused.lines.filter(browsers).length} line(s)`);
    must(refused.text === usual.text, "and shows nothing about it: the dock's page reads as after any opening", refused.text === usual.text ? "" : `usual: ${usual.text.slice(0, 300)} | now: ${refused.text.slice(0, 300)}`);
    must(got.fresh.settings === true && got.mic === true, "(the settings' fact, asked beside it, held all the same)");
    stamp.node = "true";

    // ---- 4. A grant withdrawn on the other device.
    await setMedia(b, false);
    got = await open(a);
    must(got.fresh.settings === false, "A GRANT WITHDRAWN ON THE OTHER DEVICE: the settings file is another one, the copy is not vouched for", JSON.stringify(got.fresh.kept));
    must(got.mic === false, `the frame may NOT ask for the microphone, though this device's copy still said it may when the dock started`, `microphone allowed: ${got.mic}`);
    must(got.fresh.list === true, "(the list's fact held meanwhile: each stands on its own)");
    await remembers(a, "settings");
    await sleep(500);
    got = await open(a);
    must(got.fresh.settings === true && got.fresh.list === true && got.early === true && got.mic === false, "the time after: the device remembers the new file, frames at once, and without the microphone", JSON.stringify({ early: got.early, mic: got.mic }));

    // ---- 5. The app removed on the other device.
    await inStore(b, "remove");
    got = await open(a);
    must(got.fresh.list === false, "THE APP REMOVED ON THE OTHER DEVICE: the stamp is later than what this device remembers, the copy of the list is not vouched for", JSON.stringify({ stamp: stamp.changed, kept: got.fresh.kept.list }));
    must(got.seen === false && !got.frames.includes(APP), `no frame of ${APP} was made at any moment, though this device's copy of the list still had it`, `frames: ${got.frames.join(" ")}; in front: ${got.active}`);
    await inStore(b, "add");
    got = await open(a);
    must(got.fresh.list === false && got.early === false && got.seen === true, "put back on the other device: again a later stamp, so the long way once, and the frame is made by the store's answer");
    await remembers(a, "list");
    await sleep(500);
    got = await open(a);
    must(got.fresh.list === true && got.early === true, "the time after, the copy is vouched for again and the frame is made at once");

    // ---- 6. A change made on this device.
    await setMedia(a, true);
    const after = (await home(a)).fresh.kept;
    must(after.settings === undefined || after.settings.handle !== kept0.settings.handle, "A CHANGE MADE ON THIS DEVICE: the file it remembered is forgotten (or already the new one)", JSON.stringify(after));
    await open(a);
    await remembers(a, "settings");
    await sleep(500);
    got = await open(a);
    must(got.fresh.settings === true && got.early === true && got.mic === true, "after one reading of the file the device frames at once again, with the microphone it was just given", JSON.stringify({ early: got.early, mic: got.mic }));
    console.log("PASS");
} finally {
    await browser.close();
}
