// A GRANT HOLDS ONLY FOR AN APP THAT IS IN THE ACCOUNT'S DOCK NOW (desk.ts `grantsOf`, main.ts `grants()`), on a
// running chain. One account, Chat (an app every account has in its dock from the start):
//
//   1. the person gives Chat the camera and microphone and lets it ring (the dock's Settings);
//   2. IN THE DOCK, WITH THE GRANT: on four devices that have never read the account's settings, Chat's FIRST frame
//      may ask for the microphone, 4 of 4 (no frame is made before the dock's list and the settings are known);
//   3. THE PERSON TAKES CHAT OUT OF THE DOCK (the App Store): the dock says what that withdrew, and writes the
//      settings without Chat's entries (a second transaction, only because Chat had something); opened by its
//      address, Chat's frame may NOT ask for the microphone, may not ring and is not reached while closed, on the
//      device that saw it go and on one that still had the old list;
//   4. PUT BACK, Chat starts with NO grants: on the device that took it out, on a FRESH device that never saw it
//      gone, and on the one with the old list;
//   5. a grant given again holds, and the settings hold only that.
//
//   CHAT_LIB=<…/notes/e2e/chat-lib.mjs> node packages/user/Home/ui/e2e/grants.mjs [out-dir]
const libPath = process.env.CHAT_LIB;
if (!libPath) throw new Error("CHAT_LIB: the path of the scratch chain's e2e library (chat-lib.mjs)");
const { launch, newDevice, signUp, signIn, openApp, appFrame, originOf, testName, sleep, until } = await import(libPath);
const { mkdirSync } = await import("node:fs");
const out = process.argv[2];
if (out) mkdirSync(out, { recursive: true });

const APP = "chat";
const STORE = "appstore";
const ok = (what, more = "") => console.log(`ok   ${what}${more ? `  (${more})` : ""}`);
const must = (cond, what, more = "") => {
    if (!cond) {
        console.log(`FAIL ${what}  ${more}`);
        process.exit(1);
    }
    ok(what, more);
};
const home = (d) => d.page.evaluate(() => ({ account: window.__home?.account ?? null, store: window.__home?.store, frames: window.__home?.frames, settings: window.__home?.settings, reach: window.__home?.peer?.reach }));
/** The dock opened at the app's address; its frame, once its document is there; and what that frame may ask for. */
const byAddress = async (d) => {
    await d.page.goto("about:blank");
    await d.page.goto(`${originOf("home")}/@${APP}`, { waitUntil: "commit" });
    await d.page.waitForFunction((app) => window.__home?.frames?.includes(app), APP, { polling: 5, timeout: 60000 });
    return until("the frame's document", async () => {
        const f = appFrame(d, APP);
        return f && !f.isDetached() && (await f.evaluate(() => document.readyState).catch(() => "")) ? f : undefined;
    }, 60000, 50);
};
/**
 * AN APP THAT IS NOT IN THE DOCK IS NOT FRAMED AT ALL (since head's rule: only an installed app is framed, and no app
 * from this device's copy of the list). The dock opened at its address: once the store has answered, no frame of it.
 * Also whether one was there at any moment on the way (polled).
 */
const noFrame = async (d) => {
    await d.page.goto("about:blank");
    await d.page.goto(`${originOf("home")}/@${APP}`, { waitUntil: "commit" });
    let seen = false;
    const end = Date.now() + 30000;
    for (;;) {
        if (appFrame(d, APP)) seen = true;
        if ((await home(d)).store?.read === true) break;
        if (Date.now() > end) throw new Error("the store did not answer");
        await sleep(20);
    }
    for (let i = 0; i < 60; i++) {
        if (appFrame(d, APP)) seen = true;
        await sleep(20);
    }
    return { seen, frames: (await home(d)).frames ?? [] };
};
const mic = (frame) => frame.evaluate(() => document.featurePolicy?.allowsFeature("microphone"));
/** The same, once the store has answered this page (a frame made from the device's old list is made again by then). */
const settledMic = async (d) => {
    await byAddress(d);
    await until("the store's answer", async () => (await home(d)).store?.read === true, 30000, 100);
    await sleep(800);
    const f = await until("the frame", async () => { const f = appFrame(d, APP); return f && !f.isDetached() && (await f.evaluate(() => document.readyState).catch(() => "")) ? f : undefined; }, 30000, 50);
    return { frame: f, mic: await mic(f) };
};
const openSettings = async (d) => {
    if (!(await d.page.$("#panel-me.open"))) await d.page.click("#me");
    await d.page.waitForSelector("#panel-me.open");
    if (!(await d.page.$("#me-connections"))) await d.page.evaluate(() => document.querySelector('#panel-me [data-do="me-settings"]').click());
    await d.page.waitForSelector("#me-connections");
};
const row = (d, what) => d.page.locator(`#panel-me [data-do="${what}"][data-app="${APP}"]`);
const rowsSay = async (d) => {
    const said = {};
    for (const what of ["reach", "ring", "media"]) said[what] = (await row(d, what).count()) ? await row(d, what).getAttribute("aria-checked") : null;
    return said;
};
/** The App Store's own page changes the account's dock (its plugin's `add` / `remove`: the store's own view only). */
const inStore = async (d, method) => {
    const f = await openApp(d, STORE);
    const done = await f.evaluate(async ([method, app]) => {
        try {
            return { said: await (await import("/common/common-lib.js")).clientPlugin().call(method, { account: app }) };
        } catch (e) {
            return { problem: String(e && e.message) };
        }
    }, [method, APP]);
    must(!done.problem, `the App Store ${method === "remove" ? "takes" : "puts"} ${APP} ${method === "remove" ? "out of" : "back into"} the account's dock`, JSON.stringify(done));
    await sleep(2500);
};
const pushes = (d) => d.pushed?.length ?? 0;

const browser = await launch({ fakeMedia: true });
try {
    const a = await newDevice(browser, { label: "A" });
    // (Every transaction this device pushes, counted.)
    a.pushed = [];
    a.context.on("request", (r) => {
        if (r.method() === "POST" && /push_transaction|\/push/.test(new URL(r.url()).pathname)) a.pushed.push(r.url());
    });
    const name = testName("grants");
    await signUp(a, name);
    await openApp(a, APP);
    await sleep(2500);

    // ---- 1. The person's grants.
    await openSettings(a);
    await until("Chat's rows", () => row(a, "media").isVisible(), 20000);
    await row(a, "media").click();
    await row(a, "ring").click();
    must(JSON.stringify(await rowsSay(a)) === '{"reach":"true","ring":"true","media":"true"}', `${name} gives ${APP} the camera and microphone and lets it ring (and with that reach her while closed)`, JSON.stringify(await rowsSay(a)));
    await a.page.keyboard.press("Escape");
    await until("the settings in her files", async () => (await home(a)).settings?.synced === true, 30000, 300);

    // ---- 2. In the dock, with the grant: the first frame of a device that never read the settings may ask, 4 of 4.
    let allowed = 0;
    let stale;
    for (let i = 0; i < 4; i++) {
        const d = await newDevice(browser, { label: `cold${i}` });
        await signIn(d, name);
        const f = await byAddress(d);
        if (await mic(f)) allowed++;
        if (i === 0) stale = d;
        else await d.context.close();
    }
    must(allowed === 4, `IN THE DOCK WITH THE GRANT: ${APP}'s first frame may ask for the microphone on a device that had never read the settings`, `${allowed} of 4`);
    // (One of them stays as it is: it has the dock's list WITH Chat on the device, and is looked at again below.)
    await stale.page.goto("about:blank");

    // ---- 3. Taken out of the dock.
    const before = pushes(a);
    await inStore(a, "remove");
    // THE DOCK SAYS, in its own bar, what the removal withdrew: only what the app had.
    const bar = a.page.locator("#ring");
    await until("the dock's words", () => bar.isVisible(), 10000, 100);
    const words = (await bar.innerText()).replace(/\s+/g, " ").trim();
    must(words.startsWith(`Removing @${APP} also withdrew what you allowed it: ringing you, reaching you while it is closed, the camera and microphone.`), "THE WORDS SHOWN at the removal", words);
    if (out) await a.page.screenshot({ path: `${out}/removal-words.png` });
    await until("the settings in her files", async () => (await home(a)).settings?.synced === true, 30000, 300);
    await sleep(1500);
    const written = pushes(a);
    await bar.locator('[data-do="ring-ok"]').click();
    must(!(await bar.isVisible()), "OK: the bar goes");
    const gone = await noFrame(a);
    const said = await home(a);
    must(!said.store.apps.includes(APP), `${APP} is no longer in ${name}'s dock`, said.store.apps.join(" "));
    must(!gone.seen && !gone.frames.includes(APP), `TAKEN OUT OF THE DOCK: opened by its address, ${APP} is not framed at all (so it has no microphone and cannot ring)`, `a frame was seen: ${gone.seen}; frames: ${gone.frames.join(" ")}`);
    must(!(said.reach ?? []).includes(APP), "and is not reached while closed", JSON.stringify(said.reach));
    must(!(APP in (said.settings.values.media ?? {})) && !(APP in (said.settings.values.ring ?? {})) && !(APP in (said.settings.values.reach ?? {})) && said.settings.synced === true, "THE SETTINGS FILE NO LONGER HOLDS ITS ENTRIES: the removal withdrew them, written to her files", JSON.stringify({ media: said.settings.values.media, ring: said.settings.values.ring, reach: said.settings.values.reach, synced: said.settings.synced }));
    must(written - before === 2, "two transactions in all: the App Store's removal, and the settings without the app's entries", `${written - before} pushed`);
    // (The device that still has the old list on it: the dock waits for the store's answer before it frames.)
    const late = await noFrame(stale);
    must(!late.seen && !late.frames.includes(APP), "a device that still had the old list: no frame of it is made there either, at any moment", `a frame was seen: ${late.seen}; frames: ${late.frames.join(" ")}`);
    if (out) await a.page.screenshot({ path: `${out}/removed-by-address.png` });

    // ---- 4. Put back.
    await inStore(a, "add");
    const back = await settledMic(a);
    must((await home(a)).store.apps.includes(APP), `${APP} is in the dock again`);
    must(back.mic === false, `PUT BACK, ${APP} STARTS WITH NO GRANTS on the device that saw it taken out: its frame may not ask for the microphone`, `microphone allowed: ${back.mic}`);
    must((await back.frame.evaluate(async () => (await import("/common/common-lib.js")).dock.ring.allowed())) === false && !((await home(a)).reach ?? []).includes(APP), "it may not ring and is not reached while closed");
    await openSettings(a);
    const rows = await rowsSay(a);
    must(Object.values(rows).every((v) => v === null || v === "false"), "its rows in Settings are off (or not there)", JSON.stringify(rows));
    if (out) await a.page.screenshot({ path: `${out}/put-back-settings.png` });
    await a.page.keyboard.press("Escape");
    // A FRESH DEVICE, which never saw the app gone and has no memory of anything: it reads a file without the
    // entries, so the app that was put back has nothing there either.
    const fresh = await newDevice(browser, { label: "fresh" });
    await signIn(fresh, name);
    const never = await settledMic(fresh);
    must(never.mic === false, `A FRESH DEVICE, ${APP} put back: its frame may NOT ask for the microphone`, `microphone allowed: ${never.mic}`);
    must((await never.frame.evaluate(async () => (await import("/common/common-lib.js")).dock.ring.allowed())) === false && !((await home(fresh)).reach ?? []).includes(APP), "and there it may not ring and is not reached while closed");
    await fresh.context.close();
    const elsewhere = await settledMic(stale);
    must(elsewhere.mic === false, "nor on the device that had the old list", `microphone allowed: ${elsewhere.mic}`);

    // ---- 5. The person's next change drops the entries; a grant given again holds.
    await openSettings(a);
    await until("Chat's row", () => row(a, "media").isVisible(), 20000);
    const fuel0 = await a.page.evaluate(() => window.__home.fuelNow()).catch(() => null);
    await row(a, "media").click();
    must(JSON.stringify(await rowsSay(a)) === '{"reach":"false","ring":"false","media":"true"}', "she gives the camera and microphone again: that one is on, the others stay off", JSON.stringify(await rowsSay(a)));
    const values = (await home(a)).settings.values;
    must(values.media?.[APP] === true && !values.ring?.[APP] && !values.reach?.[APP], "the settings now hold only what she just gave", JSON.stringify({ media: values.media, ring: values.ring, reach: values.reach }));
    await a.page.keyboard.press("Escape");
    await until("the settings in her files", async () => (await home(a)).settings?.synced === true, 30000, 300);
    await sleep(2000);
    const fuel1 = await a.page.evaluate(() => window.__home.fuelNow()).catch(() => null);
    console.log(`note what one write of the settings costs (the same write the removal makes): fuel before ${JSON.stringify(fuel0)}, after ${JSON.stringify(fuel1)}`);
    const again = await settledMic(a);
    must(again.mic === true && (await again.frame.evaluate(async () => (await import("/common/common-lib.js")).dock.ring.allowed())) === false, `${APP}'s next frame may ask for the microphone, and it still may not ring`, `microphone allowed: ${again.mic}`);
    console.log("PASS");
} finally {
    await browser.close();
}
