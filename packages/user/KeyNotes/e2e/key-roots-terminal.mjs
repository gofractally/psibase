// key-roots-terminal.mjs <alice> <bob>: the key roots in a TERMINAL, after key-roots.mjs (the browser walk), with the
// two accounts that walk made and printed. `bob` has a note `alice` sealed to bob's key in notes-x in the browser.
//   CLPSI=<clpsi> CLPSI_VAULT_WASM=<vault.wasm> CHAT_HOST=psikeys.localhost CHAT_PORT=8480 node key-roots-terminal.mjs <alice> <bob>
// What is shown:
//   1. bob signs a terminal in through the browser: clpsi's OWN sign-in screen (headless), the Vault's cli-login page
//      in a browser where bob is signed in, bob's passkey asked anew. The page says what is handed over. The record
//      (HPKE-sealed to the terminal's one-time key) carries bob's signing key and bob's key roots;
//   2. the terminal's vault keeps them as two files, each under the passphrase; nothing gives the roots out;
//   3. `clpsi call notes-x inbox` opens the note sealed in the browser (app_decap, answered by the terminal's vault);
//      the terminal has the same key in notes-x as the browser; notes-y in the terminal cannot open the note;
//   4. a text signed in the terminal is bob's when alice checks it in the browser's notes-x, and not in notes-y;
//      and a note sealed in the terminal opens in alice's browser;
//   5. the apps' terminal view (`clpsi open notes-x`) shows the key and the note;
//   6. with the vault process stopped and no passphrase the plugin is told `vault-locked`.
// Prints PASS/FAIL lines; exit 1 if any FAIL.
import { execFile, spawn } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { HOST, PORT, known, launch, newDevice, signIn, openApp, dockAccount, until } from "./chat-lib.mjs";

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
        return say(false, what, e.message.split("\n")[0].slice(0, 600));
    }
};
const [alice, bob] = process.argv.slice(2);
const CLPSI = process.env.CLPSI;
if (!alice || !bob || !CLPSI || !process.env.CLPSI_VAULT_WASM) {
    console.log("usage: CLPSI=<clpsi> CLPSI_VAULT_WASM=<vault.wasm> node key-roots-terminal.mjs <alice> <bob>");
    process.exit(2);
}
const text = async (frame, id) => (await frame.locator(`#${id}`).innerText()).trim();
const ready = async (f) => (await f.locator("body").getAttribute("data-status").catch(() => null)) === "live" && (await f.locator("body").getAttribute("data-state").catch(() => null)) !== null;
const settled = (frame, id, working) => until(`#${id} to settle`, async () => ((await text(frame, id)) && !(await text(frame, id)).endsWith(working) ? text(frame, id) : undefined), 60000);

const browser = await launch();
const A = await newDevice(browser, { label: "A (alice)" });
const D = await newDevice(browser, { label: "D (bob, the browser that signs the terminal in)" });
const t0 = Date.now();
let NOTE = "";
let keyBX = "";
try {
    await step(`${bob} is signed in in a browser, and reads there the note ${alice} sealed in notes-x`, async () => {
        await signIn(D, bob);
        const f = await openApp(D, "notes-x", { ready });
        await f.locator("#read").click();
        const item = f.locator("#inbox li.opened").first();
        await until("the opened note", () => item.isVisible(), 60000);
        const shown = await item.innerText();
        if (!shown.startsWith(`${alice}: `)) throw new Error(`shows "${shown}"`);
        NOTE = shown.slice(alice.length + 2);
        keyBX = await f.locator("body").getAttribute("data-key");
        return `dock says ${await dockAccount(D)}; shows "${shown}"`;
    });
    await step(`${alice} is signed in in another`, async () => `dock says ${(await signIn(A, alice), await dockAccount(A))}`);
    const home = fs.mkdtempSync(path.join(os.tmpdir(), "key-roots-clpsi-"));
    const env = { ...process.env, CLPSI_HOME: home, CLPSI_PASSPHRASE: "walk", CLPSI_PASSPHRASE_STORE: "file", CLPSI_NO_BROWSER: "1" };
    const node = ["-a", `http://${HOST}:${PORT}`];
    /** One clpsi command: { code, out, err }. */
    const clpsi = (args, over = {}) =>
        new Promise((done) => execFile(CLPSI, [...node, ...args], { env: { ...env, ...over }, timeout: 90000 }, (error, out, err) => done({ code: error ? (error.code ?? 1) : 0, out, err })));
    const call = async (app, method, args = {}, over = {}) => {
        const r = await clpsi(["call", app, method, JSON.stringify(args)], over);
        if (r.code !== 0) throw new Error(`clpsi call ${app} ${method}: ${(r.err || r.out).trim().split("\n").slice(-2).join(" ").slice(0, 400)}`);
        return JSON.parse(r.out);
    };
    const refused = async (app, method, args = {}, over = {}) => {
        const r = await clpsi(["call", app, method, JSON.stringify(args)], over);
        if (r.code === 0) throw new Error(`clpsi call ${app} ${method} answered ${r.out.trim().slice(0, 200)}`);
        return (r.err || r.out).trim().split("\n").slice(-1)[0];
    };
    let sealedX = "";
    try {
        await step(`${bob} signs a TERMINAL in through the browser: clpsi's own sign-in screen, the Vault's page in the browser, the passkey asked anew`, async () => {
            const linkFile = path.join(home, "link.txt");
            const child = spawn(CLPSI, [...node, "open", "--headless", "--size", "120x30", "--keys", "until:Create_an_account Enter until:Sign_in_with_your_browser Enter until:If_it_asks_for_a_code dump wait:15000 dump wait:15000 dump wait:15000 dump wait:90000"], {
                env: { ...env, CLPSI_SIGNIN_LINK_FILE: linkFile },
                stdio: ["ignore", "pipe", "pipe"],
            });
            let screens = "";
            child.stdout.on("data", (d) => (screens += d));
            child.stderr.on("data", (d) => (screens += d));
            try {
                const link = await until("the terminal's link", () => (fs.existsSync(linkFile) && fs.readFileSync(linkFile, "utf8").split("\n").length >= 2 ? fs.readFileSync(linkFile, "utf8").split("\n")[0] : undefined), 60000);
                // (The scratch chain is plain http; the terminal writes the link for a network's https.)
                const page = D.page;
                await page.goto("about:blank");
                await page.goto(link.replace(/^https:/, "http:"));
                await page.waitForURL((u) => u.host === `vault.${HOST}:${PORT}` && u.pathname === "/cli-login.html", { timeout: 30000 });
                await page.waitForSelector("#cl-name:not([hidden])", { timeout: 30000 });
                await page.fill("#cl-name", bob);
                const what = ((await page.textContent("#cl-what")) ?? "").replace(/\s+/g, " ");
                if (!what.includes(`act as ${bob}`) || !what.includes("read what your apps sealed")) throw new Error(`the page says: ${what}`);
                // Approved with the passkey (and, for a passkey that carries no secret of its own, the password the
                // password manager keeps). The page tells the terminal in a new tab: at once where the browser lets
                // it, else by its button ("One more step").
                let tab;
                D.context.once("page", (opened) => (tab = opened));
                await page.click("#cl-approve");
                let typed = false, pressed = false, refusal = "";
                await until("the page to tell the terminal", async () => {
                    if (tab) return true;
                    const shown = (id) => page.locator(`#${id}:not([hidden])`).isVisible().catch(() => false);
                    if (await shown("notice")) return (refusal = (await page.locator("#notice").innerText()).slice(0, 300));
                    if (!typed && (await shown("view-password")) && known(bob)?.password) {
                        await page.fill("#pw-input", known(bob).password);
                        await page.locator("#pw-form button[type=submit]").click();
                        typed = true;
                    } else if (!pressed && (await shown("view-send")) && (await shown("cl-send"))) {
                        await page.click("#cl-send");
                        pressed = true;
                    }
                    return undefined;
                }, 120000);
                if (!tab) throw new Error(`the page says: ${refusal}`);
                await tab.waitForLoadState("domcontentloaded");
                const said = (await tab.locator("body").innerText()).replace(/\s+/g, " ");
                if (!said.includes(`signed in as ${bob}`)) throw new Error(`the terminal's tab says: ${said.slice(0, 200)}`);
                await tab.close();
                const who = await until("the terminal to be signed in", async () => ((await clpsi(["whoami"])).out.includes(bob) ? "yes" : undefined), 40000).catch((e) => {
                    console.log(screens.split("----").slice(-2).join("----").split("\n").filter((l) => l.trim()).map((l) => `      | ${l.trimEnd()}`).join("\n"));
                    throw e;
                });
                return `the page said what is handed over ("…${what.slice(-74)}"); the terminal's tab: "${said.slice(0, 60)}"; whoami: ${who}`;
            } finally {
                child.kill();
            }
        });
        await step("the terminal's vault holds two files of the account, each the user's alone: its signing key and its key roots, neither in the clear", async () => {
            const files = fs.readdirSync(path.join(home, "keys")).sort();
            if (files.join(",") !== `${bob}.key,${bob}.roots`) throw new Error(files.join(","));
            const roots = fs.readFileSync(path.join(home, "keys", `${bob}.roots`), "utf8");
            const file = JSON.parse(roots);
            const mode = (fs.statSync(path.join(home, "keys", `${bob}.roots`)).mode & 0o777).toString(8);
            if (file.kind !== "psibase-key-roots/1" || file.kdf !== "pbkdf2-hmac-sha256/aes-256-gcm" || file.public_roots.length !== 260 || mode !== "600") throw new Error(`${file.kind} ${file.kdf} ${mode}`);
            if (Object.keys(file).sort().join(",") !== "ciphertext,iterations,kdf,kind,nonce,public_roots,salt") throw new Error(Object.keys(file).join(","));
            // `clpsi key export` gives a SIGNING key out; there is no way to have the roots out.
            const exported = await clpsi(["key", "export", bob]);
            if (exported.out.includes(file.ciphertext.slice(0, 16))) throw new Error("export wrote the roots' file");
            return `keys/${files.join(", keys/")} (mode ${mode}); ${file.kdf}, ${file.iterations} rounds; the file names its two PUBLIC roots`;
        });
        await step(`clpsi reads the note ${alice} sealed in notes-x in the BROWSER (app_decap answered by the terminal's vault)`, async () => {
            const inbox = await call("notes-x", "inbox");
            const note = inbox.find((n) => n.text === NOTE);
            if (!note || !note.opened || note.from !== alice) throw new Error(JSON.stringify(inbox).slice(0, 300));
            sealedX = note.sealed;
            return `clpsi call notes-x inbox: ${inbox.length} note(s); "${note.from}: ${note.text}"`;
        });
        await step("the terminal has the SAME key in notes-x as the browser's two devices", async () => {
            const mine = await call("notes-x", "mine");
            if (String(mine.enc).toLowerCase() !== String(keyBX).toLowerCase() || mine.state !== 1) throw new Error(`${mine.enc} against ${keyBX}`);
            return `${String(mine.enc).slice(0, 16).toLowerCase()}…`;
        });
        await step("notes-y in the terminal cannot open it (the same account, the same vault process, the same bytes)", async () => {
            const said = await refused("notes-y", "open_given", { sealed: sealedX });
            if (!said.includes("not sealed to your key in this app")) throw new Error(said);
            const again = await call("notes-x", "open_given", { sealed: sealedX });
            if (again !== NOTE) throw new Error(`notes-x gave ${again}`);
            return `notes-y: "${said.slice(0, 80)}"; notes-x, given the same bytes: opened`;
        });
        await step(`a text ${bob} signs in the TERMINAL is ${bob}'s in the browser (${alice}'s notes-x: yes; notes-y: no)`, async () => {
            const words = "signed in a terminal";
            const signature = String(await call("notes-x", "sign", { text: words })).toLowerCase();
            if (signature.length !== 128) throw new Error(`a signature of ${signature.length / 2} bytes`);
            const check = async (frame) => {
                await frame.locator("#sign-text").fill(words);
                await frame.locator("#by").fill(bob);
                await frame.locator("#signature").fill(signature);
                await frame.locator("#verify").click();
                return settled(frame, "signed", "Checking…");
            };
            const yes = await check(await openApp(A, "notes-x", { ready }));
            const no = await check(await openApp(A, "notes-y", { ready }));
            if (!yes.startsWith("Yes") || !no.startsWith("No:")) throw new Error(`notes-x "${yes}"; notes-y "${no}"`);
            return `notes-x: "${yes}"  notes-y: "${no.slice(0, 12)}…"`;
        });
        await step(`and the other way: a note ${bob} seals in the TERMINAL to ${alice}'s key in notes-x opens in ${alice}'s browser`, async () => {
            const back = `from a terminal, ${Date.now()}`;
            const r = await clpsi(["call", "notes-x", "send", JSON.stringify({ to: alice, text: back }), "--yes"]);
            if (r.code !== 0 || JSON.parse(r.out).state !== 1) throw new Error((r.err || r.out).trim().split("\n").slice(-2).join(" ").slice(0, 400));
            const f = await openApp(A, "notes-x", { ready });
            const shown = await until("the note in the browser", async () => {
                await f.locator("#read").click();
                await settled(f, "inbox-status", "Reading…");
                const all = await f.locator("#inbox li.opened").allInnerTexts();
                return all.find((line) => line === `${bob}: ${back}`);
            }, 60000, 2000);
            return `${alice}'s notes-x shows "${shown}"`;
        });
        await step("the app's TERMINAL VIEW (clpsi open notes-x) shows the key and the note, opened", async () => {
            const r = await clpsi(["open", "notes-x", "--headless", "--size", "110x24", "--keys", `until:${`${alice}: ${NOTE}`.replace(/ /g, "_")} dump`]);
            const screen = r.out.split("----")[0];
            if (r.code !== 0 || !screen.includes(`${alice}: ${NOTE}`) || !screen.includes("Your key in notes-x: sealed to")) throw new Error((r.err || r.out).trim().split("\n").slice(-3).join(" | ").slice(0, 400));
            console.log(screen.split("\n").filter((l) => l.trim()).map((l) => `      | ${l.trimEnd()}`).join("\n"));
            return "the screen above";
        });
        await step("and of notes-y: another key, and no inbox (the app keeps none)", async () => {
            const r = await clpsi(["open", "notes-y", "--headless", "--size", "110x24", "--keys", "until:Your_key_in_notes-y dump"]);
            const screen = r.out.split("----")[0];
            const key = (name, text) => text.match(new RegExp(`Your key in ${name}: sealed to (\\S+)`))?.[1];
            const x = (await clpsi(["open", "notes-x", "--headless", "--size", "110x24", "--keys", "until:Your_key_in_notes-x dump"])).out;
            if (r.code !== 0 || !key("notes-y", screen) || key("notes-y", screen) === key("notes-x", x) || !screen.includes("This app keeps no notes")) throw new Error(screen.slice(0, 300));
            return `notes-y ${key("notes-y", screen)}; notes-x ${key("notes-x", x)}`;
        });
        await step("the vault process stopped: locked. Without the passphrase the plugin is told `vault-locked`, in words; with it the note opens again", async () => {
            await clpsi(["vault", "stop"]);
            const { CLPSI_PASSPHRASE: _, ...without } = env;
            const r = await new Promise((done) => execFile(CLPSI, [...node, "call", "notes-x", "inbox", "{}"], { env: without, timeout: 60000 }, (error, out, err) => done({ code: error ? 1 : 0, text: (err || out).trim() })));
            if (r.code === 0 || !r.text.includes("vault-locked") || !r.text.includes("is locked in this terminal's vault")) throw new Error(r.text.slice(-300));
            const inbox = await call("notes-x", "inbox");
            if (!inbox.some((n) => n.text === NOTE && n.opened)) throw new Error("not opened with the passphrase");
            return `"${r.text.split("\n").slice(-1)[0].slice(0, 110)}…"`;
        });
    } finally {
        await clpsi(["vault", "stop"]);
        // (The walk's own directory of this run, file by file under one made name.)
        fs.rmSync(home, { recursive: true, force: true });
    }
    console.log(`(${((Date.now() - t0) / 1000).toFixed(0)} s)`);
} finally {
    if (failed) for (const d of [A, D]) console.log(`--- ${d.label} ---\n${d.log.filter((l) => /key roots|pageerror|http 4|http 5|client host/.test(l)).slice(-25).join("\n")}`);
    await browser.close();
}
console.log(failed ? `${failed} FAILED` : "ALL PASS");
process.exit(failed ? 1 : 0);
