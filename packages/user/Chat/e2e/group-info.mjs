// group-info.mjs: THE GROUP'S SHEET AND THE PEOPLE SEARCH, as they are drawn: wide and narrow, light and dark, in
// Home, on a chain started as an operator starts one, in Chromium or in Playwright's WebKit (chat-lib.mjs: the
// browser, the devices with a software passkey each, the sign-up, the app added and opened, the end of a run).
//
//   PSIBASE_HOST=<host> PSIBASE_CA=<the directory that holds ca.pem> [HASHED_USER=1] [WALK_BROWSER=webkit]
//       node packages/user/Chat/e2e/group-info.mjs <https-port>
//
// NEEDS: the Chat package installed; the host's sign-up open with two invitations.
//
// WHAT IT PROVES
//   - The search row is ONE row: the magnifier left of the field, at the same height, and the field fills the row
//     (the owner's Safari, 2026-12-12: the magnifier sat above a narrow field). IN THE ENGINE THE WALK RUNS IN: the
//     page itself runs in Playwright's WebKit too (a software passkey signs in there), so WebKit is a run of this
//     walk with WALK_BROWSER=webkit and no longer a drawing of Chromium's markup. Playwright's WebKit is NOT Safari.
//   - The field is a search field that no password manager has a reason to fill (its attributes; what Safari's
//     own list does with them CANNOT be seen in a headless browser, and is not claimed here).
//   - The pictures: <engine>-<wide|narrow>-<light|dark>-<what>.png in the run folder (chat-lib.mjs).
//
// Two NEW accounts each run (names with a digit; readable, or hashed with HASHED_USER=1). PASS / FAIL lines; exit 1
// on any FAIL, on a RED (a press on something that is not in the window) and on a refused passkey prompt.
import path from "node:path";

import { appFrame, byAccount, ENGINE, finish, kindWords, launch, newDevice, openChat, originOf, press, runFolder, sheetOf, signUp, sleep, TAG, testName, until } from "./chat-lib.mjs";

const SHOTS = runFolder("group-info");

let failed = 0;
const say = (ok, what, detail = "") => {
    if (!ok) failed++;
    console.log(`${ok ? "PASS" : "FAIL"} ${what}${detail ? `  [${detail}]` : ""}`);
    return ok;
};
const note = (text) => console.log(`     ${text}`);
const flat = (text) => text.replace(/\s+/g, " ").trim();
const hold = (ok, text) => {
    if (!ok) throw new Error(text);
};
const devices = [];
const F = (d) => appFrame(d, "chat");
const step = async (what, fn) => {
    const t0 = Date.now();
    try {
        const detail = await fn();
        return say(true, what, `${detail ? `${detail}; ` : ""}${((Date.now() - t0) / 1000).toFixed(1)} s`);
    } catch (e) {
        say(false, what, String(e.message ?? e).split("\n")[0].slice(0, 600));
        for (const d of devices) {
            await d.page.screenshot({ path: path.join(SHOTS, `fail-${failed}-${d.label}.png`) }).catch(() => undefined);
            const frame = F(d);
            note(`${d.label} shows: ${frame ? flat(await frame.locator("body").innerText({ timeout: 3000 }).catch(() => "?")).slice(0, 400) : "(no Chat frame)"}`);
        }
        return false;
    }
};
const watch = (d) => {
    d.watching = (async () => {
        while (!d.closed) {
            await sleep(200);
            try {
                const sheet = sheetOf(d);
                if (!sheet) continue;
                const allow = sheet.locator("button:visible", { hasText: /^Allow/ }).first();
                if (await allow.count()) await press(allow);
            } catch {
                // (The page went on meanwhile: looked at again.)
            }
        }
    })();
};
const device = async (browser, label, size) => {
    const d = await newDevice(browser, { ...size, label });
    devices.push(d);
    d.closed = false;
    watch(d);
    return d;
};
const wait = (what, fn, ms = 30000) => until(what, fn, ms, 200);
const at = (d, id) => F(d).locator(`[data-testid="${id}"]`);
const person = (d, account) => F(d).locator(byAccount("person", "data-person", account));

const WIDE = { width: 1280, height: 860 };
const NARROW = { width: 393, height: 852 };

/** Where the magnifier and the field of the search row are, in the frame `f`. */
const searchRow = (f) =>
    f.evaluate(() => {
        const field = document.querySelector('[data-testid="people-filter"]');
        if (!field) return null;
        const row = field.closest("label, .search, [data-search-row]") ?? field.parentElement;
        const icon = row.querySelector("svg");
        const box = (el) => (el ? (({ x, y, width, height }) => ({ x, y, width, height }))(el.getBoundingClientRect()) : null);
        return { row: box(row), icon: box(icon), field: box(field), direction: getComputedStyle(row).flexDirection };
    });
/** THE ROW IS ONE ROW: the magnifier left of the field, their middles at one height, the field most of the row. */
const oneRow = (r) => {
    hold(r && r.icon && r.field && r.row, "there is no search row with a magnifier and a field");
    const middle = (b) => b.y + b.height / 2;
    hold(r.icon.x + r.icon.width <= r.field.x + 1, `the magnifier (x ${r.icon.x.toFixed(0)}..${(r.icon.x + r.icon.width).toFixed(0)}) is not left of the field (x ${r.field.x.toFixed(0)})`);
    hold(Math.abs(middle(r.icon) - middle(r.field)) <= 3, `the magnifier's middle is at ${middle(r.icon).toFixed(0)}, the field's at ${middle(r.field).toFixed(0)}`);
    hold(r.field.width >= r.row.width * 0.7, `the field is ${r.field.width.toFixed(0)} px of a row of ${r.row.width.toFixed(0)}`);
    return `magnifier at x ${r.icon.x.toFixed(0)}, field ${r.field.width.toFixed(0)} of ${r.row.width.toFixed(0)} px, ${r.direction}`;
};

const [maker, joiner] = [testName("m"), testName("j")];
const group = `Hill walkers ${Math.random().toString(36).slice(2, 6)}`;
console.log(`${TAG} accounts: ${maker} (makes the group), ${joiner} (is added)   chain: ${originOf("home")}`);
console.log(`${TAG} ${kindWords(maker, joiner)}`);
const browser = await launch();
const A = await device(browser, "maker", WIDE);
const B = await device(browser, "joiner", NARROW);

try {
    for (const [d, name] of [[A, maker], [B, joiner]]) if (!(await step(`${name} signs up`, async () => void (await signUp(d, name))))) throw new Error("stopped");
    for (const d of [A, B]) {
        if (!(await step(`${d.account} opens Chat for the first time`, async () => {
            const f = await openChat(d);
            await wait("the empty list", () => f.locator('[data-testid="list-empty"]').isVisible());
        }))) throw new Error("stopped");
    }
    if (!(await step(`${maker} makes the group "${group}" with ${joiner} in it and opens its sheet`, async () => {
        await openChat(A, "/new-group");
        await wait("the form", () => at(A, "group-name").isVisible());
        await at(A, "group-name").fill(group);
        await press(at(A, "group-add"));
        await wait("the search", () => at(A, "people-filter").isVisible());
        await at(A, "people-filter").fill(joiner);
        await wait(`${joiner} in the results`, () => person(A, joiner).isVisible(), 20000);
        await press(person(A, joiner));
        await wait("two members in the form", async () => (await at(A, "group-member").count()) === 2);
        await press(at(A, "group-create"));
        await wait("the sheet", () => at(A, "info").isVisible(), 60000);
        await wait("two members", async () => (await at(A, "member").count()) === 2);
    }))) throw new Error("stopped");

    for (const [size, sizeName] of [[WIDE, "wide"], [NARROW, "narrow"]]) {
        for (const scheme of ["light", "dark"]) {
            await step(`the group's sheet, ${sizeName} and ${scheme}: drawn, and with "Add people" open the search row is one row`, async () => {
                await A.page.setViewportSize(size);
                await A.page.emulateMedia({ colorScheme: scheme });
                await sleep(400);
                const isDark = await F(A).evaluate(() => document.documentElement.classList.contains("dark"));
                hold(isDark === (scheme === "dark"), `the page is ${isDark ? "dark" : "light"} where the person's scheme is ${scheme}`);
                if (await at(A, "people-filter").count()) await press(F(A).locator('[data-testid="members-add-cancel"], [data-testid="info"] button:has-text("Cancel")').first());
                await wait("the sheet at rest", async () => (await at(A, "people-filter").count()) === 0);
                await A.page.screenshot({ path: path.join(SHOTS, `${ENGINE}-${sizeName}-${scheme}-sheet.png`) });
                await press(at(A, "members-add"));
                await wait("the search", () => at(A, "people-filter").isVisible());
                await at(A, "people-filter").fill("zz");
                await sleep(600);
                // (No other app's question is over the page when it is drawn.)
                await wait("no sheet over the page", async () => !sheetOf(A), 20000);
                await sleep(300);
                // (Drawn first: a row that is not one row is in the pictures too.)
                await A.page.screenshot({ path: path.join(SHOTS, `${ENGINE}-${sizeName}-${scheme}-add.png`) });
                return oneRow(await searchRow(F(A)));
            });
        }
    }
    await step(`the search field gives no password manager a reason: its type, and nothing about it says "user", "name", "account", "login" or "email"`, async () => {
        const said = await at(A, "people-filter").evaluate((el) => Object.fromEntries([...el.attributes].map((a) => [a.name, a.value])));
        hold(said.type === "search", `its type is ${said.type}`);
        hold(said.autocomplete === "off", `autocomplete is ${said.autocomplete}`);
        for (const key of ["name", "id", "placeholder", "aria-label"]) hold(!/user|name|account|login|e-?mail/i.test(said[key] ?? ""), `${key}="${said[key]}"`);
        hold((await at(A, "people-filter").evaluate((el) => el.closest("form"))) === null, "it is inside a form");
        return JSON.stringify(said);
    });
    await step(`the new-group form, narrow and light, with its search open (the same parts)`, async () => {
        await A.page.setViewportSize(NARROW);
        await A.page.emulateMedia({ colorScheme: "light" });
        await openChat(A, "/new-group");
        await wait("the form", () => at(A, "group-name").isVisible());
        await at(A, "group-name").fill("Sunday lunch");
        await press(at(A, "group-add"));
        await wait("the search", () => at(A, "people-filter").isVisible());
        const row = oneRow(await searchRow(F(A)));
        await A.page.screenshot({ path: path.join(SHOTS, `${ENGINE}-narrow-light-new-group.png`) });
        return row;
    });
} catch (e) {
    say(false, "the walk", String(e.message ?? e).split("\n")[0]);
} finally {
    for (const d of devices) {
        d.closed = true;
        await d.watching;
    }
}
await finish(failed);
