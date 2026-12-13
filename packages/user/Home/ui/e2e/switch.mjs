// ON AN ACCOUNT CHANGE EVERY APP FRAME IS MADE AGAIN FOR THE NEW ACCOUNT, NONE IS KEPT, on a running chain.
// One browser, two tabs. The first tab's dock is open as one account with two apps framed (Chat in front, the wallet
// behind it); the second tab signs out, then signs in as ANOTHER account. The first tab is never loaded again: its
// dock follows (the sign-out at once; the sign-in when the tab is shown again), and at each step
//   - no app's frame element that was in its document before the change is in it after (each was marked; the
//     dock's own two frames, its opener page and the supervisor's, are no app's and stay);
//   - signed out: no app frame at all;
//   - as the other account: the app that was in front is framed anew, and its page says the new account.
//
//   CHAT_LIB=<…/notes/e2e/chat-lib.mjs> node packages/user/Home/ui/e2e/switch.mjs
const libPath = process.env.CHAT_LIB;
if (!libPath) throw new Error("CHAT_LIB: the path of the scratch chain's e2e library (chat-lib.mjs)");
const { launch, newDevice, signUp, signIn, openApp, appFrame, originOf, testName, sleep, until } = await import(libPath);

const APP = "chat";
const BEHIND = "tokens";
const ok = (what, more = "") => console.log(`ok   ${what}${more ? `  (${more})` : ""}`);
const must = (cond, what, more = "") => {
    if (!cond) {
        console.log(`FAIL ${what}  ${more}`);
        process.exit(1);
    }
    ok(what, more);
};
/** What the first tab's dock has: its account, the apps framed, how many frame elements, how many of them marked. */
const dock = (page) =>
    page.evaluate(() => {
        const all = [...document.querySelectorAll("iframe")];
        return { account: window.__home?.account ?? null, frames: window.__home?.frames ?? [], elements: all.length, marked: all.filter((f) => f.__markedAs !== undefined).length, kept: all.filter((f) => f.__markedAs !== undefined).map((f) => `${f.__markedAs}:${f.src}`) };
    });
const markAll = (page, as) =>
    page.evaluate((as) => {
        // (An app's frame: not the dock's own two, which are no app's and stay: its opener page, on its own host, and
        // the supervisor's one frame, through which every account's questions go.)
        const own = (f) => f.src.startsWith(`${location.origin}/`) || new URL(f.src).pathname === "/host.html";
        for (const f of document.querySelectorAll("iframe")) if (!own(f)) f.__markedAs = as;
        window.__notLoadedAgain = true;
    }, as);
/** Who the app's own page, in its frame, says is signed in (the library every app asks). */
const pageSays = (frame) => frame.evaluate(async () => (await import("/common/common-lib.js")).account.refresh());

const browser = await launch();
try {
    // (The other account, made on a device of its own, which is then put away.)
    const other = await newDevice(browser, { label: "other" });
    const second = testName("switchb");
    await signUp(other, second);
    await other.close();

    const a = await newDevice(browser, { label: "A" });
    const first = testName("switcha");
    await signUp(a, first);
    await openApp(a, BEHIND);
    // (The second app opened as a person does, from the dock's list, in the same document: the first stays, behind.)
    if (!(await a.page.$("#panel-net.open"))) await a.page.click("#net");
    await a.page.waitForSelector(`#panel-net.open [data-open="${APP}"]`, { timeout: 30000 });
    await a.page.evaluate((app) => document.querySelector(`#panel-net.open [data-open="${app}"]`).click(), APP);
    await until(`${APP}'s frame`, async () => appFrame(a, APP), 60000);
    await sleep(3000);
    let now = await dock(a.page);
    must(now.account === first && now.frames.includes(APP) && now.frames.includes(BEHIND), `${first}'s dock has ${APP} in front and ${BEHIND} behind it, both framed`, JSON.stringify(now.frames));
    must((await pageSays(appFrame(a, APP))) === first, `${APP}'s page says it is ${first}`);
    await markAll(a.page, first);
    const marked = (await dock(a.page)).marked;
    must(marked >= 2, "every app's frame element in the dock's document is marked", `${marked} of them`);

    // ---- The second tab of the same browser signs out.
    const tab = await a.context.newPage();
    const cdp = await a.context.newCDPSession(tab);
    await cdp.send("WebAuthn.enable");
    const { authenticatorId } = await cdp.send("WebAuthn.addVirtualAuthenticator", { options: { protocol: "ctap2", ctap2Version: "ctap2_1", transport: "internal", hasResidentKey: true, hasUserVerification: true, isUserVerified: true, hasPrf: false, hasLargeBlob: true, automaticPresenceSimulation: true } });
    const b = { ...a, label: "A, second tab", page: tab, cdp, authenticatorId, log: [] };
    await tab.goto(`${originOf("home")}/`);
    await tab.waitForFunction((who) => window.__home?.account === who, first, { timeout: 60000 });
    await tab.click("#me");
    await sleep(400);
    await tab.locator('#panel-me [data-do="sign-out"]:visible').first().click({ timeout: 60000 });
    await until("the first tab to follow the sign-out", async () => (await dock(a.page)).account !== first, 60000);
    await sleep(1500);
    now = await dock(a.page);
    must(now.account === null, "SIGNED OUT IN THE OTHER TAB: the first tab's dock follows, as nobody", JSON.stringify(now.account));
    must(now.marked === 0, "no app's frame element that was there before is in its document", `${now.elements} frame element(s), ${now.marked} of the marked: ${now.kept.join(" ")}`);
    must(now.frames.length === 0 && !appFrame(a, APP) && !appFrame(a, BEHIND), "and no app is framed for nobody", JSON.stringify(now.frames));
    await markAll(a.page, "nobody");

    // ---- The second tab signs in as the other account.
    // (This browser knows the first account: the sign-in page offers it; the person presses "Log in to another account".)
    let pressed = false;
    const another = (async () => {
        while (!pressed) {
            const press = tab.locator("button:visible, a:visible", { hasText: "Log in to another account" });
            if (await press.first().isVisible().catch(() => false)) pressed = await press.first().click().then(() => true, () => false);
            else await sleep(300);
        }
    })();
    await signIn(b, second).finally(() => { pressed = true; });
    await another;
    // A dock that shows nobody is told of nothing by the supervisor's frame; it asks the node again WHEN THE PERSON
    // COMES BACK TO ITS TAB (the account library: shown again, and not asked in the last 30 s). A headless browser
    // shows every tab all the time, so the walk says "shown again" to the first tab's document as the browser would.
    await until(
        "the first tab, shown again, to follow the sign-in",
        async () => {
            await a.page.evaluate(() => document.dispatchEvent(new Event("visibilitychange")));
            await sleep(1500);
            return (await dock(a.page)).account === second;
        },
        75000,
        3000,
    ).catch(async (e) => {
        console.log(`FAIL the first tab never followed the sign-in  ${JSON.stringify(await dock(a.page))}; its console: ${a.log.slice(-6).join(" | ")}`);
        throw e;
    });
    await sleep(3000);
    now = await dock(a.page);
    must(now.account === second, `SIGNED IN AS ${second} IN THE OTHER TAB: the first tab's dock follows when it is shown again`, JSON.stringify(now.account));
    must(now.marked === 0, "no app's frame element that was there before is in its document", `${now.elements} frame element(s), ${now.marked} of the marked: ${now.kept.join(" ")}`);
    must((await a.page.evaluate(() => window.__notLoadedAgain === true)) === true, "(the first tab was not loaded again: it is the same document)");
    // (Where the first tab's address still is: the app that was in front.)
    const frame = await until(`${APP}'s frame, made anew`, async () => appFrame(a, APP), 60000);
    const says = await until(`${APP}'s page to say who it is`, async () => (await pageSays(frame).catch(() => undefined)) ?? undefined, 60000);
    must(says === second, `${APP} is framed anew and its page says it is ${second}, not ${first}`, `it says ${says}`);
    now = await dock(a.page);
    must(!now.frames.includes(BEHIND) || (await pageSays(appFrame(a, BEHIND))) === second, `${BEHIND}, which was behind, is not kept as ${first}: ${now.frames.includes(BEHIND) ? `framed anew as ${second}` : "not framed until it is opened"}`);
    console.log("PASS");
} finally {
    await browser.close();
}
