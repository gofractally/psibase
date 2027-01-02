// A WALK'S PERSON, MADE BY THE CHAIN'S OPERATOR AND TAKEN IN BY A KEY FILE: the one step, for any walk's library.
//
// The operator makes the account with a new key (the tool's own `create -k`: owner key and signing key are that one
// key). The person then takes it in as someone who holds an account by a key file does, on the pages as they are:
//
//   1. the sign-in page's first screen: the name, and its button; the vault's page has no passkey for the name, and
//      its way back is taken; the first screen then offers "Sign in with a key file", which is pressed;
//   2. the vault's page gives the person what signs them in (a passkey made there; or the person's secret key, typed
//      behind "Other options"), and the sign-in page asks for the key;
//   3. ROUND ONE: the key file's text is typed and "Import" pressed. The person is in, on the key file's key;
//   4. the account's keys page, and "Change it to your passkey" there; the vault's page confirms;
//   5. ROUND TWO: the same text is typed again and "Change to my passkey" pressed: the page sends one transaction,
//      signed with the typed key, and from then on the account's signing key is the one the person's passkey (or
//      secret key) makes. The person is carried on to where they were going.
//
// THE OWNER KEY STAYS THE KEY FILE'S. Nothing the pages offer moves it without pausing the account. A walk that must
// paste it is given the file's place (`ownerKeyFile`); nothing prints it.
//
// IT DOES WHAT A PERSON WOULD AT EACH SCREEN, EACH THING ONCE, as signup-steps.mjs `carryOn` does, and with that
// file's one rule for the vault page's button (`vaultButton`: once for a screen). THE STEP'S OWN PRESSES AND TYPING
// ARE OF WHAT A PERSON CAN SEE: before each, the control is read to be drawn, whole, inside the window as it stands.
// Nothing is scrolled for one, and one that is drawn outside the window ends the step, naming it. Three things are
// only read or waited for and are not held to the window: the words on the form's button, the name in the form's
// field, and the first screen's button becoming active. The screen for a secret key is typed into and sent by the
// caller's `typeSecret`: the step holds nothing of how that is done. A screen that never comes does not end the step
// by its name: the step goes on to its limit, and then says where the window stands and what was done. A key the
// page does not take ends the step with the page's own words, and the key is not typed a second time.
// ONE THING IS WRITTEN ON A PAGE: a property on the vault page's field for the secret key, by which the step knows a
// form it has typed into (as `vaultButton` keeps its count on the button). No field is set behind the page.
//
// THE KEYS. A secp256k1 pair is made in the walk's process. The private key is written once, as PEM (pkcs8), to a
// file only its owner reads (0600), in a folder only its owner opens (0700) under the temporary directory; the public
// key is written beside it, and that file is all the operator is given. The key is typed as the file's own text: no
// second form of it is made. The files this file wrote are removed when the process ends (`removeKeyFiles`: each by
// its name, then their folder where nothing else is in it). A process that is ended by a signal leaves them: a rig
// that gives the walk a temporary directory of the run takes them with it.
//
// NO KEY REACHES A PICTURE OR A LINE OF THE STEP OR OF ITS LIBRARY. The step is handed its library's guard
// (`secrets`: secret-on-page.mjs, as signin-lib.mjs gives it) and types nothing without one: the window is marked
// before the key is read (`on`), the key is said as soon as it is read (`read`), and the mark comes off (`off`) only
// once the step has read that both fields for a key (the form's, and the vault page's for a secret key) are gone or
// empty. The same mark is on while a secret key is on the vault's page. The step takes no picture. Of those two
// fields it reads whether they hold anything, and never what they hold; what else it reads of a window, marked or
// not, is what it finds its way by (which controls are shown, a button's words, the vault page's heading).
// WHERE THE STEP ENDS BY A THROW WHILE THE MARK IS ON, it first empties each of the two fields that holds anything,
// by its own checked typing, and takes the mark off only where it then reads them gone or empty. Where it cannot,
// the mark stays on and what is thrown ends with fixed words that say a key may stand in the window (`keyMayStand`
// on what is thrown). WHAT IS THROWN REPEATS NOTHING THAT WAS TYPED: an error of a typing, the step's own or the
// caller's `typeSecret`, is not repeated, and fixed words stand in its place; the key's file is not named.
// WHAT A CALLER OWES: every picture the walk takes by itself asks the same marks first (signin-lib.mjs `snap` and
// `pictureOf`), since a picture taken past them can hold a key where the step could not empty a field; and a secret
// key the caller types (`typeSecret`) is said to the guard by the caller before the step is called.
//
// THE LINE A STEP THAT ENDS WELL WRITES, a detail line of the walk: `     a person by key import: in, signing with
// the passkey; asked of the passkey: create N, get N; pushes N`. It names no account, no host and no file. A step
// that throws writes none, and nothing is written when this file is loaded.
//
// THE OPERATOR (`operatorDoor`): the build's tool and the node's own socket, as a walk is handed them (PSIBASE,
// CHAIN_DIR; BOOT_KEY on a chain booted with a key). A walk that is handed only an address has no door: its library
// ends it with one line and the status 2 (`noDoor`).
//
// IT HAS A CHECK OF ITS OWN, person-by-key.selftest.mjs: the step is run in a headless browser over stand-in pages,
// with a function for the operator (no chain, no tool, and nothing that listens).
import { execFileSync } from "node:child_process";
import crypto from "node:crypto";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";

import { S, T, vaultButton, visible } from "./signup-steps.mjs";

/** The one line of a walk that is handed no door. */
export const NO_DOOR = "cannot make a person: this walk needs the chain's operator. Set PSIBASE (the build's psibase) and CHAIN_DIR (the node's folder, with its socket); on a chain booted with a key also BOOT_KEY.";

/**
 * THE CHAIN'S OPERATOR, from what the walk is handed (`env`): the tool (PSIBASE) and the node's folder (CHAIN_DIR),
 * whose `socket` the tool speaks to; BOOT_KEY, a key file, signs where the chain was booted with a key. `host`: the
 * network's name. Nothing where the tool or the folder is not named: the walk has no door.
 * `create(publicKeyFile, name)`: the tool's own `create -k`, which makes `name` with that key as its owner key and
 * its signing key. What the tool throws is thrown.
 * ON A CHAIN WHERE SOMEBODY BILLS the operator gives the new account its fuel first, since round two's transaction is
 * the account's own: this door does not, and the step asks it for `create` alone.
 */
export const operatorDoor = ({ env = process.env, host, run = execFileSync } = {}) => {
    const tool = env.PSIBASE;
    const dir = env.CHAIN_DIR;
    if (!tool || !dir) return undefined;
    return {
        create: (publicKeyFile, name) =>
            void run(tool, ["create", ...(env.BOOT_KEY ? ["--sign", env.BOOT_KEY] : []), "-k", publicKeyFile, name, "-a", `http://${host}/`, "--proxy", `unix:${path.join(dir, "socket")}`], { stdio: ["ignore", "pipe", "pipe"], timeout: 120000 }),
    };
};

/** How long a walk with no door waits for what it has to end first (`noDoor`). */
const CLOSE_WAIT_MS = 10000;
/**
 * A WALK THAT IS HANDED NO DOOR ENDS: the one line on the error stream, then what the library has to end first
 * (`close`: its browser), then the status 2. Nothing of the walk is run after it. THE CLOSING HAS A BOUND: what has
 * not ended in CLOSE_WAIT_MS is not waited for any longer, and the walk ends with its status all the same.
 */
export const noDoor = async ({ close, proc = process } = {}) => {
    proc.stderr.write(`${NO_DOOR}\n`);
    let late;
    await Promise.race([
        Promise.resolve()
            .then(() => close?.())
            .catch(() => {}),
        new Promise((over) => {
            late = setTimeout(over, CLOSE_WAIT_MS);
        }),
    ]);
    clearTimeout(late);
    proc.exit(2);
};

// ------------------------------------------------------------------ the key files
const made = { dir: undefined, files: [], n: 0, atExit: false };
/** The key files this file wrote are removed, each by its name, then their folder where nothing else is in it. */
export const removeKeyFiles = () => {
    for (const file of made.files.splice(0)) fs.rmSync(file, { force: true });
    if (!made.dir) return;
    try {
        fs.rmdirSync(made.dir);
    } catch {
        // (Something this file did not write is in it: the folder is left.)
    }
    made.dir = undefined;
};
/** A new pair: `file` the private key (PEM, 0600, written once), `pub` the public key beside it. Named by a count: no account's name is in a path. */
const newKey = () => {
    if (!made.dir) made.dir = fs.mkdtempSync(path.join(os.tmpdir(), "person-by-key-"));
    if (!made.atExit) {
        made.atExit = true;
        process.on("exit", removeKeyFiles);
    }
    const pair = crypto.generateKeyPairSync("ec", { namedCurve: "secp256k1" });
    made.n += 1;
    const file = path.join(made.dir, `key-${made.n}.pem`);
    const pub = path.join(made.dir, `key-${made.n}.pub`);
    made.files.push(file, pub);
    fs.writeFileSync(file, pair.privateKey.export({ format: "pem", type: "pkcs8" }), { mode: 0o600, flag: "wx" });
    fs.writeFileSync(pub, pair.publicKey.export({ format: "pem", type: "spki" }), { flag: "wx" });
    return { file, pub };
};
/**
 * What the operator said where it made no account: the tool's last words, with the folder of this file's key files
 * taken out of them. (A place the tool names of its own, as the file it was told to sign with, is the tool's to say.)
 */
const operatorSaid = (e) => {
    const last = String(e?.stderr ?? "").trim().split("\n").pop().trim();
    const words = last || (e?.status != null ? `the tool ended with the status ${e.status} and said nothing` : String(e?.code ?? e?.message ?? e).split("\n")[0]);
    return (made.dir ? words.split(made.dir).join("(the key files' folder)") : words).slice(0, 240);
};

// ------------------------------------------------------------------ what a person can see
/**
 * `target` (a control of `page`) IS DRAWN, WHOLE, INSIDE THE WINDOW AS IT STANDS. Nothing is scrolled for it: one
 * that is outside throws, naming `what` and where it is drawn (`outside` on what is thrown).
 */
const inWindow = async (page, target, what) => {
    const box = await target.boundingBox({ timeout: 5000 }).catch(() => null);
    if (!box) throw new Error(`${what} is not drawn`);
    const size = await page.evaluate(() => ({ width: window.innerWidth, height: window.innerHeight }));
    if (box.x < 0 || box.y < 0 || box.x + box.width > size.width + 0.5 || box.y + box.height > size.height + 0.5)
        throw Object.assign(
            new Error(`${what} is not inside the window as it stands (${size.width}x${size.height}): it is drawn at ${Math.round(box.x)},${Math.round(box.y)}, ${Math.round(box.width)} wide and ${Math.round(box.height)} high. Nothing is scrolled for it, and it is not used`),
            { outside: true },
        );
};
/** A press as a person makes it. */
const seen = async (page, control, what) => {
    await inWindow(page, control, what);
    await control.click({ timeout: 5000 });
};
/**
 * A field's text put in: the field is read to be drawn inside the window, and then the whole text is set at once
 * (the browser library's `fill`, which waits for a field that is shown and can be typed into, and does not ask
 * whether something covers it). What the browser library throws of a typing repeats what was to be typed: fixed
 * words stand in its place.
 */
const typed = async (page, field, text, what) => {
    await inWindow(page, field, what);
    await field.fill(text, { timeout: 5000 }).catch(() => {
        throw new Error(`${what} could not be typed into`);
    });
};
/** The two fields a key is typed into, by their ids: the sign-in page's form, and the vault page's screen for a secret key. */
const KEY_FIELDS = { "import-key": "the form's field for the key", "sk-field": "the vault page's field for the secret key" };
/** What ends what the step throws where it could not empty a field a key was typed into. */
const KEY_MAY_STAND = "A KEY MAY STILL STAND IN THE WINDOW: the step could not empty the field it was typed into, and the window stays marked";
/** What the step throws where the caller's typing of the secret key threw. */
const SECRET_NOT_TYPED = "the secret key was not typed and sent on the vault's page: the caller's typing (`typeSecret`) threw, and what it said is not repeated, since it can hold characters of the key";

const KEY_FILE = '#below button:has-text("Sign in with a key file")';
const CHANGE = '#view-manage:not([hidden]) button.si-btn:has-text("Change it to your passkey")';

/**
 * Makes `name` an account by the operator and takes it in, in `p`'s window, which stands at the sign-in page's first
 * screen (each library has its own way there). `p`: the library's visitor, `{ context, page }`.
 *
 * `operator`: the door (`operatorDoor`). `host`: where the person is on their way to (`<app>.<the network's root>`).
 * `toKeys(page, name)`: brings the window to the account's keys page, the sign-in page's manage step, as the
 * library's people get there. `secrets`: the library's guard, `{ read(text), on(), off() }` (above). `asks()`: the
 * passkey requests of the visitor so far, `{ create, get }`, as the library counts them.
 * `by`: "passkey" (the device the library gave the visitor), or "secret-key": the person has no passkey and types
 * their secret key behind "Other options" wherever a passkey is asked for; `typeSecret(page)` types it on the vault
 * page's screen for the key and sends it (the caller has said that key to its guard). A key's screen that stays
 * after the typing is not typed into again, and one that comes a second time where the key was typed ends the step.
 * `limit`: how long it goes on before it gives up, in milliseconds.
 *
 * Gives `{ page, did, asked, pushes, ownerKeyFile }`: what was done, each thing once, in order (`did.pressed`: the
 * presses of the vault page's button, as `carryOn` gives them); the passkey requests of the step; the transactions
 * its pages sent; the private key's file. IT RETURNS ONLY AFTER ROUND TWO, with the window at `host`.
 * WHAT IT THROWS once the operator has made the account carries `did` and `pressed` (and `keyMayStand`, above). Before
 * that it throws plainly: something it was not handed (nothing is done then, and the operator is not asked), or the
 * operator's own refusal.
 */
export const personByKey = async (p, name, { operator, host, toKeys, secrets, asks, by = "passkey", typeSecret, limit = 180000 } = {}) => {
    if (typeof operator?.create !== "function") throw new Error("personByKey: no operator was given. `operatorDoor` gives the chain's; a walk that is handed none ends (`noDoor`)");
    if (![secrets?.read, secrets?.on, secrets?.off].every((one) => typeof one === "function")) throw new Error("personByKey: the library's guard was not given (`secrets`: read, on, off). No key is typed without it");
    const secretKey = by === "secret-key";
    const lacks = [
        ["host", typeof host === "string" && host.includes(".")],
        ["toKeys", typeof toKeys === "function"],
        ["asks", typeof asks === "function"],
        ["by (\"passkey\" or \"secret-key\")", secretKey || by === "passkey"],
        ["typeSecret", !secretKey || typeof typeSecret === "function"],
    ].filter(([, given]) => !given);
    if (lacks.length) throw new Error(`personByKey: not given: ${lacks.map(([what]) => what).join(", ")}. Nothing was done, and the operator was not asked`);
    const root = host.slice(host.indexOf(".") + 1);
    const page = p.page;
    const key = newKey();
    try {
        await operator.create(key.pub, name);
    } catch (e) {
        throw new Error(`the chain's operator did not make the account: ${operatorSaid(e)}`);
    }
    const before = asks();
    let pushes = 0;
    const counted = (request) => {
        try {
            if (request.method() === "POST" && new URL(request.url()).pathname.endsWith("/push_transaction")) pushes += 1;
        } catch {
            // (A request of a window that is gone.)
        }
    };
    p.context.on("request", counted);

    const did = [];
    /** The vault page's button was outside the window: said by its press, which `vaultButton` takes for one that could not be made. */
    let unseen;
    const vault = vaultButton(async (act) => {
        await inWindow(page, act, "the vault page's button").catch((e) => {
            if (e.outside) unseen = e;
            throw e;
        });
        await act.click({ timeout: 5000 });
    });
    Object.defineProperty(did, "pressed", { value: vault.pressed });
    const said = () => `did: ${did.join(", ") || "nothing"}; pressed on the vault's page: ${vault.pressed.map((one) => `"${one.button}" under "${one.heading}"`).join(", ") || "nothing"}`;
    const ended = (why, more) => Object.assign(new Error(`${why}; ${said()}`), { did, pressed: vault.pressed, ...more });
    const once = async (what, run) => {
        if (did.includes(what)) return;
        did.push(what);
        await run();
    };
    /** A key may be on the window's page: the mark is on, until the fields for a key are read to be gone or empty. */
    let marked = false;
    const mark = () => {
        secrets.on();
        marked = true;
    };
    /** Whether a field for a key holds anything, read of the page. What it holds is not read; where the page cannot be asked, it may. */
    const holds = (id) => page.evaluate((id) => !!document.getElementById(id)?.value, id).catch(() => true);
    /** THE MARK COMES OFF HERE AND NOWHERE ELSE: once both fields for a key are read to be gone or empty. Gives whether it is off. */
    const unmarked = async () => {
        if (!marked) return true;
        for (const id of Object.keys(KEY_FIELDS)) if (await holds(id)) return false;
        secrets.off();
        marked = false;
        return true;
    };
    /**
     * THE STEP ENDS BY A THROW WHILE THE MARK IS ON: each field for a key that holds anything is emptied, by the
     * checked typing, and the mark comes off only where the fields are then read to be gone or empty. Gives whether
     * it is off.
     */
    const emptied = async () => {
        if (await unmarked()) return true;
        for (const [id, what] of Object.entries(KEY_FIELDS)) if (await holds(id)) await typed(page, page.locator(`#${id}`), "", what).catch(() => {});
        return unmarked();
    };
    /** The form for the key: the account's name where the page has not filled it in, the key file's text, and the round's button. */
    const typeKey = async (words) => {
        const go = page.locator("#import-go");
        const says = (await go.innerText()).trim();
        if (says !== words) throw new Error(`the form for the key has the button "${says}", and this round's is "${words}"`);
        const whose = page.locator("#import-for");
        if ((await whose.inputValue()) !== name) await typed(page, whose, name, "the form's field for the account's name");
        mark();
        let text;
        try {
            text = fs.readFileSync(key.file, "utf8");
        } catch {
            // (What the read throws names the file's place.)
            throw new Error("the key's file could not be read (its place is not said)");
        }
        secrets.read(text);
        await typed(page, page.locator("#import-key"), text, "the form's field for the key");
        await seen(page, go, `the form's "${words}"`);
    };
    // (Where the secret key was typed, and where "Other options" was pressed: once between two of the things done.)
    const stage = () => did.filter((one) => one !== "secret-key" && one !== "other-options").length;
    const typedAt = new Set();
    const otherAt = new Set();
    /** The host the window rests at, where that is an app's: no page of the sign-in's or the vault's, not on the way in, and not asking to sign in. */
    const rests = async () => {
        const at = new URL(page.url());
        if (at.host === `supervisor.${root}` || at.host === `vault.${root}` || !at.host.endsWith(`.${root}`) || at.pathname.startsWith("/common/enter")) return undefined;
        return (await visible(page, "#signin")) ? undefined : at.host;
    };
    /** The vault's screen that is up, as of the look before this one. */
    let standing;
    const end = Date.now() + limit;
    try {
        for (;;) {
            const url = new URL(page.url());
            const sup = url.host === `supervisor.${root}`;
            const vlt = url.host === `vault.${root}`;
            if (Date.now() > end)
                throw ended(
                    `did not become a person by key import in ${Math.round(limit / 1000)} s: the window is at ${url.host}${url.pathname}${standing ? `, where the vault's page still shows "${standing.heading}", with the button "${standing.button}", which ${standing.pressed ? "was pressed once and is not pressed again" : "could not be pressed"}` : ""}`,
                );
            standing = undefined;
            await unmarked();
            const here = did.includes("key") ? await rests() : undefined;
            if (here) {
                await page.waitForTimeout(400);
                if ((await rests()) === here) {
                    if (did.includes("owner-key") && here === host) {
                        const now = asks();
                        const asked = { create: now.create - before.create, get: now.get - before.get };
                        // (A detail line of the walk, five spaces in. No account, no host, no file.)
                        console.log(`     a person by key import: in, signing with the ${secretKey ? "secret key" : "passkey"}; asked of the passkey: create ${asked.create}, get ${asked.get}; pushes ${pushes}`);
                        return { page, did, asked, pushes, ownerKeyFile: key.file };
                    }
                    // ROUND ONE IS OVER: the keys page. ROUND TWO IS OVER, at another app than the person's: on to theirs.
                    if (did.includes("owner-key")) await once("to-app", () => page.goto(`${S}://${host}/`));
                    else await once("keys-page", () => toKeys(page, name));
                }
            } else if (vlt && (await visible(page, "#fb-keep:not([hidden]), #fb-ask:not([hidden])"))) {
                throw ended("the vault's page asks for a password (a passkey that gives no secret): this step does not walk that");
            } else if (sup && !did.includes("name") && (await visible(page, "#view-welcome:not([hidden]) #start-name"))) {
                await once("name", async () => {
                    await typed(page, page.locator("#start-name"), name, "the first screen's field for the name");
                    if (secretKey) return seen(page, page.locator("#start-other"), 'the first screen\'s "Other options"');
                    await page.waitForSelector("#btn-create:not([disabled])", { timeout: T });
                    await seen(page, page.locator("#btn-create"), "the first screen's button");
                });
            } else if (sup && did.includes("name") && !did.includes("key-file") && (await visible(page, KEY_FILE))) {
                await once("key-file", () => seen(page, page.locator(KEY_FILE), 'the first screen\'s "Sign in with a key file"'));
            } else if (sup && (await visible(page, "#import-key"))) {
                if (did.includes("key-file") && !did.includes("key")) await once("key", () => typeKey("Import"));
                else if (did.includes("change") && !did.includes("owner-key")) await once("owner-key", () => typeKey("Change to my passkey"));
                // THE FORM IS BACK AFTER ITS PRESS, WITH WORDS: the page did not take the key. Not typed again.
                else if (!marked && (await visible(page, "#acct-notice:not([hidden])")))
                    throw ended(`the page did not take the key: "${(await page.locator("#acct-notice").innerText()).replace(/\s+/g, " ").trim().slice(0, 240)}"`);
            } else if (sup && did.includes("keys-page") && !did.includes("change") && (await visible(page, CHANGE))) {
                await once("change", () => seen(page, page.locator(CHANGE), 'the keys page\'s "Change it to your passkey"'));
            } else if (sup && did.includes("to-app") && (await visible(page, `text=Continue as ${name}`))) {
                await once("continue", () => seen(page, page.locator(`text=Continue as ${name}`).first(), 'the sign-in page\'s "Continue as"'));
            } else if (vlt && secretKey && (await visible(page, "#sk-field"))) {
                // THE KEY'S SCREEN. A form this step has typed into is left as it is; a new one where the key was typed already ends the step.
                const fresh = await page
                    .locator("#sk-field")
                    .evaluate((field) => (field.__personByKey ? false : (field.__personByKey = true)))
                    .catch(() => false);
                if (fresh) {
                    if (typedAt.has(stage())) throw ended("the vault's page asks for the secret key again where it was typed already: it is not typed a second time");
                    typedAt.add(stage());
                    if (!did.includes("secret-key")) did.push("secret-key");
                    mark();
                    // (What the caller's typing throws can hold characters of the key: it is not repeated.)
                    await Promise.resolve()
                        .then(() => typeSecret(page))
                        .catch(() => {
                            throw ended(SECRET_NOT_TYPED);
                        });
                }
            } else if (vlt && secretKey && url.pathname === "/passkey.html" && (await visible(page, "#other:not([hidden]) #other-way"))) {
                // (The vault's page waits for a passkey: its "Other options" is what a person with no passkey presses.)
                if (!otherAt.has(stage())) {
                    otherAt.add(stage());
                    if (!did.includes("other-options")) did.push("other-options");
                    await seen(page, page.locator("#other-way"), 'the vault page\'s "Other options"');
                }
            } else if (vlt && !secretKey && !did.includes("key-file") && (await visible(page, "#cancel:not([hidden])"))) {
                // (No passkey of this device opens the account: the vault's page says so with a button and a way back.)
                await once("no-passkey", () => seen(page, page.locator("#cancel"), "the vault page's way back"));
            } else if (vlt && (secretKey || did.includes("key-file")) && (await visible(page, "#act:not([hidden])"))) {
                // ONCE FOR A SCREEN: signup-steps.mjs `vaultButton`.
                standing = await vault.look(page);
                if (unseen) throw ended(unseen.message);
            }
            await page.waitForTimeout(300);
        }
    } catch (error) {
        const thrown = error?.did ? error : ended(String(error?.message ?? error).split("\n")[0], { screen: error?.screen });
        // THE STEP CLEARS WHAT IT TYPED before it throws; where it cannot, the mark stays on and what is thrown says so.
        if (!(await emptied())) Object.assign(thrown, { message: `${thrown.message}. ${KEY_MAY_STAND}`, keyMayStand: true });
        throw thrown;
    } finally {
        p.context.off("request", counted);
    }
};
