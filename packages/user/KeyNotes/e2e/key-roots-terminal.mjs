// key-roots-terminal.mjs <alice> <bob>: the key roots in a TERMINAL, after key-roots.mjs (the browser walk), with the
// two accounts that walk made and printed. `bob` has a note `alice` sealed in the browser to the key bob PUBLISHED in
// notes-x (the per-app keys: it rode his first ordinary transaction there, a note to himself, which is in his
// inbox too).
//   CLPSI=<clpsi> CLPSI_VAULT_WASM=<vault.wasm> CHAT_HOST=psikeys.localhost CHAT_PORT=8480 node key-roots-terminal.mjs <alice> <bob>
// What is shown, AS IT IS WITH THE PER-APP KEYS: a terminal is handed the account's two OLDER key roots and not the
// master the per-app keys come from (KeyRoots/APP-KEYS-DESIGN.md, section 3: what a terminal is handed waits for the
// owner's word), so it signs, and seals to others, and CANNOT YET OPEN what is sealed to the account's published keys:
//   1. bob signs a terminal in through the browser: clpsi's OWN sign-in screen (headless), the Vault's cli-login page
//      in a browser where bob is signed in, bob's passkey asked anew. The page says what is handed over. The record
//      (HPKE-sealed to the terminal's one-time key) carries bob's signing key and bob's older key roots;
//   2. the terminal's home holds one file of the account, its signing key: the roots are in the vault process's
//      memory and in no file; nothing gives the roots out;
//   3. `clpsi call notes-x inbox` does NOT open the note sealed in the browser: the terminal's vault refuses the
//      app's own key in words ("cannot use that key of the app yet: use the app in the browser") and answers no
//      other key in its place; the same for the note given as bytes, in notes-x and in notes-y; the key the terminal
//      says in notes-x is not the one bob published;
//   4. a text signed in the terminal is bob's when alice checks it in the browser's notes-x, and not in notes-y;
//      and a note sealed in the terminal opens in alice's browser (sealing needs only her published key);
//   5. the apps' terminal view (`clpsi open notes-x`) opens and shows no note;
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
let sealedX = "";
/** The terminal's vault's words for a key of the app's that it cannot use. */
const NOT_YET = "this terminal's vault cannot use that key of the app yet: use the app in the browser";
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
        sealedX = (await f.locator(`#inbox li.opened[data-from="${alice}"]`).first().getAttribute("data-sealed")) ?? "";
        if (sealedX.length < 2 * 49) throw new Error(`the page gives no bytes of the note: "${sealedX.slice(0, 20)}"`);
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
                if (/\.roots$/.test(file) || text.includes("psibase-key-roots") || text.includes('"enc"') || text.includes("public_roots")) throw new Error(`${path.relative(home, file)} is of key roots`);
            }
            // `clpsi key export` gives a SIGNING key out; there is no way to have the roots out.
            const exported = await clpsi(["key", "export", bob]);
            if (/roots/i.test(exported.out)) throw new Error("export says something of roots");
            return `keys/${files.join(", keys/")}; ${all.length} files in the terminal's home, none of key roots`;
        });
        await step(`clpsi does NOT read the note ${alice} sealed to ${bob}'s published key in notes-x in the BROWSER: the terminal's vault refuses that key in words (it holds the older roots, not the master)`, async () => {
            const said = await refused("notes-x", "inbox");
            if (!said.includes(NOT_YET) || said.includes(NOTE)) throw new Error(said);
            return `clpsi call notes-x inbox: "${said.slice(0, 140)}"`;
        });
        await step("the key the terminal says in notes-x is NOT the one the browser published: it is the older root's, and nothing is sealed to it any more", async () => {
            const mine = await call("notes-x", "mine");
            if (!keyBX || String(mine.enc).toLowerCase() === String(keyBX).toLowerCase()) throw new Error(`${mine.enc} against ${keyBX}`);
            return `terminal ${String(mine.enc).slice(0, 16).toLowerCase()}…  browser ${String(keyBX).slice(0, 16).toLowerCase()}…`;
        });
        await step("the same note given as bytes: refused in the same words in notes-x and in notes-y; no other key is tried in its place", async () => {
            const x = await refused("notes-x", "open_given", { sealed: sealedX });
            const y = await refused("notes-y", "open_given", { sealed: sealedX });
            if (!x.includes(NOT_YET) || !y.includes(NOT_YET) || x.includes(NOTE) || y.includes(NOTE)) throw new Error(`notes-x: ${x} | notes-y: ${y}`);
            return `notes-x: "${x.slice(0, 90)}"; notes-y: the same`;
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
        await step("the app's TERMINAL VIEW (clpsi open notes-x) opens, and shows NO note of the browser's", async () => {
            const r = await clpsi(["open", "notes-x", "--headless", "--size", "110x24", "--keys", "wait:8000 dump"]);
            const screen = r.out.split("----")[0];
            console.log(screen.split("\n").filter((l) => l.trim()).map((l) => `      | ${l.trimEnd()}`).join("\n"));
            if (r.code !== 0 || !screen.includes("notes-x") || screen.includes(NOTE)) throw new Error((r.err || r.out).trim().split("\n").slice(-3).join(" | ").slice(0, 400));
            return "the screen above";
        });
        await step("the vault process stopped: the roots are gone with it. With the passphrase the signing key unlocks again and the roots do NOT come back: the plugin is told `vault-locked`, to sign in through the browser again; no file of them appeared", async () => {
            await clpsi(["vault", "stop"]);
            // (With the passphrase in the environment: it unlocks the key's file, and that is all it can do.)
            const r = await new Promise((done) => execFile(CLPSI, [...node, "call", "notes-x", "sign", JSON.stringify({ text: "after the vault stopped" })], { env, timeout: 60000 }, (error, out, err) => done({ code: error ? 1 : 0, text: (err || out).trim() })));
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
