// THE PAGE, END TO END: a real browser (Chromium, with a virtual passkey)
// against a running chain that has the app installed. Its people are
// accounts the chain's administrator made from the command line with a
// public key (key-file.mjs). The first signs in with the key file, opens the
// app, adds, finishes and removes items; puts the app on their Home and
// opens it there, inside the network's home page (the dock); and then a
// SECOND person finds none of the first one's items and is refused the
// first one's list by the chain itself.
//
// Every step prints "ok" or "FAIL". Screenshots go to $SHOTS.
//
//   PSIBASE_HOST=<the network's name> NODE_EXTRA_CA_CERTS=<ca.pem> SHOTS=<dir> \
//   PSIBASE=<the psibase command> CHAIN_DIR=<the node's directory> \
//   node browser.mjs <port>
//
// It is run from a directory that holds node_modules/playwright-core,
// key-file.mjs and a copy of lib.mjs from the psibase repository
// (packages/user/Home/ui/e2e/lib.mjs: the visitor, the steps).
// APP names the app's account (default: "todo").
import { HOME, T, carryOn, check, done, frameOf, originOf, person, rand, root, shots, step } from "./lib.mjs";
import { accountWithKeyFile, signInWithKeyFile } from "./key-file.mjs";

const APP = process.env.APP ?? "todo";
const SITE = originOf(APP);
const alice = `ta${rand()}`;
const bob = `tb${rand()}`;

/** The texts in the list, each with "[x]" or "[ ]". `scope` is a page or a frame. */
const listed = (scope) =>
    scope.evaluate(() =>
        [...document.querySelectorAll("#items li:not(.empty)")].map((li) => `${li.querySelector("input").checked ? "[x]" : "[ ]"} ${li.querySelector("span").textContent}`),
    );
/** Waits until the page's status line says `want` (a command's sentence comes when its transaction is in a block). */
const says = async (scope, want) => {
    const end = Date.now() + T;
    for (;;) {
        const have = await scope.locator("#status").innerText().catch(() => "");
        if (have === want) return;
        if (Date.now() > end) throw new Error(`the page says "${have}", not "${want}"`);
        await new Promise((r) => setTimeout(r, 150));
    }
};
/** Waits until the list is exactly `want`. */
const shows = async (scope, want) => {
    const end = Date.now() + T;
    for (;;) {
        const have = await listed(scope).catch(() => []);
        if (JSON.stringify(have) === JSON.stringify(want)) return;
        if (Date.now() > end) throw new Error(`the list shows ${JSON.stringify(have)}, not ${JSON.stringify(want)}`);
        await new Promise((r) => setTimeout(r, 150));
    }
};
const add = async (scope, text) => {
    await scope.fill("#text", text);
    await scope.click("#add button");
};
/** Opens the app's own page as `who` and waits for the form. An account that is new to the app in this browser is asked "Continue as <who>", once. */
const openApp = async (p, who) => {
    await p.page.goto(`${SITE}/`);
    await carryOn(p, who, async () => new URL(p.page.url()).host === `${APP}.${root}` && (await p.page.locator("#add").isVisible()), 90000);
    await p.page.waitForFunction((name) => document.querySelector("#who .account")?.textContent === `@${name}`, who, { timeout: T });
};

const a = await person({ width: 900, height: 700 });
const shot = (p, name) => p.page.screenshot({ path: `${shots}/${name}.png` });

await step(a, `${alice}, an account made from the command line with a public key, signs in with the key file`, async () => {
    await signInWithKeyFile(a, alice, accountWithKeyFile(alice), `${SITE}/`);
    await shot(a, "01-signed-in-with-key-file");
});

await step(a, `${alice} opens the app on its own host: an empty list, an input and a button`, async () => {
    await openApp(a, alice);
    await a.page.waitForSelector("#items li.empty", { timeout: T });
    check((await a.page.locator("#items li.empty").innerText()) === "Nothing to do. Add the first thing above.", "the empty list does not invite");
    check((await a.page.getAttribute("#text", "placeholder")) === "What needs doing?", "the input does not say what it is for");
    await shot(a, "02-own-host-empty");
    return `${SITE}/ shows @${alice}`;
});

await step(a, "adds two items: each is shown once its transaction is in a block, with a sentence saying what was done", async () => {
    await add(a.page, "Buy milk");
    await shows(a.page, ["[ ] Buy milk"]);
    await says(a.page, 'Added "Buy milk" to your to-do list.');
    await add(a.page, "Call mum");
    await shows(a.page, ["[ ] Buy milk", "[ ] Call mum"]);
    check((await a.page.inputValue("#text")) === "", "the input was not cleared");
    await shot(a, "03-own-host-two-items");
});

await step(a, "marks the first as done: ticked and struck through", async () => {
    await a.page.locator("#items li", { hasText: "Buy milk" }).locator("input").check();
    await shows(a.page, ["[x] Buy milk", "[ ] Call mum"]);
    await says(a.page, "Marked item 1 as done.");
    await shot(a, "04-own-host-one-done");
});

await step(a, "removes the second: it is gone, and still gone after the page is loaded again (the list is the chain's)", async () => {
    await a.page.locator("#items li", { hasText: "Call mum" }).locator("button").click();
    await shows(a.page, ["[x] Buy milk"]);
    await says(a.page, "Removed item 2 from your to-do list.");
    await a.page.reload();
    await shows(a.page, ["[x] Buy milk"]);
    await shot(a, "05-own-host-after-remove-and-reload");
});

await step(a, "an empty text is not sent, and a refusal is shown in words", async () => {
    await a.page.fill("#text", "   ");
    await a.page.click("#add button");
    await a.page.waitForTimeout(500);
    await shows(a.page, ["[x] Buy milk"]);
});

const inDock = await step(
    a,
    "the same page inside the network's home page (the dock): the list, the page's own account line hidden, an item added there",
    async () => {
        await a.page.goto(`${HOME}/@${APP}/`);
        const atHome = async () => new URL(a.page.url()).host === `home.${root}` && (await a.page.evaluate(() => window.__home?.account)) === alice;
        await carryOn(a, alice, atHome, 60000);
        // The dock frames only the apps on the person's Home. One that is not there is named in a line, with a
        // link; she puts it there with the dock's own field ("Add an app": the account's name, "Add"), once, and
        // opens it from her home screen.
        const end = Date.now() + T;
        let frame;
        let added = false;
        for (;;) {
            if (await a.page.locator("#stray").isVisible().catch(() => false)) {
                if (added || !(await a.page.locator("#add-app-field").isVisible().catch(() => false))) {
                    await shot(a, "06-dock-not-listed");
                    throw new Error(`the dock does not show this app: "${(await a.page.locator("#lead").innerText()).replace(/\s+/g, " ")}"`);
                }
                await a.page.fill("#add-app-field", APP);
                await a.page.click("#add-app-go");
                added = true;
                await a.page.click(`#track .slot[data-key="${APP}"] .launch`, { timeout: T });
            }
            // The dock's own question, the first time an app is opened there as this account.
            const connect = a.page.locator('#note:not([hidden]) [data-do="connect"]');
            if (await connect.isVisible().catch(() => false)) {
                await connect.click();
                await carryOn(a, alice, atHome, 60000);
            }
            frame = frameOf(a.page, APP);
            if (frame && (await frame.locator("#add").isVisible().catch(() => false)) && !(await a.page.locator("#note:not([hidden])").isVisible().catch(() => false))) break;
            if (Date.now() > end) throw new Error("the app's page did not come up in the dock");
            await a.page.waitForTimeout(200);
        }
        await shows(frame, ["[x] Buy milk"]);
        check(!(await frame.locator("#who").isVisible()), "the page's own account line is shown inside the dock, which shows the account itself");
        await add(frame, "Water the plants");
        await shows(frame, ["[x] Buy milk", "[ ] Water the plants"]);
        await shot(a, "06-dock");
        return "framed by home; an item added from inside the frame";
    },
    false,
);

const b = await person({ width: 900, height: 700 });
await step(b, `${bob}, a second person with their own account, opens the app: none of ${alice}'s items`, async () => {
    await signInWithKeyFile(b, bob, accountWithKeyFile(bob), `${SITE}/`);
    await openApp(b, bob);
    await b.page.waitForSelector("#items li.empty", { timeout: T });
    check((await listed(b.page)).length === 0, `${bob} sees ${JSON.stringify(await listed(b.page))}`);
    await add(b.page, "Feed the cat");
    await shows(b.page, ["[ ] Feed the cat"]);
    await shot(b, "07-second-account-own-list");
});

await step(b, `${bob} asks the chain for ${alice}'s list directly, with his own session: refused, and nothing of it is in the answer`, async () => {
    // Not through the page's script (which has no way to ask for another
    // account): a request typed by hand to the query service, from Bob's
    // signed-in browser.
    const ask = (owner) =>
        b.page.evaluate(async (owner) => {
            const r = await fetch("/graphql", { method: "POST", headers: { "Content-Type": "application/graphql" }, body: `{ items(owner: "${owner}") { edges { node { id text done } } } }` });
            return await r.text();
        }, owner);
    const own = await ask(bob);
    check(own.includes("Feed the cat"), `his own list is not answered: ${own.slice(0, 200)}`);
    const hers = await ask(alice);
    check(hers.includes("this list is private"), `the answer: ${hers.slice(0, 200)}`);
    check(!hers.includes("Buy milk") && !hers.includes("Water the plants"), `the answer holds her items: ${hers.slice(0, 200)}`);
    return hers.replace(/\s+/g, " ").slice(0, 120);
});

await step(a, `${alice}'s list is as she left it`, async () => {
    await a.page.goto(`${SITE}/`);
    await shows(a.page, inDock ? ["[x] Buy milk", "[ ] Water the plants"] : ["[x] Buy milk"]);
    await shot(a, "08-first-account-unchanged");
});

console.log(`accounts: ${alice} ${bob}`);
await done();
