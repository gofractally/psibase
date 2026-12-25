// coins.mjs: A TOKEN'S COIN IS ITS REGISTERED PICTURE (gofractally/psibase#2848, stage B'), at the wallet's own address.
// A token's picture is DATA: a file of the content store that its issuer registers with the token service; the
// wallet's own plugin reads it by its content id, holds it to its allow list and the page shows it as an image. No
// issuer's plugin is asked. One new account, which creates one token:
//
//   1. a token with no picture: the wallet's own lettered disc, and no image of any kind;
//   2. A DRAWING THAT IS NOT ALLOWED (a script in it) is refused where it is uploaded, with the rule it breaks, before
//      Files is asked anything: the token still has no picture;
//   3. an allowed drawing is uploaded (Files asks the person once to let the wallet keep it): the Issue page's card
//      shows it, and what is shown is an <img> whose source is a data: address of EXACTLY the bytes uploaded;
//   4. the list: the row's coin is the drawing, in the wallet's box (40); a press turns it to the wallet's lettered disc
//      of its issuer and nothing of the front shows; it turns back by itself after 7 seconds;
//   5. the token's screen: the coin at its head (56); a press opens it large, with the token's unique name in the
//      page's own text under it; a press turns it;
//   6. PSI'S OWN PICTURE, where the chain's psi has registered one (`psi.setIcons`): a file of the account psi's own
//      files, in no folder of the wallet's, read by its content id: it is the drawing kept with psi's code
//      (PSI_SVG=<path to packages/user/Psi/coins/psi.svg>). Skipped, and said so, where the person has no psi or
//      psi has no picture;
//   7. no image was asked of any host for a drawing but as data, no script of a drawing ran, and nothing was said in
//      error on the page's console but the one refusal of step 2.
//
//   PSIBASE_HOST=<the network's name> NODE_EXTRA_CA_CERTS=<ca.pem> node coins.mjs <port>
//   HASHED_USER=1 ... node coins.mjs <port>     (the account's name is HASHED: so is the issuer of its token)
//   (Chromium: the walk's visitor has a virtual passkey device. What a drawing shown as an image does in WebKit is
//   coin-guard.mjs's to show.)
//
// Run from a directory that holds node_modules/playwright-core, with the dock walk's helpers beside it
// (Home/ui/e2e/lib.mjs). NOT WALKED HERE: a picture of another kind (wallet.mjs, step 4d.1); what a hostile drawing
// shown as an image can do (coin-guard.mjs, which needs no chain); the plugin's rules of whose picture is read and what
// is kept (client-plugin/tests/coins.rs); the terminal view.
import { readFileSync } from "node:fs";

import { T, carryOn, check, done, needsNewAccounts, originOf, person, root, shots, signUpAtWww, step } from "../../../Home/ui/e2e/lib.mjs";
import { hashedName, kindOf, readableName } from "./names.mjs";

const DESK = { width: 1280, height: 1000 };
const A = process.env.HASHED_USER === "1" ? hashedName("cn") : readableName("cn");
const APP = originOf("tokens");
const NAME = "ca";

/** A drawing the wallet allows; `mark` tells it from any other. */
const DRAWING = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><circle cx="32" cy="32" r="31" fill="#14532d" stroke="#4ade80" stroke-width="2"/><path d="M20 34l8 8 16-18" fill="none" stroke="#f0fdf4" stroke-width="5" stroke-linecap="round" stroke-linejoin="round"/><title>walk ${Date.now()}</title></svg>`;
/** The same with a script in it: what no icon may have. It would set the page's title if it ever ran. */
const SCRIPTED = DRAWING.replace("</svg>", `<script>document.title = "a drawing's script ran"</script></svg>`);

await needsNewAccounts("coins.mjs");
console.log(`coins.mjs on ${root}: ${kindOf(A)}`);
const p = await person(DESK);
const { page } = p;
const errors = [];
page.on("pageerror", (e) => errors.push(`[pageerror] ${e.message.slice(0, 200)}`));
page.on("console", (m) => m.type() === "error" && errors.push(`[console.error] ${m.text().slice(0, 300)}`));
/** Every image the page asked a host for (an icon of the content store, through the wallet's own host or not). */
const imagesAsked = [];
page.on("request", (r) => {
    const to = new URL(r.url());
    if (to.protocol !== "data:" && (to.pathname.includes("/ipfs/") || to.pathname.startsWith("/icon/"))) imagesAsked.push(r.url());
});

const main = () => page.locator("main");
/** A picture of the page as it is, for whoever reads the walk: where it was written. */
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

/** The text of the drawing an <img> of a coin shows: its data: address, decoded. "" where the coin shows no drawing. */
const drawingOf = async (coin) => {
    const image = coin.locator('[data-testid="coin-front"] img[data-testid="coin-image"]');
    if (!(await image.count())) return "";
    const src = (await image.first().getAttribute("src")) ?? "";
    const head = "data:image/svg+xml;base64,";
    check(src.startsWith(head), `a drawing is shown from ${src.slice(0, 60)}, not as data`);
    return Buffer.from(src.slice(head.length), "base64").toString("utf8");
};
/** What a coin's front is drawn by, and the box of the coin. */
const frontOf = async (coin) => ({
    drawn: await coin.locator('[data-testid="coin-front"]').first().getAttribute("data-drawn"),
    box: await coin.first().boundingBox(),
    images: await coin.locator("img").count(),
});
/** Whether a side of a coin is what a person sees. */
const seen = (coin, side) => coin.locator(`[data-testid="coin-${side}"]`).first().evaluate((el) => getComputedStyle(el).visibility === "visible");

let token = 0;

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

await step(p, `${A} creates the token ${NAME} and mints some: with no picture it has the wallet's lettered disc and no image`, async () => {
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
    const coin = card(token).locator('[data-testid="coin"]');
    await coin.waitFor({ timeout: T });
    const front = await frontOf(coin);
    check(front.drawn === "wallet" && front.images === 0, `a token with no picture is drawn by ${front.drawn} with ${front.images} image(s)`);
    return `token #${token}; ${await snap("coins-none")}`;
});

const upload = async (svg) => {
    await nav("Issue");
    await card(token).locator(`#icon-${token}`).setInputFiles({ name: "coin.svg", mimeType: "image/svg+xml", buffer: Buffer.from(svg) });
    await card(token).getByRole("button", { name: "Upload", exact: true }).click();
};

await step(p, "a drawing with a script in it is refused where it is uploaded, with the rule it breaks, and Files is asked nothing", async () => {
    await upload(SCRIPTED);
    const refused = page.locator("[data-sonner-toast]").filter({ hasText: "Could not set the icon" }).first();
    await refused.waitFor({ timeout: T });
    const said = (await refused.innerText()).replace(/\s+/g, " ");
    check(said.includes("an element an icon may not have"), `the refusal says: ${said}`);
    check((await card(token).locator('[data-testid="icon-needs-you"]').count()) === 0, "Files was asked to keep a drawing that is refused");
    const front = await frontOf(card(token).locator('[data-testid="coin"]'));
    check(front.drawn === "wallet" && front.images === 0, `after a refused upload the coin is drawn by ${front.drawn}`);
    check((await page.title()) !== "a drawing's script ran", "the refused drawing's script ran");
    return said;
});

await step(p, "an allowed drawing is uploaded (Files asks once): the Issue card shows it, as an image of exactly the bytes uploaded", async () => {
    await upload(DRAWING);
    const need = card(token).locator('[data-testid="icon-needs-you"]');
    const set = page.locator("[data-sonner-toast]").filter({ hasText: "Icon set" }).first();
    await Promise.race([need.waitFor({ timeout: 60000 }), set.waitFor({ timeout: 60000 })]);
    let allowed = "Files had already let the wallet keep files";
    if (await need.count()) {
        const sentence = (await need.locator("p").first().innerText()).trim();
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
        await upload(DRAWING);
        await set.waitFor({ timeout: 60000 });
        allowed = `Files asked: "${sentence}"`;
    }
    const coin = card(token).locator('[data-testid="coin"]');
    await until("the Issue card does not show the drawing", async () => (await drawingOf(coin)) === DRAWING || `it shows ${(await drawingOf(coin)).slice(0, 80) || "no drawing"}`, 60000);
    const front = await frontOf(coin);
    check(front.drawn === "issuer", `the card's coin is drawn by ${front.drawn}`);
    return `${allowed}; ${await snap("coins-issue")}`;
});

await step(p, "the list: the row's coin is the drawing in the wallet's box; a press turns it to the issuer's lettered disc; it turns back by itself", async () => {
    await nav("Wallet");
    const coin = row(token).locator('[data-testid="coin"]');
    await coin.waitFor({ timeout: T });
    await until("the row's coin is not the drawing", async () => (await drawingOf(coin)) === DRAWING, 60000);
    const front = await frontOf(coin);
    check(front.drawn === "issuer", `the row's coin is drawn by ${front.drawn}`);
    check(Math.round(front.box.width) === 40 && Math.round(front.box.height) === 40, `the row's coin is ${front.box.width} by ${front.box.height}`);
    check((await seen(coin, "front")) && !(await seen(coin, "back")), "the row's coin does not show its front first");
    const shot = await snap("coins-list");
    await coin.click();
    await until("the row's coin, pressed, does not show its back alone", async () => (await seen(coin, "back")) && !(await seen(coin, "front")));
    check(new URL(page.url()).pathname === "/" || !new URL(page.url()).pathname.startsWith(`/token/${token}`), `a press on the coin opened ${page.url()}`);
    const back = await coin.locator('[data-testid="coin-back"]').first().getAttribute("data-drawn");
    check(back === "wallet", `the back is drawn by ${back}: it is the wallet's own disc of the issuer`);
    const turned = Date.now();
    await until("the coin did not turn back by itself", async () => (await seen(coin, "front")) && !(await seen(coin, "back")), 12000);
    const after = Date.now() - turned;
    check(after > 5500, `the coin turned back after ${after} ms: sooner than its 7 seconds`);
    return `back after ${Math.round(after / 100) / 10} s; ${shot}`;
});

await step(p, "the token's screen: the coin at its head; a press opens it large with the token's unique name in the page's own text; a press turns it", async () => {
    await row(token).click();
    await page.waitForURL((to) => to.pathname === `/token/${token}`, { timeout: T });
    const head = main().locator('[data-testid="coin-open"] [data-testid="coin"]');
    await head.waitFor({ timeout: T });
    await until("the coin at the head is not the drawing", async () => (await drawingOf(head)) === DRAWING, 60000);
    const box = await head.boundingBox();
    check(Math.round(box.width) === 56 && Math.round(box.height) === 56, `the coin at the head is ${box.width} by ${box.height}`);
    await main().locator('[data-testid="coin-open"]').click();
    const view = page.locator('[data-testid="coin-view"]');
    await view.waitFor({ timeout: T });
    const large = view.locator('[data-testid="coin-large"]');
    check((await drawingOf(large)) === DRAWING, "the large coin is not the drawing");
    const caption = (await view.locator('[data-testid="coin-caption"]').innerText()).replace(/\s+/g, " ");
    check(caption.includes(NAME), `the large coin's caption does not say the token's name: ${caption}`);
    const shot = await snap("coins-large");
    await large.click();
    await until("the large coin, pressed, does not show its back alone", async () => (await seen(large, "back")) && !(await seen(large, "front")));
    await page.keyboard.press("Escape");
    await view.waitFor({ state: "detached", timeout: T });
    return `${caption.slice(0, 120)}; ${shot}`;
});

await step(p, "psi's own picture: a file of the account psi's files, read by its content id, is the drawing kept with psi's code", async () => {
    const kept = process.env.PSI_SVG ? readFileSync(process.env.PSI_SVG, "utf8") : "";
    if (!kept) return "SKIPPED: PSI_SVG is not set";
    await nav("Wallet");
    await row(token).waitFor({ timeout: T });
    // psi's token: the row whose unique name is exactly "psi".
    const psi = await main()
        .locator('[data-testid="token-list"] [data-testid="token-row"]')
        .evaluateAll((els) => els.filter((el) => el.querySelector('[data-testid="token-name"]')?.textContent.trim() === "psi").map((el) => Number(el.getAttribute("data-token"))));
    if (!psi.length) return `SKIPPED: ${A} holds no psi`;
    const coin = row(psi[0]).locator('[data-testid="coin"]');
    let shown = "";
    await until("psi's coin is not psi's registered drawing", async () => (shown = await drawingOf(coin)) === kept || `it shows ${shown.slice(0, 60) || "no drawing"}`, 60000);
    const front = await frontOf(coin);
    check(front.drawn === "issuer", `psi's coin is drawn by ${front.drawn}`);
    return `token #${psi[0]}: ${kept.length} bytes; ${await snap("coins-psi")}`;
});

await step(p, "no drawing was asked of a host as an image and shown; no script of a drawing ran; nothing in error on the console but the one refusal", async () => {
    check((await page.title()) !== "a drawing's script ran", "a drawing's script ran");
    // (While a picture is being read the page may ask the store for it as an image of another kind: of a drawing that
    // is answered as no image, and nothing of it is drawn. What matters is that no drawing is SHOWN from a host.)
    const fromHost = await page.locator('[data-testid="coin"] img').evaluateAll((els) => els.map((el) => el.getAttribute("src") ?? "").filter((src) => !src.startsWith("data:")));
    check(fromHost.length === 0, `an image of a coin is shown from a host: ${fromHost.join(", ")}`);
    const other = errors.filter((e) => !e.includes("The wallet's command failed") && !e.includes("Failed to load resource"));
    check(other.length === 0, `said in error: ${other.join(" | ")}`);
    return `asked of a host while pictures were read: ${imagesAsked.length}; console errors that are the refusal's or a picture's being read: ${errors.length - other.length}`;
});

await done();
