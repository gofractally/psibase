// display.mjs: WHAT IS REGISTERED TO BE SHOWN OF A TOKEN (gofractally/psibase#2848, the token service's display
// data, #2987), at the wallet's own address. A token's issuer registers DATA with the token service: what it says of
// the token (a display name, a description, the words on its coin's rim), its own mark (the back of its coins), the
// two tokens a token stands for, and what it calls a kind of account it keeps. The wallet's own plugin reads that
// from the token service's query service and keeps it current by the service's events; no issuer's code is asked.
// A person in a browser, and an issuer nobody signs for in a browser (the command line acts as it):
//
//   1. the person signs up, creates a token of their own and gives it a drawing (as coins.mjs shows);
//   2. the issuer creates two tokens, tin and a pool's share, sends the person some of each, and registers: words
//      for both, its mark (the file the person's drawing is, by its content id), the share's two halves (the
//      person's token and tin), and its name of accounts of kind 16;
//   3. BEFORE THE PERSON ACCEPTS either token, nothing of it is shown: no words, no rim, no halves, and a coin
//      that is turned shows the wallet's own disc;
//   4. the person accepts both: tin's row says the issuer's words under the token's unique name, in quotation marks;
//      its coin has the words on its rim; turned, it shows the issuer's registered mark as an image of exactly the
//      registered bytes; the share's coin is two halves, the person's token's own drawing and tin's lettered half;
//   5. the token's screen says the words beside the unique name, and the large coin under it;
//   6. the issuer keeps some tin for the person in an account of kind 16: it is called what the issuer registered;
//   7. LIVE, WITH NOTHING PRESSED AND NO PAGE LOADED: the issuer says other words, names the kind otherwise, takes
//      its mark away and takes the halves away, and the page shows each;
//   8. THE WALLET'S OWN RULE OF WHAT IS SHOWN, on words the service keeps: marks that turn the direction of writing
//      and characters that draw nothing are in what the issuer registers and are not in what the page shows;
//   9. nothing was said in error on the page's console, and no script of a drawing ran.
//
//   PSIBASE_HOST=<the network's name> NODE_EXTRA_CA_CERTS=<ca.pem> PSIBASE=<the client> CHAIN_DIR=<the node's>
//     node display.mjs <port>
//   (Chromium: the walk's visitor has a virtual passkey device.)
//
// Run from a directory that holds node_modules/playwright-core, with the dock walk's helpers beside it
// (Home/ui/e2e/lib.mjs). NOT WALKED HERE: what a hostile drawing shown as an image can do, and how the halves, a
// back and a rim are drawn in WebKit (coin-guard.mjs, which needs no chain); every class of character the rule
// takes out, a read that fails and a subscription that begins again (client-plugin/tests/display.rs); a half that
// was swept; the terminal view.
import { createHash } from "node:crypto";

import { T, carryOn, check, done, needsNewAccounts, originOf, person, port, root, shots, signUpAtWww, step } from "../../../Home/ui/e2e/lib.mjs";
import { requireCli } from "./chain-cli.mjs";
import { kindOf, readableName } from "./names.mjs";

const DESK = { width: 1280, height: 1000 };
const A = readableName("dp");
const K = readableName("dk");
const APP = originOf("tokens");
const NAME = "ca";
/** The kind of account the issuer keeps for people, and an escrow's terms (tokens_core::terms). */
const VAULT = 16;
const TRUSTEE_WITHDRAWS = 1, ANYONE_DEPOSITS = 4;

/** A drawing the wallet allows; its title tells it from any other. */
const DRAWING = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><circle cx="32" cy="32" r="31" fill="#14532d" stroke="#4ade80" stroke-width="2"/><path d="M20 34l8 8 16-18" fill="none" stroke="#f0fdf4" stroke-width="5" stroke-linecap="round" stroke-linejoin="round"/><title>walk ${Date.now()}</title></svg>`;
/**
 * The content id the store gives a file of these bytes, as an action's JSON holds it: its 36 bytes (a file of one
 * chunk: version 1, raw, sha2-256 and the digest), in hex.
 */
const handleOf = (text) => Buffer.from([1, 0x55, 0x12, 0x20, ...createHash("sha256").update(Buffer.from(text, "utf8")).digest()]).toString("hex");

await needsNewAccounts("display.mjs");
const cli = requireCli(port);
console.log(`display.mjs on ${root}: the person, ${kindOf(A)}; the issuer, ${kindOf(K)}`);
const p = await person(DESK);
const { page } = p;
const errors = [];
page.on("pageerror", (e) => errors.push(`[pageerror] ${e.message.slice(0, 200)}`));
page.on("console", (m) => m.type() === "error" && errors.push(`[console.error] ${m.text().slice(0, 300)}`));
/** How many times the wallet's page was loaded: a step that says "nothing pressed" holds it still. */
let loads = 0;
page.on("load", () => loads++);

const main = () => page.locator("main");
const snap = async (name) => {
    const file = `${shots}/${name}.png`;
    await page.screenshot({ path: file });
    return file;
};
const until = async (what, held, ms = T) => {
    const end = Date.now() + ms;
    for (;;) {
        const said = await held();
        if (said === true) return;
        if (Date.now() > end) throw new Error(`${what}${typeof said === "string" ? `: ${said}` : ""}`);
        await page.waitForTimeout(150);
    }
};
const nav = (label) => page.locator('[data-testid="tabbar"]').getByRole("link", { name: label, exact: true }).first().click();
const card = (token) => main().locator(`[data-testid="owned-token"][data-token="${token}"]`);
const row = (token) => main().locator(`[data-testid="token-list"] [data-testid="token-row"][data-token="${token}"]`);
const coinOf = (token) => row(token).locator('[data-testid="coin"]');
/** The text of the drawing an <img> under `within` shows: its data: address, decoded. "" where there is none. */
const drawingIn = async (within) => {
    const image = within.locator('img[data-testid="coin-image"]');
    if (!(await image.count())) return "";
    const src = (await image.first().getAttribute("src")) ?? "";
    const head = "data:image/svg+xml;base64,";
    check(src.startsWith(head), `a drawing is shown from ${src.slice(0, 60)}, not as data`);
    return Buffer.from(src.slice(head.length), "base64").toString("utf8");
};
/** Whether a side of a coin is what a person sees. */
const seen = (coin, side) => coin.locator(`[data-testid="coin-${side}"]`).first().evaluate((el) => getComputedStyle(el).visibility === "visible");
/** What a row of the list says its issuer says of the token: the text, spaces as one; "" where it says nothing. */
const wordsOf = async (within) => {
    const words = within.locator('[data-testid="issuer-words"]');
    return (await words.count()) ? (await words.first().innerText()).replace(/\s+/g, " ").trim() : "";
};
/** The head of a token's own screen: its names, and what its issuer says of it. */
const heading = () => main().locator('[data-testid="token-heading"]');
/** The words on a coin's rim; "" where it has none. */
const rimOf = async (coin) => {
    const rim = coin.locator('[data-testid="coin-rim"] textPath');
    return (await rim.count()) ? ((await rim.first().textContent()) ?? "") : "";
};
/** What the issuer does: one action of the token service, sent as it. */
const asIssuer = (method, data) => cli.push([{ sender: K, service: "tokens", method, data }]);
const own = (account) => ({ trustee: account, beneficiary: account, kind: 0, tag: "0" });

let token = 0;
let tin = 0;
let pool = 0;

await step(p, `${A} signs up and opens the wallet's Issue page`, async () => {
    await signUpAtWww(p, A);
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
});

await step(p, `${A} creates the token ${NAME}, mints some and gives it a drawing (Files asks once)`, async () => {
    const owned = () => main().locator('[data-testid="owned-token"]');
    const before = new Set(await owned().evaluateAll((els) => els.map((el) => el.getAttribute("data-token"))));
    await page.fill("#create-name", NAME);
    await page.fill("#create-precision", "2");
    await page.fill("#create-max", "1000000");
    await page.getByRole("button", { name: "Create token" }).click();
    await until(`the token ${NAME} is not listed under the tokens ${A} issues`, async () => {
        const now = await owned().evaluateAll((els) => els.map((el) => el.getAttribute("data-token")));
        token = Number(now.find((t) => !before.has(t)) ?? 0);
        return token !== 0;
    });
    await card(token).getByRole("button", { name: "Mint" }).click();
    const dialog = page.getByRole("dialog");
    await dialog.locator("#amount-dialog-amount").fill("10");
    await dialog.getByRole("button", { name: "Mint", exact: true }).click();
    await dialog.waitFor({ state: "detached", timeout: T });
    const upload = async () => {
        await nav("Issue");
        await card(token).locator(`#icon-${token}`).setInputFiles({ name: "coin.svg", mimeType: "image/svg+xml", buffer: Buffer.from(DRAWING) });
        await card(token).getByRole("button", { name: "Upload", exact: true }).click();
    };
    await upload();
    const need = card(token).locator('[data-testid="icon-needs-you"]');
    const set = page.locator("[data-sonner-toast]").filter({ hasText: "Icon set" }).first();
    await Promise.race([need.waitFor({ timeout: 60000 }), set.waitFor({ timeout: 60000 })]);
    if (await need.count()) {
        await card(token).locator('[data-testid="icon-decide"]').click();
        const yes = page.getByTestId("approve-yes");
        const asA = page.getByText(`Continue as ${A}`, { exact: true });
        await Promise.race([yes.waitFor({ timeout: 60000 }), asA.waitFor({ timeout: 60000 })]);
        if (!(await yes.isVisible()) && new URL(page.url()).host === `supervisor.${root}`) await asA.click();
        await page.waitForURL((to) => to.host === `ipfs.${root}` && to.pathname === "/approve.html", { timeout: 60000 });
        await yes.click();
        await page.getByText("may keep up to").first().waitFor({ timeout: 60000 });
        await page.getByRole("link", { name: "Back to @tokens", exact: true }).click();
        await page.waitForURL((to) => to.host === `tokens.${root}`, { timeout: 60000 });
        await upload();
        await set.waitFor({ timeout: 60000 });
    }
    const coin = card(token).locator('[data-testid="coin"]');
    await until("the Issue card does not show the drawing", async () => (await drawingIn(coin.locator('[data-testid="coin-front"]'))) === DRAWING, 60000);
    return `token #${token}`;
});

await step(p, `the issuer, ${K}, creates tin and a pool's share, sends ${A} some of each, and registers its words, its mark, the share's halves and its name of a kind of account`, async () => {
    cli.account(K);
    const made = () => Number(cli.pushed([{ sender: K, service: "tokens", method: "create", data: { precision: 2, max_issued: { value: 1000000 } } }], "tokens", "create") ?? 0);
    tin = made();
    pool = made();
    check(tin !== 0 && pool !== 0 && tin !== pool, `the new tokens' numbers were not returned (${tin}, ${pool})`);
    for (const id of [tin, pool]) {
        asIssuer("mint", { token_id: id, amount: { value: 50000 }, memo: "" });
        asIssuer("transfer", { token_id: id, from: own(K), to: own(A), amount: { value: 500 }, memo: "for the walk", data: "", flags: 0, terms: 0 });
    }
    asIssuer("describe", { token_id: tin, display_name: "Tin", description: "A metal, by the gram", rim: "Sn 50" });
    asIssuer("describe", { token_id: pool, display_name: "Tin and ca", description: "A share of the pool", rim: "" });
    // (The mark is a file of the content store, by its content id: the store has the person's drawing.)
    asIssuer("setMark", { handle: handleOf(DRAWING) });
    asIssuer("setHalves", { token_id: pool, a: token, b: tin });
    asIssuer("nameKind", { kind: VAULT, name: "Vault" });
    return `tin is #${tin}, the share #${pool}`;
});

await step(p, "before the person accepts either token nothing registered of it is shown: no words, no rim, no halves, and its coin's back is the wallet's own disc", async () => {
    await nav("Wallet");
    for (const id of [tin, pool]) await row(id).waitFor({ timeout: T });
    // (Time for an answer nobody should have asked for: a block is a second.)
    await page.waitForTimeout(5000);
    for (const id of [tin, pool]) {
        check((await wordsOf(row(id))) === "", `the row of token #${id}, not accepted, says: ${await wordsOf(row(id))}`);
        const coin = coinOf(id);
        check((await rimOf(coin)) === "", `the coin of token #${id}, not accepted, has words on its rim`);
        const drawn = await coin.locator('[data-testid="coin-front"]').first().getAttribute("data-drawn");
        check(drawn === "wallet", `the coin of token #${id}, not accepted, is drawn by ${drawn}`);
        const back = await coin.locator('[data-testid="coin-back"]').first().getAttribute("data-drawn");
        check(back === "wallet", `the back of the coin of token #${id}, not accepted, is drawn by ${back}`);
        check((await coin.locator("img").count()) === 0, `the coin of token #${id}, not accepted, has an image`);
    }
    return await snap("display-not-accepted");
});

await step(p, "the person accepts both; tin's row says its issuer's words under its unique name, its coin has the words on its rim, and turned it shows the issuer's registered mark", async () => {
    for (const id of [tin, pool]) {
        await nav("Wallet");
        await row(id).click();
        await page.waitForURL((to) => to.pathname === `/token/${id}`, { timeout: T });
        const panel = main().locator(`[data-testid="accept-token"][data-token="${id}"]`);
        await panel.getByRole("button", { name: "Accept this token", exact: true }).click();
        await panel.waitFor({ state: "detached", timeout: T });
    }
    await nav("Wallet");
    await until("tin's row does not say its issuer's words", async () => (await wordsOf(row(tin))) === "“Tin” · A metal, by the gram" || `it says: ${(await wordsOf(row(tin))) || "nothing"}`);
    // (The unique name stands first, and is not the display name.)
    const unique = (await row(tin).locator('[data-testid="token-name"]').first().innerText()).trim();
    check(unique === `${K}.#${tin}`, `tin's row calls it ${unique}`);
    const coin = coinOf(tin);
    await until("tin's coin has not the words on its rim", async () => (await rimOf(coin)) === "Sn 50" || `its rim says: ${(await rimOf(coin)) || "nothing"}`);
    check((await coin.locator('[data-testid="coin-front"]').first().getAttribute("data-drawn")) === "wallet", "tin, which has no picture, is not drawn as the wallet's own disc");
    const shot = await snap("display-list");
    await until("the back of tin's coin is not its issuer's registered mark", async () => (await coin.locator('[data-testid="coin-back"]').first().getAttribute("data-drawn")) === "issuer");
    check((await drawingIn(coin.locator('[data-testid="coin-back"]'))) === DRAWING, "the mark on the back is not the bytes registered");
    await coin.click();
    await until("tin's coin, pressed, does not show its back alone", async () => (await seen(coin, "back")) && !(await seen(coin, "front")));
    const turned = await snap("display-turned");
    await coin.click();
    await until("tin's coin did not turn back", async () => (await seen(coin, "front")) && !(await seen(coin, "back")));
    return `${shot}; ${turned}`;
});

await step(p, "the pool's share is drawn as its two halves, in the issuer's order: the person's token's own drawing, and tin's lettered half; and its row says its issuer's words", async () => {
    const coin = coinOf(pool);
    await until("the share's coin is not two halves", async () => (await coin.locator('[data-testid="coin-front"]').first().getAttribute("data-drawn")) === "halves");
    const halves = coin.locator('[data-testid="coin-half"]');
    check((await halves.count()) === 2, `the share's coin has ${await halves.count()} halves`);
    const of = await halves.evaluateAll((els) => els.map((el) => Number(el.getAttribute("data-token"))));
    check(of[0] === token && of[1] === tin, `the halves are of tokens ${of.join(", ")}, not ${token}, ${tin}`);
    await until("the first half is not the person's token's own drawing", async () => (await drawingIn(halves.nth(0))) === DRAWING);
    check((await halves.nth(1).locator("img").count()) === 0, "tin's half, which has no picture, has an image");
    const letter = (await halves.nth(1).locator(".coin-letter").innerText()).trim();
    check(letter !== "", "tin's half has no letter");
    check((await wordsOf(row(pool))) === "“Tin and ca” · A share of the pool", `the share's row says: ${await wordsOf(row(pool))}`);
    return `tin's half is lettered ${letter}; ${await snap("display-halves")}`;
});

await step(p, "tin's own screen says the words beside its unique name, the coin at its head has its rim, and the large coin says them under it", async () => {
    await row(tin).click();
    await page.waitForURL((to) => to.pathname === `/token/${tin}`, { timeout: T });
    await until("the token's screen does not say its issuer's words", async () => (await wordsOf(heading())) === "“Tin” · A metal, by the gram" || `it says: ${(await wordsOf(heading())) || "nothing"}`);
    const head = main().locator('[data-testid="coin-open"] [data-testid="coin"]');
    await until("the coin at the head has not its rim", async () => (await rimOf(head)) === "Sn 50");
    await main().locator('[data-testid="coin-open"]').click();
    const view = page.locator('[data-testid="coin-view"]');
    await view.waitFor({ timeout: T });
    check((await rimOf(view.locator('[data-testid="coin-large"]'))) === "Sn 50", "the large coin has not its rim");
    const caption = (await view.locator('[data-testid="coin-caption"]').innerText()).replace(/\s+/g, " ");
    check(caption.includes(`${K}.#${tin}`) && caption.includes("“Tin”"), `the large coin's caption says: ${caption}`);
    // (The picture is of the coin as it stands, not as it comes in.)
    await until("the large coin did not come to stand", () =>
        view.evaluate((el) => {
            for (let at = el; at instanceof Element; at = at.parentElement) if (Number(getComputedStyle(at).opacity) < 1) return false;
            return true;
        }),
    );
    const shot = await snap("display-large");
    await page.keyboard.press("Escape");
    await view.waitFor({ state: "detached", timeout: T });
    return `${caption.slice(0, 140)}; ${shot}`;
});

/** The row of what the issuer keeps for the person, on a token's screen. */
const kept = () => main().locator(`[data-testid="address-row"][data-what="holding"][data-trustee="${K}"]`);
const keptName = async () => ((await kept().count()) ? (await kept().first().locator('[data-testid="row-name"]').innerText()).trim() : "(no row)");

await step(p, "the issuer keeps 1.00 tin for the person in an account of the kind it named: the row is called what the issuer registered, under the issuer's account", async () => {
    asIssuer("setOffer", { token_id: tin, kind: VAULT, terms: TRUSTEE_WITHDRAWS | ANYONE_DEPOSITS });
    asIssuer("transfer", { token_id: tin, from: own(K), to: { trustee: K, beneficiary: A, kind: VAULT, tag: "0" }, amount: { value: 100 }, memo: "kept", data: "", flags: 0, terms: 0 });
    await until("what the issuer keeps is not called by its registered name", async () => (await keptName()) === "Vault" || `it is called: ${await keptName()}`);
    const party = (await kept().first().locator('[data-testid="row-party"]').innerText()).trim();
    check(party.includes(K), `the row's account is ${party}`);
    const all = (await kept().first().innerText()).replace(/\s+/g, " ");
    check(!/type 16|Holding/.test(all), `the row still says a type's number or "Holding": ${all}`);
    return `${all.slice(0, 100)}; ${await snap("display-kept")}`;
});

await step(p, "live, with nothing pressed and no page loaded: the issuer names the kind otherwise, says other words, takes its mark away and takes the halves away, and the page shows each", async () => {
    const before = loads;
    asIssuer("nameKind", { kind: VAULT, name: "Strongbox" });
    await until("the row is not called by the new name", async () => (await keptName()) === "Strongbox" || `it is called: ${await keptName()}`);
    asIssuer("describe", { token_id: tin, display_name: "Tin, refined", description: "", rim: "Sn 99" });
    await until("the token's screen does not say the new words", async () => (await wordsOf(heading())) === "“Tin, refined”" || `it says: ${(await wordsOf(heading())) || "nothing"}`);
    const head = main().locator('[data-testid="coin-open"] [data-testid="coin"]');
    await until("the coin at the head has not the new rim", async () => (await rimOf(head)) === "Sn 99");
    // (The list beside the token's screen: a coin there has its two sides, and the share's coin is there.)
    const back = coinOf(tin).locator('[data-testid="coin-back"]').first();
    await until("the coin's back is not the issuer's mark", async () => (await back.getAttribute("data-drawn")) === "issuer");
    asIssuer("removeMark", {});
    await until("the coin's back is still the mark that was taken away", async () => (await back.getAttribute("data-drawn")) === "wallet");
    const share = coinOf(pool).locator('[data-testid="coin-front"]').first();
    check((await share.getAttribute("data-drawn")) === "halves", "the share's coin was not two halves before its halves were taken away");
    asIssuer("setHalves", { token_id: pool, a: 0, b: 0 });
    await until("the share's coin is still two halves", async () => (await share.getAttribute("data-drawn")) === "wallet");
    check(loads === before, `the page was loaded ${loads - before} time(s)`);
    return await snap("display-live");
});

await step(p, "the wallet's own rule of what is shown: the issuer registers words with marks that turn the direction of writing and characters that draw nothing, and the page shows the words without them", async () => {
    // U+202E turns the writing right to left, U+2066 isolates, U+200F is a right-to-left mark; U+200B and U+FEFF
    // draw nothing. The service keeps them all (one line, within its lengths).
    asIssuer("describe", { token_id: tin, display_name: "\u202EniT\u200B\u2066", description: "by the\u200B gram\uFEFF", rim: "Sn\u200F 50" });
    await until("the token's screen does not say the words without them", async () => (await wordsOf(heading())) === "“niT” · by the gram" || `it says: ${JSON.stringify(await wordsOf(heading()))}`);
    const said = await heading().locator('[data-testid="issuer-words"]').first().evaluate((el) => el.textContent ?? "");
    const left = [...said].filter((c) => /[\u061C\u200B-\u200F\u202A-\u202E\u2060-\u2069\uFEFF]/.test(c)).map((c) => `U+${c.codePointAt(0).toString(16).toUpperCase()}`);
    check(left.length === 0, `left in what the page shows: ${left.join(", ")}`);
    const head = main().locator('[data-testid="coin-open"] [data-testid="coin"]');
    await until("the rim does not say its words without the mark", async () => (await rimOf(head)) === "Sn 50" || `it says: ${JSON.stringify(await rimOf(head))}`);
    return JSON.stringify(said);
});

await step(p, "no script of a drawing ran, and nothing was said in error on the page's console", async () => {
    check((await page.title()) !== "a drawing's script ran", "a drawing's script ran");
    check(errors.length === 0, `said in error: ${errors.slice(0, 3).join(" | ")}`);
    return `console errors: ${errors.length}`;
});

await done();
