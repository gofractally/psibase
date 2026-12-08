// The web terminal (cli.<network>) end to end, in Chromium with a virtual
// passkey against a running node (../../live/demo-chain.sh). What is
// asserted is WHAT THE TERMINAL SHOWS: the text of its screen, read from
// the terminal itself (`window.__cli.text()`).
//
//   nobody signed in: the landing screen, as clpsi shows it
//   Sign in from the terminal: the browser's own round, and back
//   the wallet: the SAME cli.view.wasm clpsi loads (its hash against the
//   file on the wallet's site), the welcome claimed, a transfer signed
//   Resources (vserver), Profile, Files (upload from the browser's own
//   chooser, list, unpin)
//   an app with no terminal view is said to have none
//   ANOTHER APP'S ORIGIN that names a view is refused by the supervisor
//
//   PSIBASE_HOST=<the network's name> NODE_EXTRA_CA_CERTS=<its CA>/ca.pem \
//   PACKAGES=<build>/share/psibase/packages \
//   node terminal.mjs <port>
//
// Run from a directory that holds this file, signin-lib.mjs (of
// packages/user/Supervisor/ui/e2e) and node_modules/playwright-core.
// Every step prints "ok" or "FAIL"; the first failure ends the run.
import { execFileSync } from "node:child_process";
import crypto from "node:crypto";
import zlib from "node:zlib";

process.env.APP = "cli";
const { S, browser, carryOn, check, done, person, port, rand, root, snap, step } = await import("./signin-lib.mjs");

const CLI = `${S}://cli.${root}`;
const NAME = process.argv[3] ?? `term${rand()}`;
const T = 60000;
const p = await person("terminal", true);
const { page } = p;

/** The terminal's screen, as text. */
const screen = () => page.evaluate(() => window.__cli?.text() ?? "");
/** Waits until the screen shows `what` (a text, a pattern, or a test of the text); the screen then. */
const until = async (what, why, ms = T) => {
    const ok = (text) => (typeof what === "string" ? text.includes(what) : what instanceof RegExp ? what.test(text) : what(text));
    const end = Date.now() + ms;
    let text = "";
    for (;;) {
        text = await screen().catch(() => "");
        if (ok(text)) return text;
        if (Date.now() > end) throw new Error(`the terminal does not show ${why ?? what}:\n${text}`);
        await page.waitForTimeout(150);
    }
};
const key = (k) => page.keyboard.press(k);
const type = (text) => page.keyboard.type(text, { delay: 15 });
/**
 * A key the view takes only when it is at rest (it is reading, or sending a file's pieces, in between): pressed,
 * and pressed again if the screen has not answered in a while, as a person would.
 */
const pressUntil = async (k, what, why) => {
    for (let i = 0; ; ++i) {
        await key(k);
        try {
            return await until(what, why, 8000);
        } catch (e) {
            if (i >= 4) throw e;
        }
    }
};
const bar = async () => (await screen()).split("\n")[0];
const last = async () => (await screen()).split("\n").filter((l) => l.trim()).at(-1) ?? "";
/**
 * A file of the app's site, as the app's package put it there: the bytes in the package the chain was booted
 * from (PACKAGES: <build>/share/psibase/packages). It is what `clpsi` fetches from the site and runs
 * (../../live/both-hosts.sh holds clpsi to the same file, by the hash clpsi keeps what it ran under).
 */
const PACKAGE = { tokens: "Tokens", vserver: "VirtualServer", profiles: "Profiles", ipfs: "Ipfs", www: "Www", symbol: "Symbol", contacts: "Contacts" };
// (In the package the file is under `site/` for an app whose site is kept in Files, `data/` for one in `sites`.
// A site kept in Files carries a file that compresses as `<name>.br`, its Brotli stream, and serves it so: the
// FILE is what that decodes to, which is what a browser's fetch hands the terminal and what clpsi decodes and runs.)
const onSite = (app, file) => {
    const psi = `${process.env.PACKAGES}/${PACKAGE[app]}.psi`;
    const names = execFileSync("unzip", ["-Z1", psi], { encoding: "utf8" }).split("\n");
    const name = [`site/${app}/${file}.br`, `site/${app}/${file}`, `data/${app}/${file}`].find((n) => names.includes(n));
    if (!name) throw new Error(`${psi} has no ${file} for ${app}`);
    const bytes = execFileSync("unzip", ["-p", psi, name], { maxBuffer: 64 << 20 });
    return name.endsWith(".br") ? zlib.brotliDecompressSync(bytes) : bytes;
};
const sha = (bytes) => crypto.createHash("sha256").update(bytes).digest("hex");
/** The number of an app's card on the landing page. */
const cardOf = async (app) => {
    const text = await screen();
    const line = text.split("\n").find((l) => new RegExp(`^.? ?\\d+ {2}.*\\b${app}\\b`).test(l.trim()) || new RegExp(`\\d {2}\\S.* ${app}( |$)`).test(l));
    const n = line?.match(/(\d+) {2}/)?.[1];
    if (!n) throw new Error(`the landing page lists no ${app}:\n${text}`);
    return n;
};
/** From wherever the terminal is: the landing page, then the app's card by its number. */
const open = async (app, shows) => {
    await home();
    await key(await cardOf(app));
    await until((t) => t.split("\n")[0].includes(`clpsi  ${app}`), `${app} in front`);
    return until(shows, `${app}'s screen`);
};
const home = async () => {
    if (!(await bar()).includes("clpsi  www")) await key("F1");
    await until((t) => t.split("\n")[0].includes("clpsi  www") && /Your apps|Apps on this network/.test(t), "the landing page");
};

await step(p, "nobody signed in: the landing screen as clpsi shows it, inside clpsi's frame", async () => {
    await page.goto(`${CLI}/`);
    await page.waitForFunction(() => window.__cli?.ready === true, null, { timeout: T });
    const text = await until((t) => t.includes("Sign in") && t.includes("Create an account"), "the landing page");
    const lines = text.split("\n");
    check(/^ clpsi {2}www │ not signed in @ /.test(lines[0]) && lines[0].includes(root), `the title bar: ${lines[0]}`);
    check(text.includes("a psibase network") && text.includes("▸ Sign in") && text.includes("Create an account"), "the landing page's rows");
    check((await last()).includes("Ctrl-C leaves"), `the status bar: ${await last()}`);
    await snap(p, "landing-signed-out");
    return lines[0].trim();
});

await step(p, "Sign in, from the terminal: the browser's own round, with a passkey, and back to the terminal as that account", async () => {
    await key("Enter");
    await page.waitForSelector("#view-welcome:not([hidden])", { timeout: T });
    await page.click("#start-new:not([hidden]) #start-providers button >> nth=0");
    await carryOn(p, NAME, { host: `cli.${root}` });
    await page.waitForFunction(() => window.__cli?.ready === true, null, { timeout: T });
    const text = await until((t) => t.includes(`signed in as ${NAME}`) && t.includes("Your apps"), "the landing page, signed in");
    check((await bar()).includes(`│ ${NAME} @ ${root}`), `the title bar: ${await bar()}`);
    // No key and no token is the page's: nothing of either is in what a page can read.
    const kept = await page.evaluate(() => JSON.stringify([{ ...localStorage }, { ...sessionStorage }, document.cookie]));
    check(!/PRIVATE KEY|"token"|Bearer /i.test(kept), `the page holds a credential: ${kept.slice(0, 200)}`);
    await snap(p, "landing-signed-in");
    return text.split("\n").filter((l) => /^\s*.? ?\d {2}/.test(l)).map((l) => l.trim().replace(/\s+/g, " ")).join(" | ");
});

await step(p, "the wallet opens from its card, and its view is the file on the wallet's site, byte for byte", async () => {
    const text = await open("tokens", (t) => /PSI/.test(t) && /Balances/i.test(t));
    const ran = await page.evaluate(() => window.__cli.views.tokens);
    const site = sha(onSite("tokens", "cli.view.wasm"));
    check(ran === site, `the terminal ran ${ran}, the site serves ${site}`);
    check((await last()).includes("Esc back  F1 or ^G home  Ctrl-C leaves"), `the status bar: ${await last()}`);
    await snap(p, "wallet");
    return `sha256 ${site.slice(0, 16)}… ; ${text.split("\n").find((l) => /PSI/.test(l))?.trim().replace(/\s+/g, " ")}`;
});

await step(p, "the welcome payment is claimed from the terminal: PSI's terms accepted, then the transfer that waits (two signed transactions)", async () => {
    await key(":");
    await type("accepttoken psi");
    await key("Enter");
    await until("You accepted PSI", "PSI's terms accepted", 90000);
    await snap(p, "wallet-accepted");
    // The Waiting screen: the welcome is the one row; `a` accepts it.
    await key("2");
    await until((t) => t.includes("a accept   d decline") && /genesis/.test(t.split("\n").slice(3, -2).join("\n")), "the Waiting screen with the transfer that waits");
    await key("a");
    await until((t) => !t.includes("You accepted PSI") && /applied in block|accepted|claimed/i.test(t.split("\n").slice(-3).join("\n")), "the acceptance applied", 90000);
    await key("1");
    const text = await until((t) => /PSI +100\.0000/.test(t), "100.0000 PSI the account's own", 90000);
    await snap(p, "wallet-claimed");
    return text.split("\n").find((l) => /PSI +100\.0000/.test(l))?.trim().replace(/\s+/g, " ");
});

await step(p, "a transfer from the terminal: `:send prod 1.25 psi from the web terminal`, signed where every page's is", async () => {
    await key(":");
    await type("send prod 1.25 psi from the web terminal");
    await key("Enter");
    const text = await until(/Sent 1\.2500 PSI to @?prod/, "the receipt", 90000);
    await key("1");
    await until(/98\.7500/, "the balance after it", 60000);
    await snap(p, "wallet-sent");
    return text.split("\n").find((l) => /Sent 1\.2500/.test(l))?.trim();
});

await step(p, "F1 is the terminal's own: home, and back to the wallet as it was left; Esc at an app's top level leaves it", async () => {
    await key("F1");
    await until((t) => t.split("\n")[0].includes("clpsi  www") && t.includes("Your apps"), "the landing page");
    check((await last()).includes("F1 back to tokens"), `the status bar: ${await last()}`);
    await key("F1");
    await until((t) => t.split("\n")[0].includes("clpsi  tokens") && /98\.7500/.test(t), "the wallet again");
    await key("Escape");
    await until((t) => t.split("\n")[0].includes("clpsi  www"), "the landing page after Esc");
});

await step(p, "Resources (vserver): the account's fuel, what the network charges now, and the transfer's charge", async () => {
    const text = await open("vserver", (t) => t.includes("Your resources") && /Fuel\s+\S+ of \S+/.test(t) && t.includes("What the network charges now"));
    check(/Network\s+\S+ per /.test(text) && /CPU\s+\S+ per /.test(text) && /Storage\s+\S+ per 1\.0 KiB/.test(text), `the prices:\n${text}`);
    const charged = await until((t) => t.includes("Your last transactions"), "the statement");
    check(sha(onSite("vserver", "cli.view.wasm")) === (await page.evaluate(() => window.__cli.views.vserver)), "the view is not the site's file");
    // One real action of the resource service's own: what the fuel is kept at, saved as it is (a signed transaction).
    await key("t");
    await until("Refill when below", "the form");
    await key("Enter");
    const after = await until(/Saved {2}· {2}transaction/, "the setting saved", 90000);
    // "Fill it now" is the wallet's transfer in the resource app's transaction: it crosses apps, which needs the
    // user's confirmation, and the browser's host cannot ask for one yet (as on every page): declined, in words.
    await key("f");
    await until(/Not done: you did not approve it|Filled {2}·|Nothing to fill/, "the fill's outcome", 90000);
    await snap(p, "resources");
    return `${text.split("\n").find((l) => /Fuel /.test(l))?.trim()} ; ${after.split("\n").find((l) => /Saved/.test(l))?.trim()} ; rows of charges: ${charged.split("\n").filter((l) => /^\s+#\d+/.test(l)).length}`;
});

await step(p, "Profile: the account's profile, and a display name saved from the terminal (a signed transaction)", async () => {
    await open("profiles", (t) => t.includes("Your profile") && t.includes(`Account        ${NAME}`));
    check(sha(onSite("profiles", "cli.view.wasm")) === (await page.evaluate(() => window.__cli.views.profiles)), "the view is not the site's file");
    await key("e");
    await until("Tab the other field", "the form's keys on the status bar");
    await type("Web Terminal");
    await key("Enter");
    const text = await until((t) => /Saved {2}· {2}transaction/.test(t) && /Display name {3}Web Terminal/.test(t), "the saved name", 90000);
    await snap(p, "profile");
    return text.split("\n").find((l) => /Display name/.test(l))?.trim().replace(/\s+/g, " ");
});

await step(p, "Files (ipfs): a file from the browser's own chooser is uploaded, listed, and unpinned", async () => {
    await open("ipfs", (t) => /no files yet|Your files|↑↓ Enter open/i.test(t));
    check(sha(onSite("ipfs", "cli.view.wasm")) === (await page.evaluate(() => window.__cli.views.ipfs)), "the view is not the site's file");
    await until((t) => t.split("\n").at(-1).includes("u upload") || /u upload/.test(t), "the view's keys on the status bar");
    // The terminal's own question, in its own colour, before any chooser: who asks is said.
    const asked = await pressUntil("u", "ipfs asks for files of yours", "the terminal's own question");
    check(asked.includes("clpsi asks, for the app ipfs") && asked.includes("▶ 1. Choose files"), `the question:\n${asked}`);
    const [chooser] = await Promise.all([page.waitForEvent("filechooser", { timeout: T }), key("Enter")]);
    await chooser.setFiles([{ name: "hello.txt", mimeType: "text/plain", buffer: Buffer.from("hello from the web terminal\n".repeat(20)) }]);
    await until(/hello\.txt/, "the chosen file, before it is uploaded");
    await until(/Enter:? upload/i, "what the upload costs", 60000);
    await key("Enter");
    const listed = await until((t) => /hello\.txt/.test(t) && !/reading|ready /.test(t) && /stored|560 B|hello\.txt +\d/.test(t), "the file in the list", 120000);
    await snap(p, "files-uploaded");
    const row = listed.split("\n").find((l) => /hello\.txt/.test(l))?.trim().replace(/\s+/g, " ");
    // Unpin it: what comes back is said first, then it leaves the list.
    await until((t) => !/Uploading 1 file/.test(t), "the upload done", 120000);
    await pressUntil("x", "u: unpin", "what unpinning gives back");
    await key("u");
    await until(/"hello\.txt" left your files/, "the file gone from the list", 120000);
    return `${row} ; then unpinned`;
});

await step(p, "an app with no view for a terminal is said to have none: no silent fallback", async () => {
    await page.goto(`${CLI}/?open=accounts`);
    await page.waitForFunction(() => window.__cli?.ready === true, null, { timeout: T });
    await until("accounts has no view for a terminal", "the sentence on the terminal's own bar");
});

await step(p, "the network's home page shows the terminal among the apps of someone signed in, and the tile leads to it", async () => {
    await page.goto(`${S}://www.${root}/`);
    const tile = page.locator('[data-network-app="cli"]');
    await tile.waitFor({ state: "visible", timeout: T });
    check((await tile.getAttribute("href")) === `${CLI}/`, `the tile's address: ${await tile.getAttribute("href")}`);
    const said = (await tile.innerText()).replace(/\s+/g, " ").trim();
    check(/Terminal/.test(said), `the tile: ${said}`);
    await tile.click();
    await page.waitForFunction(() => window.__cli?.ready === true, null, { timeout: T });
    await until((t) => t.includes(`signed in as ${NAME}`), "the terminal, as the same account");
    return said;
});

await step(p, "REFUSED: a page of ANOTHER APP'S ORIGIN that names the app it is a view of is served nothing by the supervisor", async () => {
    // A page of `www` (an app's origin, signed in or not) frames the supervisor's host as every page does,
    // and asks as the terminal page does. The same page asking as itself IS served: the frame answers.
    await page.goto(`${S}://www.${root}/`);
    // (Someone signed in to the network is entered at `www` on the way: the page is asked once it has come to rest there.)
    for (let quiet = 0; quiet < 6; ) {
        const before = page.url();
        await page.waitForTimeout(500);
        quiet = page.url() === before && new URL(before).host === `www.${root}` && !new URL(before).pathname.startsWith("/common/enter") ? quiet + 1 : 0;
    }
    await page.waitForLoadState("load");
    const heard = await page.evaluate(
        ({ origin }) =>
            new Promise((resolve) => {
                const frame = document.createElement("iframe");
                frame.src = `${origin}/host.html`;
                frame.style.display = "none";
                const got = { named: [], own: [] };
                window.addEventListener("message", (event) => {
                    if (event.source !== frame.contentWindow || event.origin !== origin) return;
                    const data = event.data;
                    if (data?.type === "CLIENT_HOST_READY") {
                        const post = (channel, more) => frame.contentWindow.postMessage({ type: "CLIENT_PLUGIN_REQUEST", channel, ...more }, origin);
                        post("named", { action: "open", view: "tokens" });
                        post("named", { action: "call", id: 1, method: "figures", args: "{}" });
                        post("named", { action: "view-module", id: 2 });
                        post("own", { action: "open" });
                        post("own", { action: "view-module", id: 3 });
                        post("own", { action: "views", id: 4, apps: ["tokens", "www"] });
                        setTimeout(() => resolve(got), 6000);
                    } else if (data?.type === "CLIENT_PLUGIN_MESSAGE") got[data.channel]?.push(data.payload);
                });
                document.body.appendChild(frame);
            }),
        { origin: `${S}://supervisor.${root}` },
    );
    check(heard.named.length === 0, `the channel that named a view was answered: ${JSON.stringify(heard.named).slice(0, 300)}`);
    check(heard.own.some((m) => m.kind === "state" && m.state.service === "www"), `the page's own channel was not served: ${JSON.stringify(heard.own).slice(0, 300)}`);
    const module = heard.own.find((m) => m.kind === "view-module");
    check(module && module.ok === false, `another app's page was given a terminal view: ${JSON.stringify(module).slice(0, 200)}`);
    const views = heard.own.find((m) => m.kind === "views");
    check(views && views.apps.length === 0, `another app's page was told which apps have views: ${JSON.stringify(views)}`);
    return `named: nothing; own: ${heard.own.map((m) => m.kind).join(", ")}`;
});

await done(`account: ${NAME}`);
