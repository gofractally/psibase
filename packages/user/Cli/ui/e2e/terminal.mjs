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
//   CHAIN_DIR=<the node's directory> \
//   node terminal.mjs <port>
//
// Run from a directory that holds this file, signin-lib.mjs (of
// packages/user/Supervisor/ui/e2e) and node_modules/playwright-core.
// Every step prints "ok" or "FAIL"; the first failure ends the run.
import { execFileSync } from "node:child_process";
import crypto from "node:crypto";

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
const bar = async () => (await screen()).split("\n")[0];
const last = async () => (await screen()).split("\n").filter((l) => l.trim()).at(-1) ?? "";
/** A file of the app's site as the node serves it (over the node's own socket: what `clpsi` fetches from the site). */
const onSite = (app, file) =>
    execFileSync("curl", ["-sS", "--fail", "--unix-socket", `${process.env.CHAIN_DIR}/socket`, `http://${app}.${root.split(":")[0]}/${file}`], { maxBuffer: 64 << 20 });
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
    const text = await until((t) => t.includes("Sign in") && /block #\d+/.test(t), "the landing page with the head block");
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

await step(p, "the welcome payment is claimed from the terminal: a signed transaction", async () => {
    await key(":");
    await type("accept psi");
    await key("Enter");
    const text = await until((t) => /100\.0000/.test(t) && !/waiting from/i.test(t.split("\n").slice(1, 6).join("\n")), "100.0000 PSI the account's own", 90000);
    await snap(p, "wallet-claimed");
    return text.split("\n").find((l) => /100\.0000/.test(l))?.trim().replace(/\s+/g, " ");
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
    // One real action: fill the fuel now.
    await key("f");
    const after = await until(/Filled {2}·|Nothing to fill/, "the fill's outcome", 90000);
    await snap(p, "resources");
    return `${text.split("\n").find((l) => /Fuel /.test(l))?.trim()} ; ${after.split("\n").find((l) => /Filled|Nothing to fill/.test(l))?.trim()} ; rows of charges: ${charged.split("\n").filter((l) => /^\s+#\d+/.test(l)).length}`;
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
    await key("u");
    // The terminal's own question, in its own colour, before any chooser: who asks is said.
    const asked = await until("ipfs asks for files of yours", "the terminal's own question");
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
    await key("x");
    await until("u: unpin", "what unpinning gives back", 60000);
    await key("u");
    await until(/"hello\.txt" left your files/, "the file gone from the list", 120000);
    return `${row} ; then unpinned`;
});

await step(p, "an app with no view for a terminal is said to have none: no silent fallback", async () => {
    await page.goto(`${CLI}/?open=accounts`);
    await page.waitForFunction(() => window.__cli?.ready === true, null, { timeout: T });
    await until("accounts has no view for a terminal", "the sentence on the terminal's own bar");
});

await step(p, "REFUSED: a page of ANOTHER APP'S ORIGIN that names the app it is a view of is served nothing by the supervisor", async () => {
    // A page of `www` (an app's origin, signed in or not) frames the supervisor's host as every page does,
    // and asks as the terminal page does. The same page asking as itself IS served: the frame answers.
    await page.goto(`${S}://www.${root}/`);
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
