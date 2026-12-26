// own-list.mjs: THE PERSON'S OWN LIST OF THEIR TOKENS (gofractally/psibase#2848, stage A), at the wallet's own address,
// at a desk's width and at a phone's. One new account, which creates nine tokens (a list long enough to be searched)
// and mints some of each:
//
//   1. the list: no count of the tokens, ONE NUMBER a token (a few digits, cut down; the amounts in full are told
//      with it and none of them is zero), in the order of the tokens' numbers;
//   2. a name of one's own for a token: given on the token's screen, shown at once in the list with the token's unique
//      name under it, nothing loaded again; at most 24 characters; Escape leaves it; an empty name takes it away;
//      nothing of it in the page's own storage; still there after the page is loaded again (the plugin keeps it);
//   3. the box to find a token in: by one's own name, by the unique name as it is shown, by the issuer as it is typed;
//      what matches nothing says so; Arrange is not offered while something is typed;
//   4. Arrange: a row moved by its arrows and dragged by its grip (a mouse), the ends' arrows off; kept after a load;
//   5. By issuer: a group for each issuer, folded and opened by a press, the fold kept after a load; what is typed in
//      the box opens a folded group; a group moved by its arrows; the tokens' own order is not the groups';
//   6. a second tab of the same person: a name given there shows in the first, open and only looked at;
//   7. A PHONE'S WIDTH: the same list, names and order; a row moved by its arrows (a finger's drag is not walked: the
//      browser here has a mouse); the token's screen with the name and its field; nothing wider than the window;
//   8. nothing was said in error on the page's console.
//
//   PSIBASE_HOST=<the network's name> NODE_EXTRA_CA_CERTS=<ca.pem> node own-list.mjs <port>
//   HASHED_USER=1 ... node own-list.mjs <port>     (the account's name is HASHED: so is the issuer of its tokens)
//
// Run from a directory that holds node_modules/playwright-core, with the dock walk's helpers beside it
// (Home/ui/e2e/lib.mjs). NOT WALKED HERE: that the list is kept for each account apart (the plugin's own test,
// client-plugin/tests/own_list.rs), a finger's drag, and the terminal view (it is not changed by stage A).
import { T, carryOn, check, done, needsNewAccounts, originOf, person, root, shots, signUpAtWww, step } from "../../../Home/ui/e2e/lib.mjs";
import { hashedName, kindOf, readableName } from "./names.mjs";

const DESK = { width: 1280, height: 1000 };
const PHONE = { width: 390, height: 844 };
const A = process.env.HASHED_USER === "1" ? hashedName("ol") : readableName("ol");
const NAMES = ["ta", "tb", "tc", "td", "te", "tf", "tg", "th", "ti"];
const APP = originOf("tokens");

await needsNewAccounts("own-list.mjs");
console.log(`own-list.mjs on ${root}: ${kindOf(A)}`);
const p = await person(DESK);
const { page } = p;
let loads = 0;
/** What the pages said in error, the whole walk long. */
const errors = [];
const listen = (which, tab) => {
    tab.on("pageerror", (e) => errors.push(`${which}: [pageerror] ${e.message.slice(0, 200)}`));
    tab.on("console", (m) => m.type() === "error" && errors.push(`${which}: [console.error] ${m.text().slice(0, 200)}`));
};

const main = (tab = page) => tab.locator("main");
const until = async (what, held, ms = T) => {
    const end = Date.now() + ms;
    for (;;) {
        const said = await held();
        if (said === true) return;
        if (Date.now() > end) throw new Error(`${what}${typeof said === "string" ? `: ${said}` : ""}`);
        await page.waitForTimeout(150);
    }
};
const toast = (text) => page.locator("[data-sonner-toast]").filter({ hasText: text }).first().waitFor({ timeout: T });
const nav = (label, tab = page) => tab.locator('[data-testid="tabbar"]').getByRole("link", { name: label, exact: true }).first().click();
const fits = async (what, tab = page) => {
    const over = await tab.evaluate(() => document.documentElement.scrollWidth - window.innerWidth);
    check(over <= 0, `${what}: the page is ${over}px wider than the window`);
};

// THE LIST, AS IT IS DRAWN.
const LIST = 'main [data-testid="token-list"]';
/**
 * Its rows in the order drawn: the token, the person's own name for it, its unique name, THE ONE NUMBER the row shows
 * (`totals`: one is drawn), and the amounts in full that the number is told with (`figures`: those that are not zero, by their kind).
 */
const rows = (tab = page) =>
    tab.locator(`${LIST} [data-testid="token-row"]`).evaluateAll((els) =>
        els.map((el) => ({
            id: Number(el.getAttribute("data-token")),
            own: el.querySelector('[data-testid="token-own-name"]')?.textContent.trim() ?? "",
            unique: el.querySelector('[data-testid="token-name"]')?.textContent.trim() ?? "",
            totals: [...el.querySelectorAll('[data-testid="token-total"]')].map((t) => t.textContent.trim()),
            figures: ["yours", "held-for-you", "held-by-you"].flatMap((which) => {
                const full = el.querySelector('[data-testid="token-total"]')?.getAttribute(`data-${which}`);
                return full ? [[which, full]] : [];
            }),
            link: el.tagName === "A",
        })),
    );
const ids = async (tab = page) => (await rows(tab)).map((row) => row.id);
const row = (id, tab = page) => tab.locator(`${LIST} [data-testid="token-row"][data-token="${id}"]`);
/** The rows are these tokens, in this order. */
const listed = (what, want, tab = page) =>
    until(what, async () => {
        const got = await ids(tab);
        return got.join() === want.join() || `listed ${got.join(" ")}, not ${want.join(" ")}`;
    });
/** The groups drawn: each issuer as written, whether it is open, its tokens. */
const groups = () =>
    page.locator(`${LIST} [data-testid="token-group"]`).evaluateAll((els) =>
        els.map((el) => ({
            issuer: el.getAttribute("data-issuer"),
            open: el.querySelector('[data-testid="issuer-fold"]')?.getAttribute("aria-expanded") === "true",
            tokens: [...el.querySelectorAll('[data-testid="token-row"]')].map((r) => Number(r.getAttribute("data-token"))),
        })),
    );
const find = () => page.locator(`main [data-testid="find-token"] input`);
const byIssuer = () => main().locator('[data-testid="by-issuer"]');
const arrange = () => main().locator('[data-testid="arrange"]');
/** An arrow of a row, or of a group's head. */
const arrow = (within, down) => within.locator(`[data-testid="${down ? "move-down" : "move-up"}"]`).first();

// A TOKEN'S SCREEN: its name, and the way to give it one's own.
const heading = (tab = page) => ({
    own: main(tab).locator('[data-testid="page"] [data-testid="token-own-name"]'),
    unique: main(tab).locator('[data-testid="page"] [data-testid="token-title"]'),
    nameIt: main(tab).locator('[data-testid="name-it"]'),
    form: main(tab).locator('[data-testid="own-name-form"]'),
    field: main(tab).locator('[data-testid="own-name-form"] input'),
});
/** Gives the token whose screen is open a name of the person's own (empty: none), by the keys a person presses. */
const nameIt = async (name, tab = page) => {
    const h = heading(tab);
    await h.nameIt.click();
    await h.field.waitFor({ timeout: T });
    await h.field.fill(name);
    await h.field.press("Enter");
    await h.form.waitFor({ state: "detached", timeout: T });
};

// WHAT IS MINTED OF EACH: ten times its place, and of the last a larger amount with more digits than a row shows, so
// that the list's one number is seen CUT (not rounded up: 123,456.78 is "123.4K") and the amount in full beside it.
const LARGE = NAMES.length - 1;
const minted = (at) => (at === LARGE ? "123456.78" : String((at + 1) * 10));
const inFull = (at) => (at === LARGE ? "123,456.78" : `${(at + 1) * 10}.00`);
const oneNumber = (at) => (at === LARGE ? "123.4K" : `${(at + 1) * 10}.00`);

/** The tokens this walk made, by their names: their numbers. */
const made = new Map();
let all = [];
let psi = [];

await step(p, `${A} signs up and opens the wallet at its own address`, async () => {
    await signUpAtWww(p, A);
    // (The wallet may send a newcomer to log in: a navigation cut short is not a fault.)
    const open = () => page.goto(`${APP}/issuer`).catch(() => {});
    await open();
    const atWallet = async () => new URL(page.url()).host === `tokens.${root}`;
    const up = async () => (await atWallet()) && (await page.locator("#create-name").isVisible().catch(() => false));
    const end = Date.now() + T * 3;
    while (!(await up())) {
        if (Date.now() > end) throw new Error(`the Issue page did not come up; at ${page.url()}`);
        const logIn = page.getByRole("button", { name: "Log in", exact: true }).first();
        if (!(await atWallet())) {
            await carryOn(p, A, atWallet, 90000);
        } else if (await logIn.isVisible().catch(() => false)) {
            await logIn.click();
            await carryOn(p, A, atWallet, 90000);
            await open();
        }
        await page.waitForTimeout(300);
    }
    listen("the page", page);
    // Not "framenavigated": that also fires for the router's own moves.
    page.on("load", () => loads++);
});

await step(p, `${A} creates ${NAMES.length} tokens and mints some of each: a list long enough to be searched`, async () => {
    const owned = () => main().locator('[data-testid="owned-token"]');
    for (const [at, name] of NAMES.entries()) {
        const before = new Set(await owned().evaluateAll((els) => els.map((el) => el.getAttribute("data-token"))));
        await page.fill("#create-name", name);
        await page.fill("#create-precision", "2");
        await page.fill("#create-max", "1000000");
        await page.getByRole("button", { name: "Create token" }).click();
        let id = 0;
        await until(`the token ${name} is not listed under the tokens ${A} issues`, async () => {
            const now = await owned().evaluateAll((els) => els.map((el) => el.getAttribute("data-token")));
            id = Number(now.find((t) => !before.has(t)) ?? 0);
            return id !== 0;
        });
        made.set(name, id);
        await owned().and(page.locator(`[data-token="${id}"]`)).getByRole("button", { name: "Mint" }).click();
        const dialog = page.getByRole("dialog");
        await dialog.locator("#amount-dialog-amount").fill(minted(at));
        await dialog.getByRole("button", { name: "Mint", exact: true }).click();
        await dialog.waitFor({ state: "detached", timeout: T });
        // (Said beside the list, under the tokens the account issues: how much of it is out.)
        await main().locator(`[data-testid="issued-row"][data-token="${id}"]`).getByText(`${inFull(at)} of`).waitFor({ timeout: T });
    }
    check(loads === 0, `the page was loaded again ${loads} time(s)`);
    return [...made].map(([name, id]) => `${name} #${id}`).join(", ");
});

await step(p, "the list says no number of tokens, has one number a token (cut to a few digits, none of zeros), and is in the order of the tokens' numbers", async () => {
    await nav("Wallet");
    const mine = [...made.values()];
    await until("the tokens made are not all listed", async () => {
        const got = await ids();
        return mine.every((id) => got.includes(id)) || `listed ${got.join(" ")}`;
    });
    const drawn = await rows();
    all = drawn.map((r) => r.id);
    psi = all.filter((id) => !mine.includes(id));
    check(all.join() === [...all].sort((x, y) => x - y).join(), `a list nobody arranged is not in the order of the tokens' numbers: ${all.join(" ")}`);
    const text = await main().innerText();
    const count = text.match(/\b\d+ tokens?\b/);
    check(!count, `the page counts the tokens: "${count?.[0]}"`);
    for (const r of drawn) {
        check(r.totals.length === 1, `token ${r.id} is listed with ${r.totals.length} numbers, not one: ${r.totals.join(" | ")}`);
        check(r.figures.length > 0, `token ${r.id} is listed with no figure at all`);
        for (const [which, figure] of r.figures) check(/[1-9]/.test(figure), `token ${r.id} has a line of zeros: ${which} ${figure}`);
        check(r.own === "", `token ${r.id} has a name nobody gave it: ${r.own}`);
    }
    for (const [at, name] of NAMES.entries()) {
        const r = drawn.find((x) => x.id === made.get(name));
        check(r.figures.length === 1 && r.figures[0][0] === "yours" && r.figures[0][1] === inFull(at), `${name} is listed with ${JSON.stringify(r.figures)}`);
        check(r.totals[0] === oneNumber(at), `${name}'s one number reads ${r.totals[0]}, not ${oneNumber(at)}`);
        check(r.unique.endsWith(`.${name}`), `${name} is called ${r.unique}`);
    }
    await page.screenshot({ path: `${shots}/own-list-desk.png`, fullPage: true });
    return `${all.length} rows${psi.length ? `, the network's among them (${drawn.filter((r) => psi.includes(r.id)).map((r) => `${r.unique}: ${r.figures.map((f) => f.join(" ")).join(", ")}`).join("; ")})` : ""}; ${A}'s are called ${drawn.find((r) => r.id === made.get("ta")).unique} and so on`;
});

const TC = () => made.get("tc");
let unique = "";
await step(p, "a token is given a name of the person's own on its screen: the list shows it at once with the unique name under it; at most 24 characters; a hidden character is refused; Escape leaves it", async () => {
    loads = 0;
    await row(TC()).click();
    await page.waitForURL(`${APP}/token/${TC()}`, { timeout: T });
    const h = heading();
    await h.unique.waitFor({ timeout: T });
    unique = (await h.unique.innerText()).trim();
    check((await h.own.count()) === 0, "a token nobody named has a name of the person's own");
    check((await h.nameIt.innerText()).trim() === "Name it", `the button says "${(await h.nameIt.innerText()).trim()}"`);
    // The field takes no more than a name may have.
    await h.nameIt.click();
    await h.field.waitFor({ timeout: T });
    check(await h.field.evaluate((el) => el === document.activeElement), "the field opened without the cursor in it");
    await page.keyboard.type("a name far too long to be a name of a token");
    check((await h.field.inputValue()).length === 24, `the field holds ${(await h.field.inputValue()).length} characters`);
    check((await h.field.getAttribute("aria-label")) === `Your name for ${unique}`, `the field is called "${await h.field.getAttribute("aria-label")}"`);
    await main().getByText("Kept on this device only.").waitFor({ timeout: T });
    // A name with a character that is not shown (a right-to-left override, as a paste brings one): refused in the
    // plugin's words, the form stays, and nothing is kept.
    await h.field.fill("Rainy\u202Eday");
    await h.field.press("Enter");
    const refusal = main().locator('[data-testid="own-name-refused"]');
    await refusal.waitFor({ timeout: T });
    check((await refusal.innerText()).includes("no character that is not shown"), `the refusal says "${(await refusal.innerText()).trim()}"`);
    check((await h.own.count()) === 0, "a refused name was kept");
    // Escape: nothing is kept.
    await h.field.press("Escape");
    await h.form.waitFor({ state: "detached", timeout: T });
    check((await h.own.count()) === 0, "Escape kept the name");
    // Typed, and Enter.
    await nameIt("Rainy day");
    await h.own.getByText("Rainy day", { exact: true }).waitFor({ timeout: T });
    check((await h.unique.innerText()).trim() === unique, "the unique name left the token's screen");
    check((await h.nameIt.innerText()).trim() === "Rename", `the button says "${(await h.nameIt.innerText()).trim()}"`);
    await until("the list beside it does not show the name", async () => {
        const r = (await rows()).find((x) => x.id === TC());
        return (r?.own === "Rainy day" && r.unique === unique) || `the row says "${r?.own}" over "${r?.unique}"`;
    });
    check(loads === 0, `the page was loaded again ${loads} time(s)`);
    await page.screenshot({ path: `${shots}/own-list-named.png`, fullPage: true });
    return `${unique} is "Rainy day"`;
});

await step(p, "the name is not in the page's own storage, and is still there after the page is loaded again; an empty name takes it away", async () => {
    const stored = await page.evaluate(() => JSON.stringify([Object.entries(localStorage), Object.entries(sessionStorage)]));
    check(!stored.includes("Rainy day"), "the page's own storage holds the name");
    await page.reload();
    const h = heading();
    await h.own.getByText("Rainy day", { exact: true }).waitFor({ timeout: T });
    await until("after a load the list does not show the name", async () => (await rows()).find((x) => x.id === TC())?.own === "Rainy day");
    // Only spaces: no name.
    await nameIt("   ");
    await h.own.waitFor({ state: "detached", timeout: T });
    await until("the list still shows a name taken away", async () => (await rows()).find((x) => x.id === TC())?.own === "");
    check((await h.nameIt.innerText()).trim() === "Name it", "the button does not offer to name it again");
    await nameIt("Rainy day");
    await h.own.getByText("Rainy day", { exact: true }).waitFor({ timeout: T });
    loads = 0;
});

await step(p, "a token is found by the person's own name, by its unique name as shown, and by its issuer as typed; what matches nothing says so", async () => {
    await find().waitFor({ timeout: T });
    check((await find().getAttribute("placeholder")) === "Find a token", "the box does not say what it is for");
    const mine = all.filter((id) => !psi.includes(id));
    await find().fill("rainy");
    await listed('typing "rainy"', [TC()]);
    check((await arrange().count()) === 0, "Arrange is offered while something is typed in the box");
    // The unique name of another, as the list shows it.
    const td = made.get("td");
    await find().fill("");
    await listed("the box emptied", all);
    const shown = (await rows()).find((r) => r.id === td).unique;
    await find().fill(shown.toUpperCase());
    await listed(`typing ${shown} in capitals`, [td]);
    // The issuer, as a person types its name (its number is what is compared: a hashed name is found the same).
    await find().fill(A);
    await listed(`typing the issuer's name, ${A}`, mine);
    await find().fill("zzzzzz");
    await main().locator('[data-testid="no-match"]').getByText("No token of yours matches.", { exact: true }).waitFor({ timeout: T });
    check((await ids()).length === 0, "rows are drawn beside the line that nothing matches");
    await find().fill("");
    await listed("the box emptied", all);
    await arrange().waitFor({ timeout: T });
    check(loads === 0, `the page was loaded again ${loads} time(s)`);
    return `"${shown}" is shown for ${A}.td; typing ${A} finds ${mine.length}`;
});

let order = [];
await step(p, "Arrange: a row is moved by its arrows and dragged by its grip, the arrows at the ends are off, and the order is kept after the page is loaded again", async () => {
    await arrange().click();
    await page.locator(`${LIST}[data-arranging]`).waitFor({ timeout: T });
    check((await find().count()) === 0, "the box to find a token in is shown while the list is arranged");
    check((await rows()).every((r) => !r.link), "a row being arranged is still a link to its token");
    const [first, second] = all;
    const last = all[all.length - 1];
    check(await arrow(row(first), false).isDisabled(), "the first row can be moved up");
    check(await arrow(row(last), true).isDisabled(), "the last row can be moved down");
    const label = await arrow(row(first), true).getAttribute("aria-label");
    check(/^Move .+ down$/.test(label ?? ""), `the arrow is called "${label}"`);
    await arrow(row(first), true).click();
    order = [second, first, ...all.slice(2)];
    await listed("the first row moved down by its arrow", order);
    // The last row, dragged by its grip to the top.
    const grip = await row(last).locator("[data-grip]").boundingBox();
    const top = await row(order[0]).boundingBox();
    await page.mouse.move(grip.x + grip.width / 2, grip.y + grip.height / 2);
    await page.mouse.down();
    await page.mouse.move(grip.x + grip.width / 2, top.y + 4, { steps: 30 });
    await page.screenshot({ path: `${shots}/own-list-dragging.png` });
    await page.mouse.up();
    order = [last, ...order.filter((id) => id !== last)];
    await listed("the last row dragged to the top", order);
    // (And the list can be arranged further: a row let go leaves no arrow off that was on.)
    await until("the arrows stay off after a row was dropped", async () => !(await arrow(row(order[1]), true).isDisabled()) && !(await arrow(row(order[1]), false).isDisabled()));
    await page.screenshot({ path: `${shots}/own-list-arranging.png`, fullPage: true });
    await arrange().click();
    await until("Done left the rows as handles", async () => (await rows()).every((r) => r.link));
    await listed("Done", order);
    check(loads === 0, `the page was loaded again ${loads} time(s)`);
    await page.reload();
    await listed("the page loaded again", order);
    loads = 0;
    return `now ${order.join(" ")}`;
});

await step(p, "By issuer: a group for each issuer; a press folds one away and the fold is kept after a load; what is typed in the box opens it and offers no fold; a group is moved by its arrows", async () => {
    const mine = order.filter((id) => !psi.includes(id));
    await byIssuer().click();
    await page.locator(`main [data-testid="by-issuer"][aria-pressed="true"]`).waitFor({ timeout: T });
    let drawn = [];
    await until("no group is drawn", async () => (drawn = await groups()).length > 0);
    check(drawn.length === (psi.length ? 2 : 1), `${drawn.length} groups are drawn: ${drawn.map((g) => g.issuer).join(", ")}`);
    const own = drawn.find((g) => g.tokens.includes(mine[0]));
    check(own.tokens.join() === mine.join(), `${A}'s group lists ${own.tokens.join(" ")}, not ${mine.join(" ")}`);
    check(drawn.every((g) => g.open), "a group is folded before anybody folded it");
    const head = (issuer) => page.locator(`${LIST} [data-testid="token-group"][data-issuer="${issuer}"]`);
    // (Its name with its mark, marked as a name; the disc before it is a picture.)
    const written = (await head(own.issuer).locator('[data-testid="issuer-fold"] [data-name]').innerText()).trim();
    check(written === `@${own.issuer}`, `the group is headed "${written}"`);
    // Folded: none of its tokens is drawn; the rest are.
    await head(own.issuer).locator('[data-testid="issuer-fold"]').click();
    await listed(`${A}'s group folded`, order.filter((id) => psi.includes(id)));
    await page.reload();
    await until("after a load the group is open again", async () => (await groups()).find((g) => g.issuer === own.issuer)?.open === false);
    await listed("the page loaded again", order.filter((id) => psi.includes(id)));
    loads = 0;
    // A search finds what is in a folded group, and leaves the fold as it was.
    await find().fill("rainy");
    await listed('typing "rainy" with its group folded', [TC()]);
    // What a search found offers NO fold: its head names the issuer and cannot be pressed (a fold pressed here would
    // be kept unseen, and found when the box is emptied).
    check((await head(own.issuer).locator('[data-testid="issuer-head"] [data-name]').innerText()).trim() === `@${own.issuer}`, "what a search found is not headed by its issuer");
    check((await page.locator(`${LIST} [data-testid="issuer-fold"]`).count()) === 0, "a group can be folded while a search is answered");
    await find().fill("");
    await listed("the box emptied", order.filter((id) => psi.includes(id)));
    check((await groups()).find((g) => g.issuer === own.issuer)?.open === false, "the fold did not outlast the search");
    await head(own.issuer).locator('[data-testid="issuer-fold"]').click();
    await listed(`${A}'s group opened`, [...(await groups()).flatMap((g) => g.tokens)]);
    let said = `groups ${drawn.map((g) => `@${g.issuer}`).join(", ")}`;
    // Arranged: a group by its arrows; a token inside its group, never out of it.
    await arrange().click();
    await page.locator(`${LIST}[data-arranging]`).waitFor({ timeout: T });
    check(await arrow(row(mine[0]), false).isDisabled(), "the first token of a group can be moved up, out of it");
    check(await arrow(row(mine[mine.length - 1]), true).isDisabled(), "the last token of a group can be moved down, out of it");
    await arrow(row(mine[0]), true).click();
    const inside = [mine[1], mine[0], ...mine.slice(2)];
    await until("a token moved inside its group", async () => {
        const got = (await groups()).find((g) => g.issuer === own.issuer).tokens;
        return got.join() === inside.join() || `the group lists ${got.join(" ")}`;
    });
    if (drawn.length === 2) {
        const was = (await groups()).map((g) => g.issuer);
        const label = await arrow(head(was[0]).locator(":scope > div").first(), true).getAttribute("aria-label");
        check(label === `Move @${was[0]} down`, `a group's arrow is called "${label}"`);
        await page.locator(`${LIST} [data-testid="token-group"][data-issuer="${was[0]}"] > div [data-testid="move-down"]`).first().click();
        await until("the first group moved down", async () => {
            const now = (await groups()).map((g) => g.issuer);
            return now.join() === [was[1], was[0]].join() || `the groups are ${now.join(", ")}`;
        });
        said += `; then ${[was[1], was[0]].map((i) => `@${i}`).join(", ")}`;
    }
    await page.screenshot({ path: `${shots}/own-list-by-issuer.png`, fullPage: true });
    await arrange().click();
    // One list again: the tokens' own order, of which the groups' order is no part.
    await byIssuer().click();
    await page.locator(`main [data-testid="by-issuer"][aria-pressed="false"]`).waitFor({ timeout: T });
    order = order.map((id) => (id === mine[0] ? mine[1] : id === mine[1] ? mine[0] : id));
    await listed("one list again", order);
    check(loads === 0, `the page was loaded again ${loads} time(s)`);
    return said;
});

await step(p, "a name given in a second tab of the same person shows in the first, open and only looked at", async () => {
    const second = await p.context.newPage();
    listen("the second tab", second);
    try {
        await second.goto(`${APP}/token/${TC()}`);
        await heading(second).own.getByText("Rainy day", { exact: true }).waitFor({ timeout: T });
        const began = Date.now();
        await nameIt("Roof fund", second);
        await heading(second).own.getByText("Roof fund", { exact: true }).waitFor({ timeout: T });
        await until("the first tab's list does not show the name given in the second", async () => {
            const r = (await rows()).find((x) => x.id === TC());
            return r?.own === "Roof fund" || `it says "${r?.own}"`;
        });
        check(loads === 0, `the first tab was loaded again ${loads} time(s)`);
        return `"Roof fund" in the first tab ${((Date.now() - began) / 1000).toFixed(1)} s after it was typed in the second`;
    } finally {
        await second.close();
    }
});

await step(p, "A PHONE'S WIDTH: the same list, names and order, nothing wider than the window; a row is moved by its arrows; the token's screen has the name and its field", async () => {
    await page.setViewportSize(PHONE);
    await page.locator('aside [data-testid="tabbar"]').waitFor({ state: "detached", timeout: T });
    await nav("Wallet");
    await listed("the list at a phone's width", order);
    const named = (await rows()).find((r) => r.id === TC());
    check(named.own === "Roof fund" && named.unique === unique, `the named token's row says "${named.own}" over "${named.unique}"`);
    for (const r of await rows()) for (const [which, figure] of r.figures) check(/[1-9]/.test(figure), `token ${r.id} has a line of zeros: ${which} ${figure}`);
    const count = (await main().innerText()).match(/\b\d+ tokens?\b/);
    check(!count, `the page counts the tokens: "${count?.[0]}"`);
    await find().waitFor({ timeout: T });
    await fits("the list");
    await page.screenshot({ path: `${shots}/own-list-phone.png`, fullPage: true });
    // Found, at this width too.
    await find().fill("roof");
    await listed('typing "roof"', [TC()]);
    await find().fill("");
    await listed("the box emptied", order);
    // Arranged by the arrows.
    await arrange().click();
    await page.locator(`${LIST}[data-arranging]`).waitFor({ timeout: T });
    await fits("the list being arranged");
    const size = await arrow(row(order[0]), true).boundingBox();
    check(size.width >= 24 && size.height >= 24, `an arrow is ${Math.round(size.width)} by ${Math.round(size.height)} px`);
    await arrow(row(order[0]), true).click();
    order = [order[1], order[0], ...order.slice(2)];
    await listed("the first row moved down by its arrow", order);
    await page.screenshot({ path: `${shots}/own-list-phone-arranging.png`, fullPage: true });
    await arrange().click();
    // By issuer, folded and opened.
    await byIssuer().click();
    await until("no group is drawn", async () => (await groups()).length > 0);
    await fits("the list by issuer");
    await page.screenshot({ path: `${shots}/own-list-phone-by-issuer.png`, fullPage: true });
    await byIssuer().click();
    await listed("one list again", order);
    // The token's screen: a screen of its own here.
    await row(TC()).click();
    await page.waitForURL(`${APP}/token/${TC()}`, { timeout: T });
    const h = heading();
    await h.own.getByText("Roof fund", { exact: true }).waitFor({ timeout: T });
    check((await h.unique.innerText()).trim() === unique, "the unique name is not on the token's screen");
    await h.nameIt.click();
    await h.field.waitFor({ timeout: T });
    check((await h.field.inputValue()) === "Roof fund", `the field starts with "${await h.field.inputValue()}"`);
    await fits("the token's screen with the field open");
    await page.screenshot({ path: `${shots}/own-list-phone-rename.png` });
    await h.field.press("Escape");
    await h.form.waitFor({ state: "detached", timeout: T });
    await fits("the token's screen");
    check(loads === 0, `the page was loaded again ${loads} time(s)`);
    await page.setViewportSize(DESK);
    await page.locator('aside [data-testid="tabbar"]').waitFor({ timeout: T });
    await listed("the list at a desk's width again", order);
    return `${order.length} rows at ${PHONE.width} px`;
});

await step(p, "nothing was said in error on the page's console", async () => {
    check(errors.length === 0, `${errors.length} said: ${errors.slice(0, 4).join(" | ")}`);
});

await done();
