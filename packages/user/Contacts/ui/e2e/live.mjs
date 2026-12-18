// THE CONTACTS PAGE ON LIVE QUERIES (gofractally/psibase#2583), in a real browser on a running chain. What is
// asserted is WHAT THE PAGE SHOWS and WHAT IT ASKS OF ITS CLIENT PLUGIN:
//
//   a person's Contacts, in Home's frame: the empty list, then a contact added; its views are live queries, and
//     it reads nothing with a call
//   the same person adds a contact IN ANOTHER TAB (the list is on the device, and the plugin is one for the
//     person's tabs): the open page shows the row and counts it with nothing pressed and no load; removed there,
//     it is gone here
//   the same person's Contacts at its own address: the same list; there, the client plugin's file refused by the
//     node: the page says why and offers "Try again", and one press shows the list once the node gives the file
//   over the whole run: zero reads by a call
//
//   node live.mjs <port>
//   env: PSIBASE_HOST, PSIBASE_CA, NODE_EXTRA_CA_CERTS, SHOTS,
//        VIEW (<width>x<height>, e.g. 1280x800 or 390x844: every window of the walk),
//        FIRST, SECOND (two accounts of the network to keep as contacts; default prod and tokens)
//
// Beside it: packages/user/Home/ui/e2e/lib.mjs, and playwright-core. Every step prints "ok" or "FAIL"; the first
// failure ends the run.
//
// EACH STEP AND THE FAULT IT IS THERE FOR (each was planted and seen to fail its step: the page of before this
// change is the first two):
//   the page reading with calls (`plugin.call("status")`, `("contacts")`)               -> "its views are live queries"
//   a change of the list not said to the open queries (lib.rs `emit` without `live::changed`) -> "adds a contact in another tab"
//   the page waiting for the plugin to say who is signed in before it asks anything     -> "the plugin's file refused"
import { HOME, T, carryOn, check, done, frameOf, originOf, person, rand, root, shots, signUpAtWww, step } from "./lib.mjs";

const alice = `lc${rand()}`;
const FIRST = process.env.FIRST ?? "prod";
const SECOND = process.env.SECOND ?? "tokens";
const CONTACTS = originOf("contacts");
const sized = /^(\d+)x(\d+)$/.exec(process.env.VIEW ?? "");
const viewport = sized ? { width: Number(sized[1]), height: Number(sized[2]) } : { width: 1280, height: 800 };
const size = `${viewport.width}x${viewport.height}`;

/** The page's commands: the only calls it makes. Everything it shows is a live query's answer. */
const INTENTS = new Set(["add", "edit", "remove", "export_list", "import_list", "show_profiles", "revoke"]);
/**
 * WHAT THE CONTACTS PAGE ASKS OF ITS CLIENT PLUGIN, as the dock is sent it (the page in Home's frame posts to Home):
 * each request says the page's origin; the dock's own requests are another origin's.
 */
const record = async (p) => {
    p.asked = [];
    await p.context.exposeBinding("__e2eNote", (_source, note) => void (note?.asked && p.asked.push(note)));
    await p.context.addInitScript(() => {
        window.addEventListener("message", (e) => {
            if (e.data?.type !== "CLIENT_PLUGIN_REQUEST" || typeof e.data.action !== "string") return;
            window.__e2eNote?.({ asked: e.data.action, method: typeof e.data.method === "string" ? e.data.method : "", from: e.origin });
        });
        // For the step that says so: the host in the frame itself, as in a browser with no SharedWorker, so that
        // what the host asks of the node is this page's own request, which the walk can answer in its place.
        try {
            if (window.top !== window && window.location.pathname === "/host.html" && window.location.hostname.startsWith("supervisor.") && window.localStorage.getItem("__e2e-host-frame") === "in-frame")
                window.history.replaceState(null, "", "/host.html?host=frame");
        } catch {
            // No storage here: the frame is left as it is.
        }
    });
};
const askedOf = (p) => {
    const mine = p.asked.filter((x) => x.from === CONTACTS);
    const calls = mine.filter((x) => x.asked === "call");
    return { live: mine.filter((x) => x.asked === "live").length, calls: calls.map((x) => x.method), reads: calls.map((x) => x.method).filter((m) => !INTENTS.has(m)) };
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
/** The Contacts frame in Home's page `page`, once it shows the list or the empty list. */
const contactsIn = (page) =>
    until("the Contacts page in Home's frame", async () => {
        const frame = frameOf(page, "contacts");
        return frame && (await frame.locator('[data-testid="no-contacts"], [data-testid="contacts"], [data-testid="unread"]').count()) > 0 && frame;
    });
const rowsOf = (frame) => frame.locator('[data-testid="contact-row"]').evaluateAll((rows) => rows.map((row) => row.dataset.account));
/** "Add a contact" in `frame`: the account typed, and added. */
const add = async (frame, account) => {
    await frame.locator('[data-testid="add"]').first().click();
    await frame.locator("#contact-who").fill(account);
    await frame.locator('[data-testid="add-form"] button[type="submit"]').click();
    await until(`${account} in that tab's list`, async () => (await rowsOf(frame)).includes(account));
    await until("the form closed", async () => (await frame.locator('[data-testid="add-form"]').count()) === 0);
};

const a = await person(viewport);
await record(a);

await step(a, `${alice} makes an account at the network's landing page`, async () => {
    await signUpAtWww(a, alice);
});

let page;
const loads = { n: 0 };
await step(a, `opens Contacts in Home (${size}): no contacts yet`, async () => {
    await a.page.goto(`${HOME}/@contacts/`);
    await carryOn(a, alice, async () => new URL(a.page.url()).host === `home.${root}` && (await a.page.evaluate(() => window.__home?.account)) === alice, 90000);
    page = await contactsIn(a.page);
    await page.waitForSelector('[data-testid="no-contacts"]', { timeout: T });
    a.page.on("framenavigated", (frame) => {
        if (frame.parentFrame() === a.page.mainFrame() && frame.url().startsWith(CONTACTS)) loads.n++;
    });
    await a.page.screenshot({ path: `${shots}/live-1-empty-${size}.png` });
    return words(page.locator('[data-testid="no-contacts"]')).then((said) => said.slice(0, 80));
});

await step(a, `adds ${FIRST}: the list shows it and counts 1; Profiles asks whether Contacts may read people's profiles, and is told no (the list keeps account names)`, async () => {
    await add(page, FIRST);
    check((await words(page.locator('[data-testid="count"]'))).startsWith("1 contact"), `the count: ${await words(page.locator('[data-testid="count"]'))}`);
    // PROFILES' QUESTION, put over the page by the dock once the list has somebody in it (the page asks once, so
    // that it can come up: app.tsx). Answered no here: a no is kept by Profiles and is not asked again, in any tab.
    const asking = await until("Profiles' question over the page", async () => a.page.frames().find((f) => f.parentFrame() === a.page.mainFrame() && new URL(f.url() || "about:blank").host === `profiles.${root}` && f.url().includes("approve")), 30000).catch(() => undefined);
    if (!asking) return "Profiles did not ask";
    // (Pressed until the answer is taken: the question's page may be drawn before it listens.)
    await until("the question answered", async () => {
        if (asking.isDetached()) return true;
        const no = asking.getByRole("button", { name: "Don't allow" });
        if (!(await no.isVisible().catch(() => false))) return true;
        await no.click({ timeout: 2000 }).catch(() => undefined);
        await new Promise((r) => setTimeout(r, 1000));
        return asking.isDetached() || !(await no.isVisible().catch(() => false));
    });
    await until("the line under the list", async () => (await words(page.locator('[data-testid="profiles-line"]'))).includes("Profiles has not let Contacts read"));
    return "Profiles asked, and was told no";
});

await step(a, "its views are live queries: the page opened them, and read nothing with a call", async () => {
    const { live, reads, calls } = askedOf(a);
    check(live >= 2, `the page opened ${live} live queries (the status and the list are two)`);
    check(reads.length === 0, `the page read with a call: ${[...new Set(reads)].join(", ")}`);
    return `${live} live queries; calls: ${calls.join(", ")}; 0 reads by a call`;
});

// ANOTHER TAB of the same browser, signed in as the same person: Home there, with Contacts.
const other = await a.context.newPage();
let otherPage;
await step(a, `adds ${SECOND} IN ANOTHER TAB: this page, open all the while, shows the row and counts 2 with nothing pressed and no load`, async () => {
    await other.goto(`${HOME}/@contacts/`);
    otherPage = await contactsIn(other);
    await until("the other tab's list", async () => (await rowsOf(otherPage)).includes(FIRST));
    const loaded = loads.n;
    await add(otherPage, SECOND);
    // The first tab: nothing is pressed there.
    await until(`${SECOND} in the open page`, async () => (await rowsOf(page)).includes(SECOND));
    check((await words(page.locator('[data-testid="count"]'))).startsWith("2 contacts"), `the count: ${await words(page.locator('[data-testid="count"]'))}`);
    check(loads.n === loaded, "the page was loaded again");
    await a.page.screenshot({ path: `${shots}/live-2-added-elsewhere-${size}.png` });
    return (await rowsOf(page)).join(", ");
});

await step(a, `removed in the other tab: ${SECOND} is gone from this page, with nothing pressed`, async () => {
    const loaded = loads.n;
    await otherPage.locator(`[data-testid="contact-row"][data-account="${SECOND}"]`).click();
    await otherPage.locator('[data-testid="change-form"]').waitFor({ timeout: T });
    await otherPage.getByRole("button", { name: "Remove", exact: true }).click();
    await otherPage.locator('[data-testid="remove-confirm"]').getByRole("button", { name: /Remove/ }).click();
    await until(`${SECOND} gone from the open page`, async () => !(await rowsOf(page)).includes(SECOND));
    check((await words(page.locator('[data-testid="count"]'))).startsWith("1 contact"), `the count: ${await words(page.locator('[data-testid="count"]'))}`);
    check(loads.n === loaded, "the page was loaded again");
});
await other.close();

// AT CONTACTS' OWN ADDRESS (a page of its own, with its own frame of the supervisor's host): the same person, and the
// same list, which is the device's. There the walk can stand in for the node when the host asks for the plugin's file.
const own = { n: 0 };
const hostFrame = () => a.page.frames().find((f) => f.parentFrame() === a.page.mainFrame() && f.url().startsWith(`${originOf("supervisor")}/host.html`));
const rowsHere = () => a.page.locator('[data-testid="contact-row"]').evaluateAll((rows) => rows.map((row) => row.dataset.account));
await step(a, `Contacts at its own address, as ${alice}: the same list (it is this device's)`, async () => {
    await a.page.goto(`${CONTACTS}/`);
    await carryOn(a, alice, async () => new URL(a.page.url()).host === `contacts.${root}` && ((await a.page.locator('[data-testid="whoami"]').innerText().catch(() => "")) ?? "").trim() === alice, 90000);
    await until("the list", async () => (await rowsHere()).includes(FIRST));
    a.page.on("framenavigated", (frame) => void (frame === a.page.mainFrame() && own.n++));
    return (await rowsHere()).join(", ");
});

await step(a, "the client plugin cannot be had (the node does not give its file): the page says why and offers Try again; once the node gives the file, one press shows the list", async () => {
    let refuse = true;
    const asked = [];
    const answer = async (route) => {
        asked.push(refuse ? 503 : 200);
        return refuse ? route.fulfill({ status: 503, contentType: "text/plain", body: "not now" }) : route.continue();
    };
    const file = `${CONTACTS}/client/client-plugin.wasm`;
    await a.context.route(file, answer);
    const frame = hostFrame();
    check(frame, "the page has no host frame of the supervisor's");
    await frame.evaluate(() => window.localStorage.setItem("__e2e-host-frame", "in-frame"));
    try {
        await a.page.reload();
        const failed = a.page.locator('[data-testid="unread"]');
        await failed.waitFor({ timeout: T });
        check(asked.length > 0, "the plugin's file was not asked for where the walk could answer");
        const said = await words(failed);
        check(said.includes("Your contacts could not be read:") && /client plugin|503|could not|did not give/.test(said), `the page does not say why: ${said}`);
        check((await rowsHere()).length === 0, "rows are shown beside the failure");
        await a.page.screenshot({ path: `${shots}/live-3-plugin-refused-${size}.png` });
        const loaded = own.n;
        refuse = false;
        await failed.getByRole("button", { name: "Try again" }).click();
        await until("the list after one press", async () => (await rowsHere()).includes(FIRST));
        check((await failed.count()) === 0, "the failure is still shown");
        check(own.n === loaded, "the page was loaded again");
        return `"${said.slice(0, 140)}"; then the list, after one press (the file was asked for ${asked.length} time(s))`;
    } finally {
        await a.context.unroute(file, answer).catch(() => undefined);
        await hostFrame()?.evaluate(() => window.localStorage.removeItem("__e2e-host-frame")).catch(() => undefined);
    }
});

await step(a, "over the whole run the page read nothing with a call: what it showed, its own and what was done in the other tab, was a live query's answer", async () => {
    const { live, calls, reads } = askedOf(a);
    check(live > 0, "the page opened no live query");
    check(reads.length === 0, `the page read with a call ${reads.length} time(s): ${[...new Set(reads)].join(", ")}`);
    return `${live} live queries, ${calls.length} calls (all of them commands: ${[...new Set(calls)].join(", ")}), 0 reads by a call`;
});

await done();
