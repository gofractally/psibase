// coins.mjs: A TOKEN'S COIN ON THE WALLET'S PAGE (gofractally/psibase#2848, stage B), at a desk's width and at a
// phone's. A coin is drawn by the token's ISSUER'S client plugin, had by the wallet's plugin
// once and kept on the device; the page shows it only as an image. One new account, which has the psi the network
// gives a newcomer (so it accepted psi: psi is an issuer whose plugin may be asked), and creates one token of its own
// (an issuer with no plugin):
//
//   1. the list: psi's row has the coin psi's plugin drew, as an image in the wallet's box, with the wallet's own
//      name for the token beside it; the account's own token has the wallet's lettered disc;
//   2. a press on a coin TURNS it where it is: the row is not opened, nothing is loaded; the back is its issuer's
//      mark (psi's drawing; for the account's own token the wallet's own disc); it turns back BY ITSELF, about 7
//      seconds after the press;
//   3. a token's screen: the coin at its head opens it LARGE (psi's larger drawing, in a box no larger than the
//      wallet's); turned, it says who issued it and links to the issuer's own page for the token; it turns back by
//      itself; "Draw again" has the coin asked for once more and it is drawn again; Escape closes it;
//   4. psi names the account it keeps: 5 psi are deposited with psi (the wallet's own deposit page), and the row of
//      what psi holds for the account is called by PSI'S name for it, the type's number under its details only;
//   5. By issuer: the head of psi's group has psi's mark, the head of the account's own group the wallet's disc;
//   6. loaded again, the coin is there (the plugin keeps it on the device), and nothing of it is in the page's own
//      storage;
//   7. a person who asked for less motion: the coin changes side with no turn;
//   8. A PHONE'S WIDTH: the same coin in the list and large, pressed and turned, nothing wider than the window;
//   9. nothing was said in error on the page's console.
//
//   PSIBASE_HOST=<the network's name> NODE_EXTRA_CA_CERTS=<ca.pem> node coins.mjs <port>
//   HASHED_USER=1 ... node coins.mjs <port>     (the account's name is HASHED: so is the issuer of its own token)
//   WALK_BROWSER=webkit ...                     (Playwright's WebKit, which is not Safari)
//
// Run from a directory that holds node_modules/playwright-core, with the dock walk's helpers beside it
// (Home/ui/e2e/lib.mjs). NEEDS psi on the chain, with a plugin that draws (Psi of this tree). NOT WALKED HERE: who is
// asked and who is not, that a coin is asked once, the bound on what is kept, halves (the plugin's own tests,
// client-plugin/tests/coins.rs); what an image can and cannot do to the page (coin-guard.mjs); the terminal view
// (it draws no coin).
//
// THE WALLET IS WHEREVER THE NETWORK SHOWS IT (gofractally/psibase#2892): its own address is typed into the tab, and
// its page is then the tab's own document or Home's frame of the wallet. `page` is the tab answering as the wallet's
// document (Home/ui/e2e/in-home.mjs `asPage`); `p.page` is the tab itself. A load is counted wherever the wallet's
// page is loaded as a document (`wallet.loads()`), and what is said in error is heard on the whole tab: Home's page
// too, while the wallet is in it. A SIZE THAT FOLLOWS THE WINDOW (the large coin's) is measured against the window
// the wallet's page has, which in Home is the frame's and not the tab's.
import { T, carryOn, check, done, needsNewAccounts, originOf, person, root, shots, signUpAtWww, step } from "../../../Home/ui/e2e/lib.mjs";
import { appIn } from "../../../Home/ui/e2e/in-home.mjs";
import { hashedName, kindOf, readableName } from "./names.mjs";

const DESK = { width: 1280, height: 1000 };
const PHONE = { width: 390, height: 844 };
const A = process.env.HASHED_USER === "1" ? hashedName("cn") : readableName("cn");
const APP = originOf("tokens");
/** How long a turned coin shows its back (src/lib/coins.ts, BACK_MS), and how far a measured turn may be from it. */
const BACK_MS = 7000;
const EARLY = 800;
const LATE = 2500;

await needsNewAccounts("coins.mjs");
console.log(`coins.mjs on ${root}: ${kindOf(A)}`);
const p = await person(DESK);
const wallet = appIn(p.page, "tokens", root);
const page = wallet.asPage();
/** Each load of the wallet's page as a document: `loads.n`, set back to 0 after a load the walk made. */
const loads = wallet.loads();
/** What the pages said in error, the whole walk long. */
const errors = [];
/**
 * What HOME'S OWN PAGE said in error while the wallet was in it: an error whose place (the script that said it, or
 * the file that was refused) is at Home's address. It is heard on the same tab, is not the wallet's, and is counted
 * and named in the last step's result and not held against this walk.
 */
const homes = [];
const ofHome = (at) => {
    try {
        return new URL(at).host === `home.${root}`;
    } catch {
        return false;
    }
};
const listen = (which, tab) => {
    tab.on("pageerror", (e) => errors.push(`${which}: [pageerror] ${e.message.slice(0, 200)}`));
    tab.on("console", (m) => {
        if (m.type() !== "error") return;
        const at = m.location()?.url ?? "";
        (ofHome(at) ? homes : errors).push(`${which}: [console.error] ${m.text().slice(0, 200)}${at ? ` (${at})` : ""}`);
    });
};
const main = () => page.locator("main");
const until = async (what, held, ms = T) => {
    const end = Date.now() + ms;
    for (;;) {
        const said = await held();
        if (said === true) return;
        if (Date.now() > end) throw new Error(`${what}${typeof said === "string" ? `: ${said}` : ""}`);
        await page.waitForTimeout(100);
    }
};
const nav = (label) => page.locator('[data-testid="tabbar"]').getByRole("link", { name: label, exact: true }).first().click();
const fits = async (what) => {
    const over = await page.evaluate(() => document.documentElement.scrollWidth - window.innerWidth);
    check(over <= 0, `${what}: the page is ${over}px wider than the window`);
};

const LIST = 'main [data-testid="token-list"]';
const row = (id) => page.locator(`${LIST} [data-testid="token-row"][data-token="${id}"]`);
/** The rows drawn: the token and its unique name. */
const rows = () =>
    page.locator(`${LIST} [data-testid="token-row"]`).evaluateAll((els) =>
        els.map((el) => ({ id: Number(el.getAttribute("data-token")), unique: el.querySelector('[data-testid="token-name"]')?.textContent.trim() ?? "" })),
    );
/**
 * A COIN AS IT IS DRAWN: who drew each side ("issuer": an image of the issuer's drawing; "wallet": the wallet's own),
 * the drawings, its box, whether it shows its back, and that nothing of a drawing is markup of the page.
 */
const coinOf = (locator) =>
    locator.evaluate((el) => {
        // (To half a pixel: a side that was turned and is flat again is where it was, as nearly as a turn is exact.)
        const same = (a, b) => ["left", "top", "width", "height"].every((edge) => Math.abs(a[edge] - b[edge]) <= 0.5);
        const side = (name) => {
            const face = el.querySelector(`[data-testid="coin-${name}"]`);
            const image = face?.querySelector("img.coin-img");
            const src = image?.getAttribute("src") ?? "";
            const head = "data:image/svg+xml;base64,";
            return {
                drawn: face?.getAttribute("data-drawn") ?? "",
                image: image ? image.complete && image.naturalWidth > 0 : false,
                svg: src.startsWith(head) ? new TextDecoder().decode(Uint8Array.from(atob(src.slice(head.length)), (c) => c.charCodeAt(0))) : src,
                inBox: image ? same(image.getBoundingClientRect(), el.getBoundingClientRect()) : true,
            };
        };
        const box = el.getBoundingClientRect();
        return {
            front: side("front"),
            back: side("back"),
            over: el.hasAttribute("data-over"),
            pressed: el.getAttribute("aria-pressed"),
            width: Math.round(box.width * 100) / 100,
            height: Math.round(box.height * 100) / 100,
            // (The ring of a large coin is the wallet's own drawing; anything else would be an issuer's put in as markup.)
            markup: [...el.querySelectorAll("svg, script, iframe, object, embed")].filter((x) => !x.classList.contains("coin-ring")).length,
        };
    });
/** What an issuer may draw, as the wallet's plugin lets it through: an SVG of plain shapes. */
const plain = (svg, what) => {
    check(svg.startsWith("<svg"), `${what} is not an SVG drawing: ${svg.slice(0, 60)}`);
    for (const never of ["<script", "<image", "<foreignObject", "<style", "onload"]) check(!svg.includes(never), `${what} has ${never} in it`);
    // (A reference is to something of the drawing itself, as the words on a rim follow a path of it: never an address.)
    check(!/href\s*=\s*["'](?!#)/.test(svg), `${what} refers to something outside itself`);
};
/** A turned coin turns back by itself: how long after `since` it showed its front again. */
const turnedBack = async (locator, since, what) => {
    await until(`${what} did not turn back by itself`, async () => !(await coinOf(locator)).over, BACK_MS + LATE + 3000);
    const took = Date.now() - since;
    check(took >= BACK_MS - EARLY && took <= BACK_MS + LATE, `${what} turned back ${took} ms after the press, not about ${BACK_MS}`);
    return took;
};

let PSI = 0;
let OWN = 0;
let listFront = "";
let listBack = "";

await step(p, `${A} signs up and opens the wallet, its own address typed`, async () => {
    await signUpAtWww(p, A);
    // (The wallet may send a newcomer to log in: a navigation cut short is not a fault.)
    const open = () => page.goto(`${APP}/issuer`).catch(() => {});
    await open();
    const atWallet = async () => !!wallet.where();
    const up = async () => (await atWallet()) && (await page.locator("#create-name").isVisible().catch(() => false));
    const end = Date.now() + T * 3;
    while (!(await up())) {
        if (Date.now() > end) throw new Error(`the Issue page did not come up; the tab is at ${p.page.url()}`);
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
    listen("the page", p.page);
    // (Counted from here: the way in, with its sign-in and the hand-over to Home, is not a load of a page in use.)
    loads.n = 0;
});

await step(p, `${A} creates a token of its own and mints 10: a token whose issuer has no plugin`, async () => {
    const owned = () => main().locator('[data-testid="owned-token"]');
    const before = new Set(await owned().evaluateAll((els) => els.map((el) => el.getAttribute("data-token"))));
    await page.fill("#create-name", "own");
    await page.fill("#create-precision", "2");
    await page.fill("#create-max", "1000000");
    await page.getByRole("button", { name: "Create token" }).click();
    await until("the token is not listed under the tokens the account issues", async () => {
        const now = await owned().evaluateAll((els) => els.map((el) => el.getAttribute("data-token")));
        OWN = Number(now.find((t) => !before.has(t)) ?? 0);
        return OWN !== 0;
    });
    await owned().and(page.locator(`[data-token="${OWN}"]`)).getByRole("button", { name: "Mint" }).click();
    const dialog = page.getByRole("dialog");
    await dialog.locator("#amount-dialog-amount").fill("10");
    await dialog.getByRole("button", { name: "Mint", exact: true }).click();
    await dialog.waitFor({ state: "detached", timeout: T });
    await main().locator(`[data-testid="issued-row"][data-token="${OWN}"]`).getByText("10.00 of").waitFor({ timeout: T });
    return `#${OWN}`;
});

await step(p, "the list: psi's row has the coin psi's plugin drew, an image in the wallet's box with the wallet's name for it beside; the account's own token has the wallet's lettered disc", async () => {
    await nav("Wallet");
    await until("psi and the account's own token are not both listed", async () => {
        const drawn = await rows();
        PSI = drawn.find((r) => r.unique === "psi")?.id ?? 0;
        return (PSI !== 0 && drawn.some((r) => r.id === OWN)) || `listed ${drawn.map((r) => `${r.id} ${r.unique}`).join(", ")}`;
    });
    const coin = row(PSI).locator('[data-testid="coin"]');
    await until("psi's coin was not drawn by its issuer's plugin", async () => {
        const c = await coinOf(coin);
        return (c.front.drawn === "issuer" && c.front.image) || `its front is the ${c.front.drawn}'s`;
    });
    const c = await coinOf(coin);
    plain(c.front.svg, "psi's coin");
    listFront = c.front.svg;
    check(c.width === 40 && c.height === 40, `psi's coin is ${c.width} x ${c.height}, not the wallet's 40 x 40`);
    check(c.front.inBox, "the image is not its coin's box");
    check(c.markup === 0, "something of a drawing is markup of the page");
    check(!c.over && c.pressed === "false", "the coin shows its back before anybody turned it");
    check(c.back.drawn === "wallet", `the back is the ${c.back.drawn}'s before anybody turned it: it was asked for unturned`);
    check((await row(PSI).locator('[data-testid="token-name"]').innerText()).trim() === "psi", "the wallet's own name for the token is not beside its coin");
    const own = await coinOf(row(OWN).locator('[data-testid="coin"]'));
    check(own.front.drawn === "wallet" && !own.front.image, `the account's own token has a coin drawn by the ${own.front.drawn}`);
    await page.screenshot({ path: `${shots}/coins-list-desk.png`, fullPage: true });
    return `psi is #${PSI}; its drawing is ${listFront.length} characters`;
});

await step(p, "a press turns a coin where it is: the row is not opened and nothing is loaded; psi's back is psi's drawing, the own token's the wallet's disc; each turns back by itself about 7 seconds later", async () => {
    const at = page.url();
    const before = loads.n;
    const coin = row(PSI).locator('[data-testid="coin"]');
    await coin.click();
    const since = Date.now();
    await until("the coin did not turn", async () => {
        const c = await coinOf(coin);
        return (c.over && c.pressed === "true") || "not turned";
    }, 2000);
    await until("psi's back was not drawn by its issuer's plugin", async () => {
        const c = await coinOf(coin);
        return (c.back.drawn === "issuer" && c.back.image) || `its back is the ${c.back.drawn}'s`;
    }, 5000);
    // (Measured when the turn has ended: while it turns, a side is drawn in perspective.)
    await page.waitForTimeout(1000);
    const c = await coinOf(coin);
    plain(c.back.svg, "psi's back");
    listBack = c.back.svg;
    check(c.back.svg !== c.front.svg, "the back is the same drawing as the front");
    check(c.back.inBox && c.markup === 0, "the back's image is not its coin's box, or a drawing is markup");
    await page.screenshot({ path: `${shots}/coins-list-turned.png` });
    const took = await turnedBack(coin, since, "psi's coin");
    // The account's own token: no plugin to ask, so the wallet's own mark of the issuer; by the keyboard this time.
    const own = row(OWN).locator('[data-testid="coin"]');
    await own.focus();
    await page.keyboard.press("Enter");
    const sinceOwn = Date.now();
    await until("the own token's coin did not turn by Enter", async () => (await coinOf(own)).over, 2000);
    await page.waitForTimeout(1500);
    const o = await coinOf(own);
    check(o.back.drawn === "wallet" && !o.back.image, `the own token's back was drawn by the ${o.back.drawn}`);
    const tookOwn = await turnedBack(own, sinceOwn, "the own token's coin");
    check(page.url() === at, `a press on a coin opened ${page.url()}`);
    check(loads.n === before, "the page was loaded again");
    return `psi's back: ${listBack.length} characters; turned back after ${took} ms and ${tookOwn} ms`;
});

const view = () => page.locator('[data-testid="coin-view"]');
const large = () => view().locator('[data-testid="coin-large"]');
/** Opens the coin at the head of the open token's screen, large, and waits for the issuer's large drawing. */
const openLarge = async () => {
    await main().locator('[data-testid="coin-open"]').click();
    await view().waitFor({ timeout: T });
    await until("the large coin was not drawn by its issuer's plugin", async () => {
        const c = await coinOf(large());
        return (c.front.drawn === "issuer" && c.front.image) || `its front is the ${c.front.drawn}'s`;
    });
    // (The window it is in opens with a short growth of its own: measured when that has ended.)
    let was = 0;
    await until("the large coin's window did not come to rest", async () => {
        const now = (await coinOf(large())).width;
        const rests = now === was;
        was = now;
        return rests;
    });
};

await step(p, "psi's screen: the coin at its head opens it large, psi's larger drawing in a box no larger than the wallet's; turned, it says who issued it and links to the issuer's page; it turns back by itself; Draw again draws it again; Escape closes it", async () => {
    await row(PSI).locator('[data-testid="token-name"]').click();
    await page.waitForURL(`${APP}/token/${PSI}`, { timeout: T });
    const head = main().locator('[data-testid="coin-open"] [data-testid="coin"]');
    await until("the coin at the head of psi's screen was not drawn by its issuer's plugin", async () => (await coinOf(head)).front.drawn === "issuer");
    const h = await coinOf(head);
    check(h.width === 56 && h.height === 56 && h.front.inBox, `the coin at the head is ${h.width} x ${h.height}`);
    check(h.front.svg === listFront, "the coin at the head is not the list's drawing");
    await openLarge();
    const c = await coinOf(large());
    plain(c.front.svg, "psi's large coin");
    check(c.front.svg !== listFront, "the large coin is the list's drawing, not the larger one");
    check(c.width === 340 && c.height === 340 && c.front.inBox && c.markup === 0, `the large coin is ${c.width} x ${c.height}`);
    check(c.back.drawn === "wallet", "the large back was asked for before the coin was turned");
    const caption = view().locator('[data-testid="coin-caption"]');
    check((await caption.innerText()).includes("psi"), `the wallet's own name for the token is not under its coin: ${await caption.innerText()}`);
    await page.screenshot({ path: `${shots}/coins-large-front.png` });
    await large().click();
    const since = Date.now();
    await until("psi's large back was not drawn by its issuer's plugin", async () => {
        const b = await coinOf(large());
        return (b.over && b.back.drawn === "issuer" && b.back.image) || `over: ${b.over}, its back is the ${b.back.drawn}'s`;
    }, 5000);
    await page.waitForTimeout(1000);
    const b = await coinOf(large());
    plain(b.back.svg, "psi's large back");
    check(b.back.inBox && b.markup === 0, "the large back's image is not its coin's box, or a drawing is markup");
    check(b.back.svg !== listBack && b.back.svg !== b.front.svg, "the large back is not a drawing of its own");
    const said = (await caption.innerText()).replace(/\s+/g, " ");
    check(said.includes("Issued by @psi") && said.includes("Turns back by itself in 7 seconds"), `turned, the caption says: ${said}`);
    const link = view().locator('[data-testid="coin-issuer-page"]');
    const href = await link.getAttribute("href");
    check(href === `${originOf("psi")}/token/psi/terms`, `the issuer's page is ${href}`);
    check((await link.getAttribute("target")) === "_blank" && (await link.getAttribute("rel")) === "noopener noreferrer", "the issuer's page is not a link that opens apart");
    await page.screenshot({ path: `${shots}/coins-large-back.png` });
    const took = await turnedBack(large(), since, "the large coin");
    // Draw again: the coin is forgotten and asked for once more; it is drawn again.
    await view().locator('[data-testid="coin-redraw"]').click();
    await until("after Draw again the coin was not drawn again", async () => {
        const again = await coinOf(large());
        return (again.front.drawn === "issuer" && again.front.image && again.front.svg === c.front.svg) || `its front is the ${again.front.drawn}'s`;
    });
    await page.keyboard.press("Escape");
    await view().waitFor({ state: "detached", timeout: T });
    check(page.url() === `${APP}/token/${PSI}`, `at ${page.url()}`);
    return `large: ${c.front.svg.length} and ${b.back.svg.length} characters; turned back after ${took} ms`;
});

await step(p, "psi names the account it keeps: 5 psi deposited with psi are called by psi's own name for the account, and the type's number is only among the row's details", async () => {
    await page.goto(`${APP}/deposit?custodian=psi&token=${PSI}&kind=16&amount=5`);
    const button = main().getByRole("button", { name: /^Deposit 5\.0000/ });
    await button.waitFor({ timeout: 60000 });
    await button.click();
    await main().locator('[data-testid="custody-done"]').getByText("Deposited 5.0000").waitFor({ timeout: 60000 });
    await main().getByRole("link", { name: "See it in your wallet" }).click();
    await page.waitForURL(`${APP}/token/${PSI}`, { timeout: T });
    const name = main().locator('[data-testid="row-name"]').filter({ hasText: "Auction account" });
    await name.first().waitFor({ timeout: 60000 });
    const said = (await name.first().innerText()).trim();
    check(said === "Auction account", `the row is called "${said}"`);
    check(!/type|16/i.test(said), `the row's name says its type: ${said}`);
    await page.screenshot({ path: `${shots}/coins-auction-account.png`, fullPage: true });
    loads.n = 0;
    return `"${said}"`;
});

await step(p, "By issuer: the head of psi's group has psi's mark, an image in the wallet's box; the head of the account's own group has the wallet's disc", async () => {
    await nav("Wallet");
    await row(PSI).waitFor({ timeout: T });
    await main().locator('[data-testid="by-issuer"]').click();
    const group = (issuer) => page.locator(`${LIST} [data-testid="token-group"][data-issuer="${issuer}"]`);
    await group("psi").waitFor({ timeout: T });
    const mark = group("psi").locator('[data-testid="issuer-mark"]');
    await until("the head of psi's group has no mark drawn by psi's plugin", async () => (await mark.locator("img.coin-img").count()) === 1);
    const m = await mark.evaluate((el) => {
        const image = el.querySelector("img.coin-img");
        const box = el.getBoundingClientRect();
        return { width: box.width, height: box.height, inBox: JSON.stringify(image.getBoundingClientRect()) === JSON.stringify(box), src: image.getAttribute("src").length };
    });
    check(m.width === 22 && m.height === 22 && m.inBox, `psi's mark is ${m.width} x ${m.height}`);
    const own = group(A).locator('[data-testid="issuer-mark"]');
    check((await own.count()) === 1 && (await own.locator("img").count()) === 0, "the account's own group has a mark that is not the wallet's disc");
    await page.screenshot({ path: `${shots}/coins-by-issuer.png`, fullPage: true });
    await main().locator('[data-testid="by-issuer"]').click();
    await until("the list is still grouped", async () => (await page.locator(`${LIST} [data-testid="token-group"][data-issuer="psi"]`).count()) === 0);
});

await step(p, "loaded again, the coin is there, and nothing of it is in the page's own storage", async () => {
    const kept = await page.evaluate(() => {
        const of = (store) => Object.keys(store).map((key) => `${key}=${store.getItem(key)}`);
        return [...of(localStorage), ...of(sessionStorage)].filter((entry) => /svg|coin/i.test(entry)).map((entry) => entry.slice(0, 60));
    });
    check(kept.length === 0, `the page's own storage has: ${kept.join(" | ")}`);
    await page.reload();
    const coin = row(PSI).locator('[data-testid="coin"]');
    await until("psi's coin is not drawn after the page was loaded again", async () => {
        const c = await coinOf(coin).catch(() => null);
        return (c !== null && c.front.drawn === "issuer" && c.front.svg === listFront) || "not yet";
    });
    loads.n = 0;
});

await step(p, "a person who asked for less motion: the coin changes side with no turn", async () => {
    await page.emulateMedia({ reducedMotion: "reduce" });
    const coin = row(PSI).locator('[data-testid="coin"]');
    const turn = await coin.locator(".coin-turn").evaluate((el) => getComputedStyle(el).transitionDuration);
    check(turn === "0s", `the turn takes ${turn}`);
    await coin.click();
    await until("the coin did not change side", async () => (await coinOf(coin)).over, 2000);
    await coin.click();
    await until("the coin did not change back by a press", async () => !(await coinOf(coin)).over, 2000);
    await page.emulateMedia({ reducedMotion: null });
});

await step(p, "A PHONE'S WIDTH: the same coin in the list and large, pressed and turned, nothing wider than the window", async () => {
    await page.setViewportSize(PHONE);
    await page.goto(`${APP}/`);
    const coin = row(PSI).locator('[data-testid="coin"]');
    await until("psi's coin is not drawn at a phone's width", async () => {
        const c = await coinOf(coin).catch(() => null);
        return (c !== null && c.front.drawn === "issuer" && c.front.image) || "not yet";
    });
    const c = await coinOf(coin);
    // (A phone's text is 17 px: the coin is 2.5 of it.)
    check(c.width === 42.5 && c.height === 42.5 && c.front.inBox, `psi's coin is ${c.width} x ${c.height} at a phone's width`);
    await fits("the list");
    const at = page.url();
    await coin.click();
    await until("the coin did not turn at a phone's width", async () => {
        const t = await coinOf(coin);
        return (t.over && t.back.drawn === "issuer") || "not turned";
    }, 5000);
    await page.waitForTimeout(900);
    await page.screenshot({ path: `${shots}/coins-list-phone.png`, fullPage: true });
    check(page.url() === at, `a press on a coin opened ${page.url()}`);
    await coin.click();
    await until("the coin did not turn back by a press", async () => !(await coinOf(coin)).over, 2000);
    await row(PSI).locator('[data-testid="token-name"]').click();
    await page.waitForURL(`${APP}/token/${PSI}`, { timeout: T });
    await openLarge();
    const big = await coinOf(large());
    // (60 of a hundredth of the shorter side of the window the wallet's page has: the frame's, in Home.)
    const short = await page.evaluate(() => Math.min(window.innerWidth, window.innerHeight));
    const want = Math.round(Math.min(short * 0.6, 340) * 100) / 100;
    check(short <= PHONE.width, `the wallet's page has a window ${short} px on its shorter side in a tab ${PHONE.width} wide`);
    check(big.width === want && big.height === want && big.front.inBox, `the large coin is ${big.width} x ${big.height}, not ${want}`);
    await fits("the large coin");
    await large().click();
    await until("the large coin did not turn at a phone's width", async () => {
        const t = await coinOf(large());
        return (t.over && t.back.drawn === "issuer") || "not turned";
    }, 5000);
    await page.waitForTimeout(900);
    await page.screenshot({ path: `${shots}/coins-large-phone.png` });
    await fits("the large coin, turned");
    await page.keyboard.press("Escape");
    await view().waitFor({ state: "detached", timeout: T });
    return `the list's coin ${c.width} px, the large one ${big.width} px`;
});

await step(p, "nothing was said in error on the page's console", async () => {
    check(errors.length === 0, `${errors.length} said: ${errors.slice(0, 4).join(" | ")}`);
    if (!homes.length) return "";
    const kinds = new Map();
    for (const said of homes) {
        const kind = said.replace(/^[^:]+: /, "");
        kinds.set(kind, (kinds.get(kind) ?? 0) + 1);
    }
    return `HOME'S OWN PAGE said ${homes.length} in error, not the wallet's: ${[...kinds].map(([kind, n]) => `${n} x ${kind}`).join(" | ")}`;
});

await done();
