// key-roots-terminal.mjs <alice> <bob>: the key roots in a TERMINAL, after key-roots.mjs (the browser walk), with the
// two accounts that walk made and printed. `bob` has a note `alice` sealed in the browser to the key bob PUBLISHED in
// notes-x (the per-app keys: it rode his first ordinary transaction there, a note to himself, which is in his
// inbox too).
//   CLPSI=<clpsi> CLPSI_VAULT_WASM=<vault.wasm> PSIBASE_HOST=<the chain> PSIBASE_PORT=<its TLS port> PLAYWRIGHT_CORE=<…> CHROME=<…>
//   NODE_EXTRA_CA_CERTS=<the scratch CA> node key-roots-terminal.mjs <alice> <bob>   (the chain: https on loopback only)
// What is shown:
//   0. THE TERMINAL'S VAULT IS LOCKED (KeyRoots/APP-KEYS-DESIGN.md, section 3A): its password is given on standard
//      input; locked, it takes bob's sign-in in and no more (the terminal does not act as bob, the locked vault does
//      not name him, a program that is not clpsi is answered nothing), and the unlock names him. THE VAULT
//      PROCESS'S OWN GATE is seen here from outside: clpsi's sign-in screen asks the process for the names of its
//      keys with no check of clpsi's own before it, and locked it lists nobody (unlocked, it lists bob);
//   1. bob signs a terminal in through the browser: clpsi's OWN sign-in screen (headless), the Vault's cli-login page
//      in a browser where bob is signed in, bob's passkey asked anew. The page says what is handed over. The record
//      (HPKE-sealed to the terminal's one-time key, version 3) carries bob's signing key and bob's VAULT SECRET
//      (KeyRoots/APP-KEYS-DESIGN.md, section 3): what the key roots, the app-keys master and every app's sealed
//      data come from;
//   2. the terminal's home holds one file of the account, its signing key: the secret and what is made of it are
//      in the vault process's memory and in no file; nothing gives them out;
//   3. `clpsi call notes-x inbox` opens the note sealed in the browser to bob's PUBLISHED key (app_decap, answered
//      by the terminal's vault from the master); the terminal says the same key in notes-x as the browser; notes-y
//      in the terminal cannot open the note;
//      and a note sealed to bob's FIRST-CONTACT key in notes-y (an app where he has published nothing) opens in
//      the terminal's notes-y and not in its notes-x;
//   4. a text signed in the terminal is bob's when alice checks it in the browser's notes-x, and not in notes-y;
//      and a note sealed in the terminal opens in alice's browser;
//      and AN APP'S OWN SEALED DATA crosses both ways: what the browser's Vault seals for notes-x (a page's `seal`)
//      opens in the terminal's notes-x (`app_open`, the terminal's vault), and what the terminal seals (`app_seal`)
//      opens in the browser; another app, another name and another account open neither;
//   5. the apps' terminal view (`clpsi open notes-x`) shows the key and the note;
//   6. with the vault process stopped the roots are gone: the passphrase unlocks the signing key and nothing more,
//      and the plugin is told `vault-locked`, to sign in through the browser again.
// Prints PASS/FAIL lines; exit 1 if any FAIL.
import { execFile, execFileSync, spawn } from "node:child_process";
import crypto from "node:crypto";
import fs from "node:fs";
import net from "node:net";
import os from "node:os";
import path from "node:path";
import { HOST, PORT, known, launch, newDevice, signIn, signUp, openApp, dockAccount, testName, until } from "./walk-lib.mjs";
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
        // (Alice's note among what he reads: his own note to himself is there too.)
        const shown = await until("the opened note", async () => {
            await f.locator("#read").click();
            await settled(f, "inbox-status", "Reading…");
            return (await f.locator("#inbox li.opened").allInnerTexts()).find((line) => line.startsWith(`${alice}: `));
        }, 60000, 2000);
        NOTE = shown.slice(alice.length + 2);
        keyBX = await f.locator("body").getAttribute("data-key");
        return `dock says ${await dockAccount(D)}; shows "${shown}"`;
    });
    await step(`${alice} is signed in in another`, async () => `dock says ${(await signIn(A, alice), await dockAccount(A))}`);
    const home = fs.mkdtempSync(path.join(os.tmpdir(), "key-roots-clpsi-"));
    const env = { ...process.env, CLPSI_HOME: home, CLPSI_PASSPHRASE: "walk", CLPSI_PASSPHRASE_STORE: "file", CLPSI_NO_BROWSER: "1" };
    // (The chain listens with TLS on loopback: clpsi is told the scratch CA's directory, the one that holds the
    // ca.pem node is given by NODE_EXTRA_CA_CERTS.)
    const node = ["-a", `https://${HOST}:${PORT}`, ...(process.env.NODE_EXTRA_CA_CERTS ? ["--ca", path.dirname(process.env.NODE_EXTRA_CA_CERTS)] : [])];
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
    /** One clpsi command with one line on its standard input (the vault's password: never an argument, never a variable). */
    const clpsiWith = (line, args) =>
        new Promise((done) => {
            const child = execFile(CLPSI, [...node, ...args], { env, timeout: 90000 }, (error, out, err) => done({ code: error ? (error.code ?? 1) : 0, out, err }));
            child.stdin.end(`${line}\n`);
        });
    const VAULT_PASSWORD = "the walk's vault password";
    let sealedX = "";
    try {
        /**
         * An account's sign-in through the browser (bob's, in his browser D, unless said), whole: clpsi's own sign-in screen (nobody at it), the Vault's page, the
         * passkey. What the page said, what the terminal's tab said.
         */
        const throughTheBrowser = async (who = bob, device = D) => {
            const linkFile = path.join(home, "link.txt");
            if (fs.existsSync(linkFile)) fs.unlinkSync(linkFile);
            const child = spawn(CLPSI, [...node, "open", "--headless", "--size", "120x30", "--keys", `until:Create_an_account Enter until:Sign_in_with_your_browser Enter until:Which_account text:${who} Enter until:Type_it_there dump wait:15000 dump wait:15000 dump wait:15000 dump wait:90000`], {
                env: { ...env, CLPSI_SIGNIN_LINK_FILE: linkFile },
                stdio: ["ignore", "pipe", "pipe"],
            });
            let screens = "";
            child.stdout.on("data", (d) => (screens += d));
            child.stderr.on("data", (d) => (screens += d));
            try {
                // The terminal was told the account, and shows its link and, under it, ITS code for that account
                // (the same two lines it writes for whoever cannot read the screen).
                const [link, code] = await until("the terminal's link and code", () => (fs.existsSync(linkFile) && fs.readFileSync(linkFile, "utf8").split("\n").length >= 3 ? fs.readFileSync(linkFile, "utf8").split("\n") : undefined), 60000);
                if (!/^[2-9A-HJKMNP-Z]{4}-[2-9A-HJKMNP-Z]{4}-[2-9A-HJKMNP-Z]{4}$/.test(code)) throw new Error(`the terminal's code: ${code}`);
                // (The link is the terminal's own, for the network's https: opened as it is written.)
                const page = device.page;
                await page.goto("about:blank");
                await page.goto(link);
                await page.waitForURL((u) => u.host === `vault.${HOST}:${PORT}` && u.pathname === "/cli-login.html", { timeout: 30000 });
                await page.waitForSelector("#cl-name:not([hidden])", { timeout: 30000 });
                await page.fill("#cl-name", who);
                // The page asks for the terminal's code BEFORE the passkey, and seals only to the key whose code it is.
                await page.fill("#cl-code", code);
                const what = ((await page.textContent("#cl-what")) ?? "").replace(/\s+/g, " ");
                if (!what.includes(`act as ${who}`) || !what.includes(`read everything sealed to ${who} on this network, in every app, including apps you have not opened yet`) || !what.includes(`It is handed your passkey's secret for ${who}`) || !what.includes("your wallets could be derived from that secret") || !what.includes("it is gone when that vault stops or you sign the terminal out.") || what.includes("does not get your wallets")) throw new Error(`the page says: ${what}`);
                // Approved with the passkey (and, for a passkey that carries no secret of its own, the password the
                // password manager keeps). The page tells the terminal in a new tab: at once where the browser lets
                // it, else by its button ("One more step").
                let tab;
                device.context.once("page", (opened) => (tab = opened));
                await page.click("#cl-approve");
                let typed = false, pressed = false, refusal = "";
                await until("the page to tell the terminal", async () => {
                    if (tab) return true;
                    const shown = (id) => page.locator(`#${id}:not([hidden])`).isVisible().catch(() => false);
                    if (await shown("notice")) return (refusal = (await page.locator("#notice").innerText()).slice(0, 300));
                    if (!typed && (await shown("view-password")) && known(who)?.password) {
                        await page.fill("#pw-input", known(who).password);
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
                await tab.close();
                // The terminal's own verdict: it acts as the account now, or its screen says why it does not.
                await until("the terminal's verdict", async () => (screens.includes("does NOT act as") || (await clpsi(["whoami"])).out.includes(who) ? true : undefined), 40000).catch((e) => {
                    console.log(screens.split("----").slice(-2).join("----").split("\n").filter((l) => l.trim()).map((l) => `      | ${l.trimEnd()}`).join("\n"));
                    throw e;
                });
                return { what, said, screen: screens.replace(/\s+/g, " ") };
            } finally {
                child.kill();
            }
        };
        const foreign = () =>
            // A program that is not clpsi opens the vault's socket itself (this walk's node). A vault that looks at
            // its peer answers at once, unasked; one that does not waits for a request, and is then sent one.
            new Promise((done) => {
                const socket = net.connect(path.join(home, "vault.sock"));
                let got = Buffer.alloc(0);
                const end = () => done(got.toString("latin1"));
                const ask = setTimeout(() => socket.write(Buffer.from([4, 0, 0, 0, 0, 0, 0, 0]), () => {}), 1000);
                socket.on("data", (d) => (got = Buffer.concat([got, d])));
                socket.on("close", () => (clearTimeout(ask), end()));
                socket.on("error", () => {});
                setTimeout(() => socket.destroy(), 4000);
            });
        /** clpsi's own sign-in screen (nobody at it), as text: where it lists the keys its vault has. */
        const signInScreen = async () => {
            const r = await clpsi(["open", "--headless", "--size", "120x30", "--keys", "until:Create_an_account Enter until:Sign_in_with_your_browser dump"]);
            if (!r.out.includes("Sign in with your browser")) throw new Error(`the sign-in screen: ${(r.out || r.err).slice(-400)}`);
            return r.out;
        };
        await step("the terminal's vault is given its password on standard input (clpsi keeps it nowhere) and locked again; LOCKED it names no account and answers a program that is not clpsi nothing", async () => {
            const set = await clpsiWith(VAULT_PASSWORD, ["vault", "unlock", "--password-stdin"]);
            if (set.code !== 0 || !set.err.includes("While unlocked, other programs you run can ask this vault to open sealed data.")) throw new Error(`unlock: ${(set.err || set.out).slice(0, 300)}`);
            const locked = await clpsi(["vault", "lock"]);
            const status = (await clpsi(["vault", "status"])).out;
            if (locked.code !== 0 || !/\nlocked \(0 taken in while locked\)/.test(status)) throw new Error(`status: ${status}`);
            const lockFile = fs.readFileSync(path.join(home, "vault.lock"), "utf8");
            if (lockFile.includes(VAULT_PASSWORD) || !/"kdf": "scrypt"/.test(lockFile) || !/"logN": 17/.test(lockFile)) throw new Error(`vault.lock: ${lockFile}`);
            const answer = await foreign();
            if (!answer.includes("the vault process answers clpsi only")) throw new Error(`a program that is not clpsi was answered: ${JSON.stringify(answer.slice(0, 200))}`);
            return `status: "${status.trim().split("\n").slice(-1)[0]}"; vault.lock holds no password (scrypt, N = 2^17); a foreign program: "${answer.replace(/[^ -~]/g, "").slice(0, 60)}"`;
        });
        await step(`LOCKED: ${bob}'s sign-in through the browser is TAKEN IN and no more: the terminal does not act as ${bob}, nothing of his is answered, the locked vault does not name him; the UNLOCK names him`, async () => {
            const { said, screen } = await throughTheBrowser();
            if (!said.includes("did not sign the terminal in")) throw new Error(`the terminal's tab says: ${said.slice(0, 200)}`);
            if (!screen.includes(`does NOT act as ${bob} yet: its vault is locked`)) throw new Error(`the terminal says: ${screen.slice(-400)}`);
            const who = (await clpsi(["whoami"])).out + (await clpsi(["whoami"])).err;
            if (who.includes(bob)) throw new Error(`whoami: ${who.slice(0, 160)}`);
            if (!fs.existsSync(path.join(home, "keys", `${bob}.key`))) throw new Error("the signing key was not taken in");
            const status = (await clpsi(["vault", "status"])).out;
            if (!/\nlocked \(1 taken in while locked\)/.test(status) || status.includes(bob)) throw new Error(`status: ${status}`);
            const login = await clpsi(["login", bob]);
            if (login.code === 0 || !(login.err + login.out).includes("the vault is locked")) throw new Error(`login while locked: ${(login.err || login.out).slice(0, 300)}`);
            // THE PROCESS'S OWN GATE: clpsi's sign-in screen lists the vault's keys by asking the process (`names`),
            // with no check of its own first. Locked, the process refuses, and the screen lists nobody.
            const lockedScreen = await signInScreen();
            if (lockedScreen.includes(bob)) throw new Error(`the sign-in screen of a terminal whose vault is locked names ${bob}: ${lockedScreen.slice(0, 600)}`);
            const wrong = await clpsiWith("not the password", ["vault", "unlock", "--password-stdin"]);
            if (wrong.code === 0 || !wrong.err.includes("that is not the vault's password")) throw new Error(`a wrong password: ${(wrong.err || wrong.out).slice(0, 200)}`);
            const unlocked = await clpsiWith(VAULT_PASSWORD, ["vault", "unlock", "--password-stdin"]);
            if (unlocked.code !== 0 || !unlocked.err.includes(`keys were taken in for the account ${bob}`)) throw new Error(`the unlock says: ${(unlocked.err || unlocked.out).slice(0, 300)}`);
            // (And the same screen DOES list him once the vault is unlocked: the check above looked at the right screen.)
            const openScreen = await signInScreen();
            if (!openScreen.includes(bob)) throw new Error(`unlocked, the sign-in screen does not list ${bob}: ${openScreen.slice(0, 600)}`);
            return `tab: "${said.slice(0, 44)}…"; terminal: "…${screen.slice(screen.indexOf("does NOT act"), screen.indexOf("does NOT act") + 60)}…"; whoami names nobody; locked status: 1 taken in, no name; the sign-in screen lists nobody locked and ${bob} unlocked; unlock: "${unlocked.err.trim().split("\n")[0].slice(7, 110)}…"`;
        });
        await step(`${bob} signs a TERMINAL in through the browser, its vault UNLOCKED: clpsi's own sign-in screen, the Vault's page in the browser, the passkey asked anew`, async () => {
            const { what, said } = await throughTheBrowser();
            if (!said.includes(`signed in as ${bob}`)) throw new Error(`the terminal's tab says: ${said.slice(0, 200)}`);
            const who = await until("the terminal to be signed in", async () => ((await clpsi(["whoami"])).out.includes(bob) ? "yes" : undefined), 40000);
            return `the page said what is handed over ("…${what.slice(-74)}"); the terminal's tab: "${said.slice(0, 60)}"; whoami: ${who}`;
        });
        await step("the terminal's home holds ONE file of the account, its signing key: the key roots are in the vault process's memory and in no file", async () => {
            const files = fs.readdirSync(path.join(home, "keys")).sort();
            if (files.join(",") !== `${bob}.key`) throw new Error(files.join(","));
            // Every file of the clpsi home, whatever it is: none is of key roots, none names them.
            const all = [];
            const walk = (dir) => {
                for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
                    const full = path.join(dir, entry.name);
                    if (entry.isDirectory()) walk(full);
                    else if (entry.isFile()) all.push(full);
                }
            };
            walk(home);
            for (const file of all) {
                const text = fs.readFileSync(file).toString("latin1");
                if (/\.roots$/.test(file) || text.includes("psibase-key-roots") || text.includes('"enc"') || text.includes('"master"') || text.includes('"secret"') || text.includes("public_roots")) throw new Error(`${path.relative(home, file)} is of key roots`);
            }
            // `clpsi key export` gives a SIGNING key out; there is no way to have the roots out.
            // And that one only with the VAULT's password, given for this export, though the vault is unlocked.
            const unasked = await clpsi(["key", "export", bob]);
            if (unasked.code === 0 || /PRIVATE KEY|^[5KL][1-9A-HJ-NP-Za-km-z]{50,51}$/m.test(unasked.out + unasked.err)) throw new Error(`an export with no vault password: ${(unasked.out + unasked.err).slice(0, 80)}`);
            const exported = await clpsiWith(VAULT_PASSWORD, ["key", "export", bob, "--password-stdin"]);
            if (exported.code !== 0 || !exported.out.trim()) throw new Error(`the export with the vault's password: ${exported.err.trim().slice(0, 200)}`);
            if (/roots/i.test(exported.out)) throw new Error("export says something of roots");
            return `keys/${files.join(", keys/")}; ${all.length} files in the terminal's home, none of key roots`;
        });
        await step(`clpsi reads the note ${alice} sealed in the BROWSER to ${bob}'s PUBLISHED key in notes-x (app_decap answered by the terminal's vault, from the master it was handed)`, async () => {
            const inbox = await call("notes-x", "inbox");
            const note = inbox.find((n) => n.text === NOTE);
            if (!note || !note.opened || note.from !== alice) throw new Error(JSON.stringify(inbox).slice(0, 300));
            sealedX = note.sealed;
            return `clpsi call notes-x inbox: ${inbox.length} note(s); "${note.from}: ${note.text}"`;
        });
        await step("the terminal says the SAME key in notes-x as the browser's two devices (the one that is published), and publishes nothing itself", async () => {
            const mine = await call("notes-x", "mine");
            if (String(mine.key).toLowerCase() !== String(keyBX).toLowerCase() || mine.state !== 1) throw new Error(`${mine.key} against ${keyBX}`);
            // (4: this client publishes no key. An account's keys are published from a browser.)
            if (mine.published !== 4) throw new Error(`published ${mine.published}`);
            return `${String(mine.key).slice(0, 16).toLowerCase()}…`;
        });
        await step("notes-y in the terminal cannot open it (the same account, the same vault process, the same bytes)", async () => {
            const said = await refused("notes-y", "open_given", { sealed: sealedX });
            if (!said.includes("not sealed to a key of yours in this app")) throw new Error(said);
            const again = await call("notes-x", "open_given", { sealed: sealedX });
            if (again !== NOTE) throw new Error(`notes-x gave ${again}`);
            return `notes-y: "${said.slice(0, 80)}"; notes-x, given the same bytes: opened`;
        });
        await step(`FIRST CONTACT in the terminal: ${alice} seals to ${bob} in notes-y, where he has published no key of the app's; the TERMINAL opens it, and notes-x there does not`, async () => {
            const f = await openApp(A, "notes-y", { ready });
            const words = `first contact, ${Date.now()}`;
            await f.locator("#to").fill(bob);
            await f.locator("#text").fill(words);
            await f.locator("#seal-button").click();
            const said = await settled(f, "sent", "Sealing…");
            const sealed = await f.locator("#sealed").inputValue();
            if (!/^Sealed to their first-contact key/.test(said) || sealed.length < 2 * 49) throw new Error(`alice's notes-y said "${said}"`);
            const opened = await call("notes-y", "open_given", { sealed });
            if (opened !== words) throw new Error(`notes-y in the terminal gave ${opened}`);
            const other = await refused("notes-x", "open_given", { sealed });
            if (!other.includes("not sealed to a key of yours in this app")) throw new Error(other);
            return `notes-y: "${opened}"; notes-x: "${other.slice(0, 70)}"`;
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
        await step(`AN APP'S OWN SEALED DATA: what ${bob}'s BROWSER vault seals for notes-x opens in the TERMINAL's notes-x, and what the terminal's vault seals opens in the browser; another app, another name and another account open neither`, async () => {
            // The browser's side is a page's own call (common-lib `clientPlugin().seal` / `unseal`: the supervisor's
            // frame decides the app from the page's origin, the browser's Vault seals). The terminal's side is the
            // app's plugin asking the cli supervisor (`app_seal` / `app_open`), which asks the terminal's vault.
            const inPage = (frame, action, hex, as) =>
                frame.evaluate(
                    async ([action, name, hex, as]) => {
                        const { clientPlugin } = await import("/common/common-lib.js");
                        const bytes = Uint8Array.from(hex.match(/../g) ?? [], (b) => parseInt(b, 16));
                        const out = await clientPlugin()[action](name, bytes, as);
                        return Array.from(out, (b) => b.toString(16).padStart(2, "0")).join("");
                    },
                    [action, "walk-kept", hex, as],
                );
            const hexOf = (words) => Buffer.from(words, "utf8").toString("hex");
            const fromBrowser = `kept in the browser, ${Date.now()}`;
            const fromTerminal = `kept in the terminal, ${Date.now()}`;
            const f = await openApp(D, "notes-x", { ready });
            // 1. Sealed in the browser, opened in the terminal.
            const sealedB = await inPage(f, "seal", hexOf(fromBrowser), bob);
            if (sealedB.includes(hexOf(fromBrowser))) throw new Error("the browser's sealed bytes hold the text in clear");
            const openedT = await call("notes-x", "open_kept", { name: "walk-kept", sealed: sealedB });
            if (openedT !== fromBrowser) throw new Error(`the terminal opened ${JSON.stringify(openedT)}`);
            // 2. Sealed in the terminal, opened in the browser.
            const sealedT = String(await call("notes-x", "keep_sealed", { name: "walk-kept", text: fromTerminal })).toLowerCase();
            if (sealedT.includes(hexOf(fromTerminal))) throw new Error("the terminal's sealed bytes hold the text in clear");
            const openedB = Buffer.from(await inPage(f, "unseal", sealedT, bob), "hex").toString("utf8");
            if (openedB !== fromTerminal) throw new Error(`the browser opened ${JSON.stringify(openedB)}`);
            // 3. Nobody else's: another app in the terminal, another name there, and ${alice}'s browser.
            const otherApp = await refused("notes-y", "open_kept", { name: "walk-kept", sealed: sealedB });
            const otherName = await refused("notes-x", "open_kept", { name: "walk-other", sealed: sealedB });
            for (const [what, said] of [["notes-y", otherApp], ["another name", otherName]]) if (said.includes(fromBrowser)) throw new Error(`${what} was told the text: ${said.slice(0, 200)}`);
            const fa = await openApp(A, "notes-x", { ready });
            const byAlice = await inPage(fa, "unseal", sealedT, alice).then((hex) => `OPENED ${hex}`, (e) => String(e.message ?? e).split("\n")[0]);
            if (byAlice.startsWith("OPENED")) throw new Error(`${alice}'s browser opened what the terminal sealed for ${bob}`);
            return `browser -> terminal: "${openedT}"; terminal -> browser: "${openedB}"; notes-y: "${otherApp.slice(0, 70)}…"; another name: "${otherName.slice(0, 50)}…"; ${alice}'s browser: "${byAlice.slice(0, 70)}"`;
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
        await step("the vault process stopped: the roots are gone with it. The next one starts LOCKED and answers nothing; unlocked with the vault's password, the passphrase opens the signing key again and the roots do NOT come back: the plugin is told `vault-locked`, to sign in through the browser again; no file of them appeared", async () => {
            await clpsi(["vault", "stop"]);
            const locked = await clpsi(["call", "notes-x", "inbox", "{}"]);
            if (locked.code === 0 || !(locked.err + locked.out).includes("the vault is locked")) throw new Error(`a new vault process answered: ${(locked.err || locked.out).slice(-300)}`);
            const unlocked = await clpsiWith(VAULT_PASSWORD, ["vault", "unlock", "--password-stdin"]);
            if (unlocked.code !== 0) throw new Error(`unlock: ${unlocked.err.slice(0, 200)}`);
            // (With the passphrase in the environment: it unlocks the key's file, and that is all it can do.)
            const r = await new Promise((done) => execFile(CLPSI, [...node, "call", "notes-x", "inbox", "{}"], { env, timeout: 60000 }, (error, out, err) => done({ code: error ? 1 : 0, text: (err || out).trim() })));
            if (r.code === 0 || !r.text.includes("vault-locked") || !r.text.includes("does not hold the key roots") || !r.text.includes("through the browser")) throw new Error(r.text.slice(-300));
            const who = (await clpsi(["whoami"])).out;
            if (!who.includes(bob)) throw new Error(`whoami: ${who.slice(0, 120)}`);
            const files = fs.readdirSync(path.join(home, "keys")).sort();
            if (files.join(",") !== `${bob}.key`) throw new Error(files.join(","));
            return `"${r.text.split("\n").slice(-1)[0].slice(0, 130)}…"; still signed in as ${bob}; keys/${files.join(",")}`;
        });
        // THE OLDER KEY ROOTS OF ANOTHER PASSKEY, AS HOME SHOWS THEM (KeyRoots/APP-KEYS-DESIGN.md: the row with no app's
        // name). A NEW account, before its first transaction, signs this terminal in; with the signing key the terminal
        // was handed, the walk publishes for the account a pair of roots that NO passkey of this walk makes (the
        // directory takes a first pair from the account itself and never writes over it). The account's first
        // ordinary transaction in the browser then finds a pair that is not its vault's.
        const carol = testName("krca");
        const E = await newDevice(browser, { label: "E (carol: a new account whose published roots are another passkey's)" });
        const otherRootsRow = (device) => device.page.locator('#settings [data-key-row=""][data-key-state="other-roots"]');
        const openMe = async (device) => {
            // (The published keys are in the dock's Settings > Published keys.)
            await openSettingsAt(device.page, "keys");
            await until("the dock to hear of the account's keys", async () => ((await device.page.evaluate(() => window.__home.keyRows))?.rows ? "said" : undefined), 30000);
        };
        await step(`a NEW account ${carol} signs the terminal in before its first transaction, and a pair of key roots that is NOT its passkey's is published for it with the key the terminal holds`, async () => {
            const psibase = process.env.PSIBASE, api = process.env.PSIBASE_ARGS;
            if (!psibase || !api) throw new Error("PSIBASE (the psibase command) and PSIBASE_ARGS (how it reaches the chain) are needed");
            await signUp(E, carol);
            // (The terminal is signed out of bob first: its sign-in screen is for whoever comes next.)
            const out = await clpsi(["logout"]);
            if (out.code !== 0) throw new Error(`logout: ${(out.err || out.out).slice(0, 200)}`);
            const { said } = await throughTheBrowser(carol, E);
            if (!said.includes(`signed in as ${carol}`)) throw new Error(`the terminal's tab says: ${said.slice(0, 200)}`);
            const exported = await clpsiWith(VAULT_PASSWORD, ["key", "export", carol, "--password-stdin"]);
            if (exported.code !== 0 || !exported.out.trim()) throw new Error(`the export: ${exported.err.trim().slice(0, 200)}`);
            const keyFile = path.join(home, "carol-export.key");
            fs.writeFileSync(keyFile, exported.out, { mode: 0o600 });
            // (A root: a point of secp256k1, compressed, and 32 bytes after it. Two, of keys nobody keeps.)
            const root = () => {
                const key = crypto.createECDH("secp256k1");
                key.generateKeys();
                return Buffer.concat([key.getPublicKey(null, "compressed"), crypto.randomBytes(32)]).toString("hex");
            };
            const action = JSON.stringify([{ sender: carol, service: "key-roots", method: "set", data: { expectVersion: 0, suite: 1, encRoot: root(), sigRoot: root() } }]);
            try {
                execFileSync(psibase, ["push", ...api.split(" "), "--sign", keyFile, "-"], { input: action, encoding: "utf8", stdio: ["pipe", "pipe", "pipe"] });
            } catch (e) {
                throw new Error(`the push: ${String(e.stderr || e.message).trim().split("\n").slice(-2).join(" ").slice(0, 400)}`);
            } finally {
                fs.unlinkSync(keyFile);
            }
            return "published";
        });
        await step(`${carol}'s FIRST ordinary transaction in the browser (a note to herself in notes-x); her account's panel in Home then shows, under Published keys, that her account's key roots are NOT THIS DEVICE'S, with what that means, and nothing to press`, async () => {
            const f = await openApp(E, "notes-x", { ready });
            await f.locator("#to").fill(carol);
            await f.locator("#text").fill(`to myself ${Date.now()}`);
            await f.locator("#send-button").click();
            const sent = await settled(f, "sent", "Sealing…");
            await openMe(E);
            const row = otherRootsRow(E);
            await until("the row of the other passkey's key roots", async () => ((await row.count()) === 1 && (await row.isVisible()) ? true : undefined), 30000).catch(async (e) => {
                throw new Error(`${e.message}; the panel's rows: ${JSON.stringify(await E.page.evaluate(() => window.__home.keyRows)).slice(0, 300)}; notes-x said: ${sent}`);
            });
            const says = (await row.innerText()).replace(/\s+/g, " ");
            if (!says.includes("Your account's key roots: not this device's") || !says.includes("were not made by the passkey on this device")) throw new Error(`the row says: ${says}`);
            if ((await row.evaluate((el) => el.tagName)) === "BUTTON" || (await row.locator("button").count())) throw new Error("the row can be pressed");
            await leaveSettings(E.page);
            return `"${says.slice(0, 110)}…"`;
        });
        await step(`and ${bob}'s panel, whose published roots ARE his passkey's, has no such row`, async () => {
            await D.page.goto(`https://home.${HOST}:${PORT}/`);
            await openMe(D);
            const rows = await D.page.evaluate(() => window.__home.keyRows);
            if (await otherRootsRow(D).count()) throw new Error(`the row is shown: ${JSON.stringify(rows).slice(0, 300)}`);
            await leaveSettings(D.page);
            return `${rows.rows.length} row(s), none of another passkey's roots`;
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
