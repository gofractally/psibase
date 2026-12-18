// app-keys.mjs: an account's keys are published with what the person is already doing, end to end, on a test
// chain (sign-up open; KeyRoots and KeyNotes installed, notes-x and notes-y listed in the store and among every account's apps: appstore.setPreAdded).
// Headless Chromium, a virtual passkey device a context (walk-lib.mjs).
//   PSIBASE_HOST=<the network's name> PSIBASE_PORT=<its TLS port> CHROME=<a Chromium that trusts the chain> NODE_EXTRA_CA_CERTS=<its CA>
//   PLAYWRIGHT_CORE=<a directory with node_modules/playwright-core> node app-keys.mjs   (the chain: https on loopback only; walk-lib.mjs)
// Two NEW accounts. What is shown:
//   1. a new account has NO published key: sealing to it is answered "no key" and nothing is sealed;
//   2. alice's FIRST ORDINARY TRANSACTION in notes-x (a note to herself) carries her account's key and her key in
//      notes-x: afterwards both rows are there (the dock's list; bob's read), and the app says "published";
//   3. her SECOND transaction carries nothing (the list is the same, no publication is logged);
//   4. FIRST CONTACT: bob seals to alice in notes-y, where she has no row and has never transacted, under the
//      child of her account's key; her vault opens it for notes-y and for no other app;
//   5. after bob's own first transaction in notes-x, alice's next note to him is sealed to his PUBLISHED key;
//   6. REMOVE: alice removes her key in notes-x in her account's panel (one transaction, her press); the row is
//      gone, the app is told "removed" and her next transaction there carries NO row; "Publish again" lifts it and
//      the next transaction carries the row.
// Prints PASS/FAIL lines; exit 1 if any FAIL.
import { launch, newDevice, signUp, openApp, dockAccount, testName, originOf, sleep, until } from "./walk-lib.mjs";
import { openSettingsAt, leaveSettings } from "../../Home/ui/e2e/settings-steps.mjs";

let failed = 0;
const say = (ok, what, detail = "") => {
    if (!ok) failed++;
    console.log(`${ok ? "PASS" : "FAIL"} ${what}${detail ? `  [${detail}]` : ""}`);
    return ok;
};
const step = async (what, fn) => {
    try {
        return say(true, what, (await fn()) ?? "");
    } catch (e) {
        return say(false, what, e.message.split("\n")[0].slice(0, 700));
    }
};
const alice = process.argv[2] ?? testName("akal");
const bob = process.argv[3] ?? testName("akbo");
console.log(`accounts: ${alice}, ${bob}   chain: ${originOf("home")}`);

const browser = await launch();
const A = await newDevice(browser, { label: "A (alice)" });
const B = await newDevice(browser, { label: "B (bob)" });
const text = async (frame, id) => (await frame.locator(`#${id}`).innerText()).trim();
const ready = async (f) => (await f.locator("body").getAttribute("data-status").catch(() => null)) === "live" && (await f.locator("body").getAttribute("data-state").catch(() => null)) !== null;
const settled = (frame, id, working) => until(`#${id} to settle`, async () => ((await text(frame, id)) && !(await text(frame, id)).endsWith(working) ? text(frame, id) : undefined), 90000);
const seal = async (frame, to, note, button) => {
    await frame.locator("#to").fill(to);
    await frame.locator("#text").fill(note);
    await frame.locator(button).click();
    const said = await settled(frame, "sent", "Sealing…");
    return { said, sealed: await frame.locator("#sealed").inputValue(), kind: await frame.locator("body").getAttribute("data-sealed-kind") };
};
/** The app's own word on its key: `data-published` after it asked again (the page is opened anew). */
const published = async (device, app) => {
    const f = await openApp(device, app, { ready });
    await until("the app's word", async () => (await f.locator("body").getAttribute("data-published")) !== null, 60000);
    return { frame: f, published: await f.locator("body").getAttribute("data-published"), mine: await text(f, "mine") };
};
/** The dock's list of the account's published keys, read anew by opening the account's panel. */
const rows = async (device) => {
    await device.page.evaluate(() => document.getElementById("me")?.click());
    await sleep(2500);
    const said = await device.page.evaluate(() => window.__home?.keyRows ?? null);
    await device.page.keyboard.press("Escape").catch(() => undefined);
    return said;
};
const inbox = async (frame) => {
    await frame.locator("#read").click();
    await settled(frame, "inbox-status", "Reading…");
    return frame.locator("#inbox li").allInnerTexts();
};
const lines = (device, what) => device.log.filter((l) => l.includes(what));

try {
    const t0 = Date.now();
    await step(`${alice} signs up on device A`, async () => `dock says ${(await signUp(A, alice), await dockAccount(A))}`);
    await step(`${bob} signs up on device B`, async () => `dock says ${(await signUp(B, bob), await dockAccount(B))}`);

    // 1. Nobody has a published key.
    let ax;
    await step(`${alice} opens notes-x: her key is said by her vault, and is PENDING (nothing was sent for it)`, async () => {
        const said = await published(A, "notes-x");
        ax = said.frame;
        if (said.published !== "1") throw new Error(`published ${said.published}: ${said.mine}`);
        return said.mine.slice(0, 140);
    });
    await step(`${alice} has no published key in the dock's list yet`, async () => {
        const said = await rows(A);
        if (!said || (said.rows ?? []).length !== 0) throw new Error(JSON.stringify(said));
        return JSON.stringify(said.rows);
    });
    ax = await openApp(A, "notes-x", { ready });
    await step(`${bob} has published no key: sealing to him is answered as that, and NOTHING is sealed`, async () => {
        const { said, sealed } = await seal(ax, bob, "should not be sealed", "#seal-button");
        if (!/has published no key/.test(said) || sealed !== "") throw new Error(`said "${said}", sealed "${sealed.slice(0, 20)}"`);
        return said;
    });

    // 2. Her first ordinary transaction carries both rows.
    await step(`${alice} sends HERSELF a note in notes-x (her first transaction): it applies`, async () => {
        const { said, sealed } = await seal(ax, alice, `to myself ${Date.now()}`, "#send-button");
        if (!/and sent\.$/.test(said) || sealed.length < 98) throw new Error(`said "${said}"`);
        return said;
    });
    await step(`afterwards her key in notes-x IS PUBLISHED: the app is told so, and the dock lists it as a plain key`, async () => {
        const said = await until("published", async () => {
            const now = await published(A, "notes-x");
            return now.published === "0" ? now : undefined;
        }, 60000, 3000);
        ax = said.frame;
        const list = await rows(A);
        if (JSON.stringify(list?.rows) !== JSON.stringify([{ app: "notes-x", kind: 1 }])) throw new Error(`the dock lists ${JSON.stringify(list)}`);
        return `${said.mine.slice(0, 120)}; dock: ${JSON.stringify(list.rows)}`;
    });
    let bx;
    let firstInY = "";
    await step(`and her ACCOUNT'S key is published: ${bob} seals to her in notes-y, where she has no row, under her first-contact key`, async () => {
        const by = await openApp(B, "notes-y", { ready });
        const { said, sealed, kind } = await seal(by, alice, "first contact in notes-y", "#seal-button");
        if (kind !== "0" || sealed.length < 98) throw new Error(`said "${said}", kind ${kind}`);
        firstInY = sealed;
        return said;
    });
    await step(`and ${bob} seals to her PUBLISHED key in notes-x`, async () => {
        bx = await openApp(B, "notes-x", { ready });
        const { said, kind } = await seal(bx, alice, "to your published key", "#seal-button");
        if (kind !== "1") throw new Error(`said "${said}", kind ${kind}`);
        return said;
    });

    // 3. The second transaction carries nothing.
    await step(`${alice}'s SECOND transaction in notes-x applies and changes nothing in the list`, async () => {
        const { said } = await seal(ax, alice, `to myself again ${Date.now()}`, "#send-button");
        if (!/and sent\.$/.test(said)) throw new Error(`said "${said}"`);
        const list = await rows(A);
        if (JSON.stringify(list?.rows) !== JSON.stringify([{ app: "notes-x", kind: 1 }])) throw new Error(JSON.stringify(list));
        return said;
    });

    // 4. First contact, read: alice has never transacted in notes-y and has no row there; her vault opens it for
    //    notes-y, and for no other app.
    const open = async (frame, sealed) => {
        await frame.locator("#given").fill(sealed);
        await frame.locator("#open button, #open [type=submit]").first().click();
        return settled(frame, "opened", "Opening…");
    };
    await step(`${alice} opens in notes-y what ${bob} sealed to her first-contact key there (she has no row in notes-y)`, async () => {
        const ay = await openApp(A, "notes-y", { ready });
        const said = await open(ay, firstInY);
        if (said !== "Opened: first contact in notes-y") throw new Error(said);
        return said;
    });
    await step(`and notes-x does NOT open it: the first-contact child is each app's own`, async () => {
        ax = await openApp(A, "notes-x", { ready });
        const said = await open(ax, firstInY);
        if (!/^Not opened/.test(said)) throw new Error(said);
        return said;
    });

    // 5. After bob's own transaction in notes-x his row is there, and alice seals to it.
    const SECOND = `to ${bob}'s published key, ${Date.now()}`;
    await step(`${bob} sends himself a note in notes-x (his first transaction anywhere): his keys ride it; ${alice}'s next note is sealed to his published key; he reads it`, async () => {
        bx = (await published(B, "notes-x")).frame;
        const mine = await seal(bx, bob, `bob to bob in x ${Date.now()}`, "#send-button");
        if (!/and sent\.$/.test(mine.said)) throw new Error(`bob: "${mine.said}"`);
        const sent = await until("bob's row in notes-x", async () => {
            const out = await seal(ax, bob, SECOND, "#seal-button");
            return out.kind === "1" ? out : undefined;
        }, 60000, 3000);
        const posted = await seal(ax, bob, SECOND, "#send-button");
        if (!/and sent\.$/.test(posted.said) || posted.kind !== "1") throw new Error(`alice: "${posted.said}", kind ${posted.kind}`);
        const shown = await inbox(bx);
        if (!shown.includes(`${alice}: ${SECOND}`)) throw new Error(`shows ${JSON.stringify(shown)}`);
        const list = await rows(B);
        if (JSON.stringify(list?.rows) !== JSON.stringify([{ app: "notes-x", kind: 1 }])) throw new Error(`the dock lists ${JSON.stringify(list)}`);
        return `${sent.said} | ${shown.length} notes, all opened: ${shown.every((l) => !l.includes("not opened"))}`;
    });

    // 6. Remove holds; Publish again lifts it.
    const press = async (device, state) => {
        // (The published keys are in the dock's Settings > Published keys.)
        await openSettingsAt(device.page, "keys");
        const row = device.page.locator(`#settings [data-key-row="notes-x"][data-key-state="${state}"]`);
        await until(`the row (${state})`, () => row.isVisible(), 30000);
        await row.click();
    };
    await step(`${alice} presses Remove on her key in notes-x in her account's panel: one transaction, and the row is gone and HELD`, async () => {
        await press(A, "published");
        const list = await until("the removal", async () => {
            const said = await A.page.evaluate(() => window.__home?.keyRows ?? null);
            return said && !said.busy && JSON.stringify(said.rows) === JSON.stringify([{ app: "notes-x", kind: 0 }]) ? said : said?.said ? (() => { throw new Error(said.said); })() : undefined;
        }, 60000);
        await leaveSettings(A.page);
        return JSON.stringify(list.rows);
    });
    await step(`notes-x is told "removed", and ${alice}'s next transaction there carries NO row`, async () => {
        const said = await published(A, "notes-x");
        ax = said.frame;
        if (said.published !== "5") throw new Error(`published ${said.published}: ${said.mine}`);
        const sent = await seal(ax, alice, `after the remove ${Date.now()}`, "#send-button");
        if (!/and sent\.$/.test(sent.said)) throw new Error(`said "${sent.said}"`);
        const list = await rows(A);
        if (JSON.stringify(list?.rows) !== JSON.stringify([{ app: "notes-x", kind: 0 }])) throw new Error(JSON.stringify(list));
        return `${said.mine.slice(-60)}; dock: ${JSON.stringify(list.rows)}`;
    });
    await step(`${bob} now writes to her under her first-contact key in notes-x (no row), and she still reads what was sealed to the removed key`, async () => {
        const out = await until("the row gone for bob", async () => {
            const o = await seal(bx, alice, `after your remove ${Date.now()}`, "#send-button");
            return o.kind === "0" ? o : undefined;
        }, 60000, 3000);
        const shown = await inbox(ax);
        if (shown.some((l) => l.includes("not opened")) || shown.length < 4) throw new Error(JSON.stringify(shown));
        return `${out.said} | ${shown.length} notes, all opened`;
    });
    await step(`"Publish again": the hold is lifted and nothing is sent; her next transaction in notes-x carries the row`, async () => {
        await press(A, "removed");
        await until("the hold lifted", async () => {
            const said = await A.page.evaluate(() => window.__home?.keyRows ?? null);
            return said && !said.busy && (said.rows ?? []).length === 0;
        }, 30000);
        await leaveSettings(A.page);
        const said = await published(A, "notes-x");
        ax = said.frame;
        if (said.published !== "1") throw new Error(`published ${said.published}`);
        const sent = await seal(ax, alice, `published again ${Date.now()}`, "#send-button");
        if (!/and sent\.$/.test(sent.said)) throw new Error(`said "${sent.said}"`);
        const list = await until("the row again", async () => {
            const l = await rows(A);
            return JSON.stringify(l?.rows) === JSON.stringify([{ app: "notes-x", kind: 1 }]) ? l : undefined;
        }, 60000, 3000);
        return JSON.stringify(list.rows);
    });
    say(lines(A, "pageerror").length + lines(B, "pageerror").length === 0, "no page error on either device", `${lines(A, "pageerror").concat(lines(B, "pageerror")).slice(0, 2).join(" | ")}`);
    console.log(`(${((Date.now() - t0) / 1000).toFixed(0)} s)`);
} finally {
    if (failed) for (const d of [A, B]) console.log(`--- ${d.label} ---\n${d.log.filter((l) => /publication|key-roots|pageerror|http 4|http 5|client host|refused/.test(l)).slice(-30).join("\n")}`);
    await browser.close();
}
console.log(failed ? `${failed} FAILED` : "ALL PASS");
process.exit(failed ? 1 : 0);
