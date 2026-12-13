// key-roots-terminal.mjs <alice> <bob>: the key roots in a TERMINAL, after key-roots.mjs (the browser walk), with the
// two accounts that walk made and printed. `bob` has a note `alice` sealed in the browser to the key bob PUBLISHED in
// notes-x (the per-app keys: it rode his first ordinary transaction there, a note to himself, which is in his
// inbox too).
//   CLPSI=<clpsi> CLPSI_VAULT_WASM=<vault.wasm> CHAT_HOST=psikeys.localhost CHAT_PORT=8480 node key-roots-terminal.mjs <alice> <bob>
// What is shown:
//   1. bob signs a terminal in through the browser: clpsi's OWN sign-in screen (headless), the Vault's cli-login page
//      in a browser where bob is signed in, bob's passkey asked anew. The page says what is handed over. The record
//      (HPKE-sealed to the terminal's one-time key) carries bob's signing key, bob's older key roots and bob's
//      APP-KEYS MASTER (KeyRoots/APP-KEYS-DESIGN.md, section 3): what every app's own keys come from;
//   2. the terminal's home holds one file of the account, its signing key: the roots and the master are in the
//      vault process's memory and in no file; nothing gives them out;
//   3. `clpsi call notes-x inbox` opens the note sealed in the browser to bob's PUBLISHED key (app_decap, answered
//      by the terminal's vault from the master); the terminal says the same key in notes-x as the browser; notes-y
//      in the terminal cannot open the note;
//      and a note sealed to bob's FIRST-CONTACT key in notes-y (an app where he has published nothing) opens in
//      the terminal's notes-y and not in its notes-x;
//   4. a text signed in the terminal is bob's when alice checks it in the browser's notes-x, and not in notes-y;
//      and a note sealed in the terminal opens in alice's browser;
//   5. the apps' terminal view (`clpsi open notes-x`) shows the key and the note;
//   6. with the vault process stopped the roots are gone: the passphrase unlocks the signing key and nothing more,
//      and the plugin is told `vault-locked`, to sign in through the browser again.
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
            const child = spawn(CLPSI, [...node, "open", "--headless", "--size", "120x30", "--keys", `until:Create_an_account Enter until:Sign_in_with_your_browser Enter until:Which_account text:${bob} Enter until:Type_it_there dump wait:15000 dump wait:15000 dump wait:15000 dump wait:90000`], {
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
                // (The scratch chain is plain http; the terminal writes the link for a network's https.)
                const page = D.page;
                await page.goto("about:blank");
                await page.goto(link.replace(/^https:/, "http:"));
                await page.waitForURL((u) => u.host === `vault.${HOST}:${PORT}` && u.pathname === "/cli-login.html", { timeout: 30000 });
                await page.waitForSelector("#cl-name:not([hidden])", { timeout: 30000 });
                await page.fill("#cl-name", bob);
                // The page asks for the terminal's code BEFORE the passkey, and seals only to the key whose code it is.
                await page.fill("#cl-code", code);
                const what = ((await page.textContent("#cl-what")) ?? "").replace(/\s+/g, " ");
                if (!what.includes(`act as ${bob}`) || !what.includes(`read everything sealed to ${bob} on this network, in every app, including apps you have not opened yet`) || !what.includes("There is no way yet to take this back.")) throw new Error(`the page says: ${what}`);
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
                if (/\.roots$/.test(file) || text.includes("psibase-key-roots") || text.includes('"enc"') || text.includes('"master"') || text.includes("public_roots")) throw new Error(`${path.relative(home, file)} is of key roots`);
            }
            // `clpsi key export` gives a SIGNING key out; there is no way to have the roots out.
            const exported = await clpsi(["key", "export", bob]);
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
        await step("the vault process stopped: the roots are gone with it. With the passphrase the signing key unlocks again and the roots do NOT come back: the plugin is told `vault-locked`, to sign in through the browser again; no file of them appeared", async () => {
            await clpsi(["vault", "stop"]);
            // (With the passphrase in the environment: it unlocks the key's file, and that is all it can do.)
            const r = await new Promise((done) => execFile(CLPSI, [...node, "call", "notes-x", "inbox", "{}"], { env, timeout: 60000 }, (error, out, err) => done({ code: error ? 1 : 0, text: (err || out).trim() })));
            if (r.code === 0 || !r.text.includes("vault-locked") || !r.text.includes("does not hold the key roots") || !r.text.includes("through the browser")) throw new Error(r.text.slice(-300));
            const who = (await clpsi(["whoami"])).out;
            if (!who.includes(bob)) throw new Error(`whoami: ${who.slice(0, 120)}`);
            const files = fs.readdirSync(path.join(home, "keys")).sort();
            if (files.join(",") !== `${bob}.key`) throw new Error(files.join(","));
            return `"${r.text.split("\n").slice(-1)[0].slice(0, 130)}…"; still signed in as ${bob}; keys/${files.join(",")}`;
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
