// `personByKey` (./person-by-key.mjs), CHECKED IN A HEADLESS BROWSER, WITHOUT A CHAIN, A TOOL, OR ANYTHING THAT
// LISTENS. The step itself is run, for a visitor of a real browser, over STAND-IN PAGES: every address the browser
// asks for is answered by this script before anything is sent (the hosts are made up, under a name that is nobody's:
// network.test). The stand-ins put up what the step looks for on the sign-in page, the vault's page and an app, and
// tell this script of each thing as it happens on them; the operator is a function of this script. WHAT IS HELD IS
// HELD AGAINST WHAT THE PAGES WERE TOLD AND WHAT THE OPERATOR WAS GIVEN, not against what the step says of itself.
//
//   1. THE WHOLE ROAD, BY PASSKEY: it returns only after round two; the operator was given the public key's file
//      alone; the private key's file is its owner's alone to read; both rounds typed that file's own text; the
//      window is marked before the key is read, the guard is told the very text, and the mark comes off after the
//      press; the one line, which names nothing; the private key's file given back; the transactions counted; the
//      passkey requests of the step alone;
//   2. WHAT A PERSON CANNOT SEE IS NOT USED: a button of the sign-in page, the vault page's button, and the field
//      for the key, each drawn below the window's edge: the step ends, naming it, and nothing was pressed or typed;
//   3. THE STEP CLEARS WHAT IT TYPED where it ends by a throw: with the key in the form's field (the form's button
//      is drawn below the window's edge) the field is empty when the step has thrown, and the mark is off; a field
//      that cannot be emptied leaves the mark on, and what is thrown ends with the fixed words for that;
//   4. THE MARK COMES OFF ONLY WHERE THE FIELD IS READ TO BE EMPTY: a page that keeps the key in its field after
//      the press is not taken for one that emptied it;
//   5. A KEY'S FILE THAT IS GONE: fixed words, which name no file and no folder;
//   6. A KEY THE PAGE DOES NOT TAKE: the step ends with the page's own words, and the key was sent once;
//   7. AN OPERATOR THAT MAKES NO ACCOUNT: the step ends with the tool's last words, no page touched, and the
//      folder of the key files is not in what it says;
//   8. THE DOOR: none where the tool or the node's folder is not named; the tool's arguments, as they are run; a
//      walk with no door writes the one line, ends what it was given to end, and ends with 2, also where that
//      closing never ends (its bound); the step itself goes nowhere without a door, types nothing without a guard,
//      and asks for everything else it is to be handed before anything is done;
//   9. BY SECRET KEY, for a visitor with no passkey: "Other options" on the first screen and on the vault's page,
//      the key typed once wherever it is asked for; its line; the window marked from before each typing until the
//      field is gone; a caller's typing that throws is not repeated, and the vault page's field is emptied; a
//      screen for the key that stays is not typed into again; one that comes again where the key was typed ends
//      the step;
//   10. THE VAULT'S PAGE ASKS FOR A PASSWORD: the step ends there, with words;
//   11. ON THE WAY TO ANOTHER APP than the one the keys page leaves the person in: on to it, "Continue as";
//   12. THE VAULT PAGE'S BUTTON, where the passkey needs the press: pressed once, and given back as pressed;
//   13. THE LIMIT: where the window stands (its host and path; nothing of its address's query) and what was done;
//   14. THE KEY FILES AT THE END (last, by itself): none is left, nor their folder, and the process's end runs that.
//
// WHAT THE STEP WRITES ON STANDARD OUTPUT IS CAUGHT HERE (`listened`), as carry-on.selftest.mjs does it.
//
// NOT HELD HERE: anything of the real pages, of a passkey, of the tool's own `create`, or of a chain.
//
//       PLAYWRIGHT_CORE=<a folder that holds node_modules/playwright-core> node e2e/person-by-key.selftest.mjs
// (CHROME: the browser's program, where the library's own is not to be used.) Four cases are run at a time. Ends
// with 0, with 1 where anything is red, and with 2 where it could not be run (no library, or no browser).
import { AsyncLocalStorage } from "node:async_hooks";
import { createHash } from "node:crypto";
import fs from "node:fs";
import { createRequire } from "node:module";
import os from "node:os";
import path from "node:path";

import { NO_DOOR, noDoor, operatorDoor, personByKey, removeKeyFiles } from "./person-by-key.mjs";

let chromium;
try {
    ({ chromium } = createRequire(process.env.PLAYWRIGHT_CORE ? path.join(process.env.PLAYWRIGHT_CORE, "/") : path.join(process.cwd(), "/"))("playwright-core"));
} catch (error) {
    console.error(`NOT RUN: playwright-core was not found (PLAYWRIGHT_CORE: a folder that holds node_modules/playwright-core): ${error.message.split("\n")[0]}`);
    process.exit(2);
}

const ROOT = "network.test";
const APP = `app.${ROOT}`;
const WALLET = `wallet.${ROOT}`;
const SIGN_IN = `supervisor.${ROOT}/sign-in.html`;
const VAULT = `vault.${ROOT}/passkey.html`;
const NAME = "ada7";
/** What the visitor with no passkey types in a passkey's place. (No key: words of this test.) */
const SECRET = "what-this-test-types-in-the-place-of-a-key";
const ROAD = ["name", "no-passkey", "key-file", "key", "keys-page", "change", "owner-key"];

// ------------------------------------------------------------------ the stand-in pages
const html = (title, body) => `<!doctype html>\n<html lang="en"><head><meta charset="utf-8"><title>${title} (a stand-in)</title></head>\n<body style="margin:0">${body}</body></html>\n`;
/** What every stand-in has: its settings, its address's query, and its word to this script (`tell`: told, and answered). */
const common = (config) => `
const CONFIG = ${JSON.stringify(config)};
const q = new URLSearchParams(location.search);
const $ = (id) => document.getElementById(id);
const later = (ms) => new Promise((done) => setTimeout(done, ms));
const tell = async (what) => JSON.parse(await tellWalk(JSON.stringify(what)));
const make = (tag, props) => Object.assign(document.createElement(tag), props);
const below = () => make("div", { style: "height:3000px" });
`;
/** An app: a visitor it does not know is sent to sign in (its "Sign in" is up meanwhile); one it knows is in. */
const appPage = () =>
    html(
        "An app",
        `<main><h1>An app</h1><p id="who"></p><button type="button" id="signin" hidden>Sign in</button></main>
<script>
const came = new URLSearchParams(location.search).get("in");
if (came) {
    localStorage.setItem("in", came);
    history.replaceState(null, "", "/");
}
if (localStorage.getItem("in")) document.getElementById("who").textContent = "Signed in.";
else {
    document.getElementById("signin").hidden = false;
    setTimeout(() => location.replace("https://${SIGN_IN}?app=" + location.host.split(".")[0]), 200);
}
</script>`,
    );
/**
 * The sign-in page: its first screen (the name, "Log in", "Other options"; after a passkey that was not used, what
 * it says and the two ways on), the form for a key (as the page makes it: emptied at the press, and made again with
 * words where the key is not taken), the keys page, and "Continue as" for an app that asks.
 */
const signInPage = (config) =>
    html(
        "Sign in",
        `<main>
<section id="view-welcome" hidden><h1>Sign in</h1><p id="notice" hidden></p>
<form id="start-form"><input id="start-name" autocomplete="off"><button type="submit" id="btn-create" disabled><span id="btn-create-label">Log in</span></button></form>
<button type="button" id="start-other">Other options</button><div id="below"></div></section>
<section id="view-account" hidden><p id="acct-notice" hidden></p><div id="acct-list"></div></section>
<section id="view-manage" hidden><div id="mg-body"></div></section>
<section id="view-done" hidden><p>One moment</p></section>
</main>
<script>${common(config)}
const show = (id) => {
    for (const view of document.querySelectorAll("main > section")) view.hidden = view.id !== "view-" + id;
};
const self = location.origin + location.pathname;
const app = q.get("app") || "app";
const toVault = (what, account, back, other) => location.assign("https://${VAULT}?" + new URLSearchParams({ do: what, account, ...(other ? { other: "1" } : {}), return: self + "?" + new URLSearchParams(back) }));
const enter = (name) => location.assign("https://" + app + ".${ROOT}/?in=" + name);
const form = (convert, account, refused) => {
    show("account");
    const name = make("input", { id: "import-for", value: account });
    const key = make("textarea", { id: "import-key" });
    const go = make("button", { type: "button", id: "import-go", textContent: convert ? "Change to my passkey" : "Import" });
    let kept = "";
    key.oninput = () => {
        // (keyReturns: a field that cannot be emptied. What it held is put back where it is emptied.)
        if (CONFIG.keyReturns) {
            if (key.value) kept = key.value;
            else key.value = kept;
        }
        void tell({ what: "field", holds: key.value !== "" });
    };
    go.onclick = async () => {
        const text = key.value;
        // (keepsKey: a page that does not empty the field at the press, and does it that many milliseconds later.)
        if (!CONFIG.keepsKey) key.value = "";
        $("acct-notice").hidden = true;
        const digest = [...new Uint8Array(await crypto.subtle.digest("SHA-256", new TextEncoder().encode(text)))].map((byte) => byte.toString(16).padStart(2, "0")).join("");
        const answer = await tell({ what: "import", round: convert ? 2 : 1, name: name.value, digest });
        if (CONFIG.keepsKey) {
            await later(CONFIG.keepsKey);
            key.value = "";
            await tell({ what: "emptied" });
        }
        if (answer.refused) return form(convert, name.value, answer.refused);
        show("done");
        if (!convert) {
            localStorage.setItem("account", name.value);
            localStorage.setItem("imported", name.value);
        } else {
            // (One transaction; and two requests that are none, which a count of the transactions leaves out.)
            await fetch("/native/push_transaction");
            await fetch("/common/other", { method: "POST", body: "{}" });
            await fetch("/native/push_transaction", { method: "POST", body: "{}" });
            localStorage.removeItem("imported");
            await tell({ what: "set-active" });
        }
        await later(250);
        enter(name.value);
    };
    $("acct-list").replaceChildren(...(CONFIG.fold === "key" ? [below()] : []), name, key, ...(CONFIG.fold === "go" ? [below()] : []), go);
    $("acct-notice").textContent = refused ?? "";
    $("acct-notice").hidden = !refused;
};
(async () => {
    const step = q.get("step");
    const account = q.get("account") || "";
    if (step === "manage") {
        show("manage");
        await later(150);
        if (localStorage.getItem("imported") !== account || CONFIG.notImported) return void ($("mg-body").textContent = "Signing key: your passkey");
        const change = make("button", { type: "button", className: "si-btn si-ghost", textContent: "Change it to your passkey" });
        change.onclick = async () => {
            await tell({ what: "change" });
            location.assign(self + "?" + new URLSearchParams({ step: "account", intent: "import", account, convert: "1", app }));
        };
        return void $("mg-body").replaceChildren(make("p", { textContent: "Signing key: Imported from a key file" }), ...(CONFIG.fold === "change" ? [below()] : []), change);
    }
    if (step === "account") {
        const convert = q.get("convert") === "1";
        // (The passkey is asked for first, on the vault's page, before the key is typed.)
        if (convert && !q.get("pk")) return toVault("get", account, { step: "account", intent: "import", account, convert: "1", app }, localStorage.getItem("bykey") === "1");
        return form(convert, account);
    }
    if (q.get("resume") === "takeover" && q.get("pk")) {
        if (q.get("bykey")) localStorage.setItem("bykey", "1");
        return location.replace(self + "?" + new URLSearchParams({ step: "account", intent: "import", account }));
    }
    if (localStorage.getItem("account") && q.get("app") && !q.get("resume")) {
        show("account");
        const go = make("button", { type: "button", className: "si-btn", textContent: "Continue as " + localStorage.getItem("account") });
        go.onclick = async () => {
            await tell({ what: "continue" });
            enter(localStorage.getItem("account"));
        };
        return void $("acct-list").replaceChildren(go);
    }
    show("welcome");
    const name = $("start-name");
    name.oninput = () => ($("btn-create").disabled = !name.value);
    $("start-form").onsubmit = (event) => {
        event.preventDefault();
        toVault("get", name.value, { resume: "login", account: name.value });
    };
    $("start-other").onclick = () => toVault("get", name.value, { resume: "login", account: name.value }, true);
    if (q.get("resume") !== "login") return;
    // (No passkey was used for the name, or what was typed in its place is not the account's: what the page says, and the two ways on.)
    name.value = account;
    $("btn-create").disabled = false;
    $("notice").textContent = q.get("pk_error") ? account + " needs the passkey it was created with." : "That is not the key of " + account + ".";
    $("notice").hidden = false;
    const file = make("button", { type: "button", textContent: "Sign in with a key file" });
    file.onclick = async () => {
        await tell({ what: "key-file" });
        toVault("create", account, { resume: "takeover", account });
    };
    $("below").replaceChildren(make("button", { type: "button", textContent: "Recover it" }), file);
})();
</script>`,
    );
/**
 * The vault's page: a heading, its button with a way back beside it, "Other options" and the screen for a secret
 * key, AS THE VAULT'S PAGES DO IT (`screen` takes everything away; `button` puts the button up and ends at its
 * press). A device that has no passkey for the name says so with the button and the way back; a visitor with no
 * device is left waiting, with "Other options" under it.
 */
const vaultPage = (config) =>
    html(
        "Vault",
        `<main><h1 id="title"></h1><button type="button" id="cancel" hidden>Cancel</button><div id="fold"></div><button class="primary" id="act" hidden></button>
<div id="other" hidden><button type="button" id="other-way">Other options</button></div><div id="sk" hidden></div>
<div id="fb-keep" hidden><input id="fb-key" value="a password" readonly><button type="button" id="fb-kept">I have kept it</button></div></main>
<script>${common(config)}
const what = q.get("do");
const account = q.get("account") || "";
const leave = (more) => location.replace(q.get("return") + "&" + new URLSearchParams(more));
const handle = () => Math.random().toString(36).slice(2);
if (CONFIG.fold === "act") $("fold").replaceChildren(below());
const screen = (heading) => {
    $("title").textContent = heading;
    for (const id of ["act", "cancel", "other", "sk", "fb-keep"]) $(id).hidden = true;
};
const button = (words, cancel) =>
    new Promise((done) => {
        $("act").textContent = words;
        $("act").hidden = false;
        $("act").onclick = () => done();
        $("cancel").hidden = false;
        $("cancel").onclick = () => cancel();
    });
$("act").addEventListener("click", () => void tell({ what: "act", heading: $("title").textContent, button: $("act").textContent }));
const askKey = () => {
    screen("Use your secret key");
    const form = make("form", { innerHTML: '<input id="sk-name" name="username" readonly><input id="sk-field" type="password" name="password"><button type="submit" id="sk-go">Continue</button><p id="sk-why"></p>' });
    form.querySelector("#sk-name").value = account;
    form.querySelector("#sk-field").oninput = (event) => void tell({ what: "sk", holds: event.target.value !== "" });
    form.onsubmit = async (event) => {
        event.preventDefault();
        const field = form.querySelector("#sk-field");
        await tell({ what: "secret", at: what, ok: field.value === CONFIG.secret });
        if (CONFIG.keyStays) return void (form.querySelector("#sk-why").textContent = "There is a typo in this key.");
        if (CONFIG.keyAgain) return askKey();
        field.value = "";
        screen("One moment");
        await later(150);
        leave({ pk: handle(), bykey: "1" });
    };
    $("sk").replaceChildren(form);
    $("sk").hidden = false;
};
(async () => {
    if (CONFIG.password) {
        screen("Keep this password");
        return void ($("fb-keep").hidden = false);
    }
    if (q.get("other") === "1") return askKey();
    if (!CONFIG.device) {
        // (Nothing answers the request: the page waits, and offers the other way.)
        if (what === "create") console.log("PASSKEY_PROMPT create allow=0 at=" + location.host);
        screen(what === "create" ? "Creating your passkey" : "Use your passkey");
        $("other-way").onclick = () => askKey();
        return void ($("other").hidden = false);
    }
    if (what === "create") {
        if (CONFIG.gesture) {
            screen("Creating your passkey");
            await button("Create the passkey", () => leave({ pk_error: "cancelled" }));
        }
        console.log("PASSKEY_PROMPT create allow=0 at=" + location.host);
        localStorage.setItem("passkey", "1");
        screen("One moment");
        await later(150);
        return leave({ pk: handle() });
    }
    console.log("PASSKEY_PROMPT get allow=0 at=" + location.host);
    if (localStorage.getItem("passkey")) {
        screen("One moment");
        await later(100);
        return leave({ pk: handle() });
    }
    for (;;) {
        screen("No passkey for this account");
        await button("Use your passkey", () => leave({ pk_error: "cancelled" }));
        screen("Checking your passkey");
        await later(100);
    }
})();
</script>`,
    );
const network = (config) => ({
    [`${APP}/`]: appPage(),
    [`${WALLET}/`]: appPage(),
    [SIGN_IN]: signInPage(config),
    [VAULT]: vaultPage(config),
    [`supervisor.${ROOT}/native/push_transaction`]: "taken",
    [`supervisor.${ROOT}/common/other`]: "taken",
});

// ------------------------------------------------------------------ a visitor, and a step
let browser;
const digestOf = (text) => createHash("sha256").update(text).digest("hex");
/**
 * A visitor of a browser whose every request is answered from the stand-ins made with `config`. `events`: what the
 * pages told of, and what the step told its guard, in the order it happened. `operated`: what the operator was given.
 */
const visitor = async (config = {}) => {
    const settings = { device: true, secret: SECRET, ...config };
    const context = await browser.newContext({ viewport: { width: 1000, height: 700 } });
    const events = [];
    await context.exposeBinding("tellWalk", (_source, said) => {
        const one = JSON.parse(said);
        events.push(one);
        return JSON.stringify(one.what === "import" && settings.refuse === one.round ? { refused: `That key is neither the owner key nor the signing key of ${one.name}.` } : {});
    });
    const pages = network(settings);
    await context.route("**/*", (route) => {
        const url = new URL(route.request().url());
        const page = pages[`${url.host}${url.pathname}`];
        return route.fulfill(page === undefined ? { status: 404, contentType: "text/plain", body: "no such stand-in page" } : { status: 200, contentType: "text/html; charset=utf-8", body: page }).catch(() => {});
    });
    const page = await context.newPage();
    const p = { context, page, log: [] };
    page.on("console", (said) => p.log.push(said.text()));
    const operated = [];
    const typedSecret = [];
    return {
        p,
        events,
        operated,
        typedSecret,
        told: (what) => events.filter((one) => one.what === what),
        options: {
            operator: {
                create: (pub, name) => {
                    operated.push({ pub, name, text: fs.readFileSync(pub, "utf8") });
                    // (`keyFileGone`: the private key's file, beside the public key's, is gone before the step reads it.)
                    if (settings.keyFileGone) fs.rmSync(pub.replace(/\.pub$/, ".pem"));
                    // (As the tool fails: its status, and what it said, the last line with the file it was given.)
                    if (settings.createFails) throw Object.assign(new Error(`Command failed: a-tool create -k ${pub} ${name}`), { status: 1, stderr: Buffer.from(`a warning of the tool\nError: ${name} already exists (${pub})\n`) });
                },
            },
            toKeys: (window, name) => window.goto(`https://${SIGN_IN}?step=manage&app=app&path=/&account=${name}`),
            secrets: { on: () => void events.push({ what: "on" }), read: (text) => void events.push({ what: "read", digest: digestOf(text) }), off: () => void events.push({ what: "off" }) },
            asks: () => ({ create: p.log.filter((line) => line.includes("PASSKEY_PROMPT create")).length, get: p.log.filter((line) => line.includes("PASSKEY_PROMPT get")).length }),
            typeSecret: async (window) => {
                typedSecret.push(new URL(window.url()).searchParams.get("do"));
                await window.fill("#sk-field", SECRET);
                await window.click("#sk-go");
            },
        },
        end: () => context.close().catch(() => {}),
    };
};
const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);
/** WHAT `run` WRITES WITH `console.log`, caught (carry-on.selftest.mjs `listened`): a line goes to the run that wrote it. */
const heard = new AsyncLocalStorage();
const printed = console.log;
let listening = 0;
const listened = async (run) => {
    const wrote = [];
    if (listening++ === 0)
        console.log = (...words) => {
            const mine = heard.getStore();
            if (mine) mine.push(words.map(String).join(" "));
            else printed(...words);
        };
    try {
        return { ...(await heard.run(wrote, run)), wrote };
    } finally {
        if (--listening === 0) console.log = printed;
    }
};
/** The visitor goes to the app, is sent to the sign-in page's first screen, and the step is run from there. */
const walked = async (v, options = {}) => {
    await v.p.page.goto(`https://${APP}/`);
    await v.p.page.waitForSelector("#view-welcome:not([hidden])");
    const ran = await listened(() =>
        personByKey(v.p, NAME, { host: APP, limit: 25000, ...v.options, ...options }).then(
            (gave) => ({ gave }),
            (error) => ({ error }),
        ),
    );
    return { ...ran, at: new URL(v.p.page.url()).host, found: { gave: ran.gave ? { did: ran.gave.did, asked: ran.gave.asked, pushes: ran.gave.pushes } : undefined, threw: ran.error?.message, wrote: ran.wrote, told: v.events.map((one) => one.what).join(" "), at: v.p.page.url().split("?")[0] } };
};
/** The private key's file of a step that ended well: for the last case. */
let keptFile;

// ------------------------------------------------------------------ the cases
const cases = [];
const add = (name, body) => void cases.push({ name, body });

add("the whole road, by passkey", async (check) => {
    const v = await visitor();
    try {
        // (The visitor was asked for a passkey once before the step: that is not the step's.)
        v.p.log.push("PASSKEY_PROMPT get allow=0 at=before.the.step");
        const ran = await walked(v);
        const gave = ran.gave;
        check(!!gave && same(gave.did, ROAD) && ran.at === APP && v.told("set-active").length === 1, "it returns only after round two: everything of the road was done, once, the page has sent the signing key's change, and the window is at the app", ran.found);
        if (!gave) return;
        keptFile = gave.ownerKeyFile;
        const given = v.operated[0] ?? {};
        check(
            v.operated.length === 1 && given.name === NAME && given.pub !== gave.ownerKeyFile && given.text.startsWith("-----BEGIN PUBLIC KEY-----") && !given.text.includes("PRIVATE"),
            "the operator was asked once, for the name, and given the public key's file alone",
            { asked: v.operated.length, name: given.name, file: path.basename(given.pub ?? ""), begins: String(given.text).slice(0, 26) },
        );
        const mode = (file) => (fs.statSync(file).mode & 0o777).toString(8);
        const folder = path.dirname(gave.ownerKeyFile);
        check(mode(gave.ownerKeyFile) === "600" && mode(folder) === "700" && fs.realpathSync(folder).startsWith(fs.realpathSync(os.tmpdir())), "the private key's file is its owner's alone to read (600), in a folder of its owner's alone (700) under the temporary directory", { file: mode(gave.ownerKeyFile), folder: mode(folder) });
        const text = fs.readFileSync(gave.ownerKeyFile, "utf8");
        const D = digestOf(text);
        check(
            text.startsWith("-----BEGIN PRIVATE KEY-----") && same(v.told("import"), [{ what: "import", round: 1, name: NAME, digest: D }, { what: "import", round: 2, name: NAME, digest: D }]),
            "both rounds sent the key file's own text (PEM), for the account, round one then round two, once each",
            v.told("import").map((one) => ({ round: one.round, name: one.name, theFilesText: one.digest === D })),
        );
        // (A typing is told once for each piece the browser puts in: the pieces of one typing are taken as one.)
        const guard = v.events.filter((one, at, all) => ["on", "read", "field", "import", "off"].includes(one.what) && !(one.what === "field" && all[at - 1]?.what === "field"));
        check(
            guard.map((one) => one.what).join(" ") === "on read field import off on read field import off" && guard.filter((one) => one.what === "read").every((one) => one.digest === D),
            "in each round the window is marked before the key is read, the guard is told the very text before it is typed, and the mark comes off after the press",
            guard.map((one) => one.what).join(" "),
        );
        check(
            ran.wrote.length === 1 && ran.wrote[0] === `     a person by key import: in, signing with the passkey; asked of the passkey: create ${gave.asked.create}, get ${gave.asked.get}; pushes ${gave.pushes}` && ![NAME, ROOT, folder, os.tmpdir()].some((one) => ran.wrote[0].includes(one)),
            "it writes one line, whole, which names no account, no host and no file",
            ran.wrote,
        );
        check(gave.page === v.p.page && gave.ownerKeyFile.endsWith(".pem") && text.includes("PRIVATE KEY"), "it gives back the window and the private key's file", { file: path.basename(gave.ownerKeyFile) });
        check(gave.pushes === 1, "the transactions its pages sent are counted: the one, and neither of two requests that are none", { pushes: gave.pushes });
        check(gave.asked.create === 1 && gave.asked.get === 2, "the passkey requests are the step's alone: one made, two asked for, and not the one before it", gave.asked);
    } finally {
        await v.end();
    }
});

add("a button of the sign-in page that is drawn below the window's edge", async (check) => {
    const v = await visitor({ fold: "change" });
    try {
        const ran = await walked(v);
        check(!!ran.error?.message.startsWith('the keys page\'s "Change it to your passkey" is not inside the window as it stands (1000x700)') && v.told("change").length === 0, "the step ends, naming the button and the window, and the button was not pressed", ran.found);
    } finally {
        await v.end();
    }
});

add("the vault page's button, drawn below the window's edge", async (check) => {
    const v = await visitor({ gesture: true, fold: "act" });
    try {
        const ran = await walked(v, { limit: 15000 });
        check(!!ran.error?.message.startsWith("the vault page's button is not inside the window as it stands (1000x700)") && v.told("act").length === 0, "the step ends, naming the button and the window, and the button was not pressed", ran.found);
    } finally {
        await v.end();
    }
});

add("the field for the key, drawn below the window's edge", async (check) => {
    const v = await visitor({ fold: "key" });
    try {
        const ran = await walked(v);
        check(
            !!ran.error?.message.startsWith("the form's field for the key is not inside the window as it stands (1000x700)") && v.told("field").length === 0 && v.told("import").length === 0 && v.told("off").length === 1 && v.events.at(-1)?.what === "off",
            "the step ends, naming the field and the window; nothing was typed or sent, and the mark, put on before the key was read, is taken off as the step ends: the field is read to be empty",
            ran.found,
        );
    } finally {
        await v.end();
    }
});

/** The words that end what the step throws where a key may still stand in the window. */
const MAY_STAND = ". A KEY MAY STILL STAND IN THE WINDOW: the step could not empty the field it was typed into, and the window stays marked";

add("the form's button, drawn below the window's edge: the step ends with the key typed", async (check) => {
    const v = await visitor({ fold: "go" });
    try {
        const ran = await walked(v);
        const fields = v.told("field").map((one) => one.holds);
        check(
            !!ran.error?.message.startsWith('the form\'s "Import" is not inside the window as it stands (1000x700)') && fields.includes(true) && fields.at(-1) === false && (await v.p.page.inputValue("#import-key")) === "" && v.told("import").length === 0 && v.events.at(-1)?.what === "off" && !ran.error.keyMayStand && !ran.error.message.includes("A KEY MAY"),
            "the key was in the field when the step ended, and the step emptied the field itself before it threw: the field is empty, nothing was sent, and the mark came off after that",
            { ...ran.found, fieldHeld: fields.join(" ") },
        );
    } finally {
        await v.end();
    }
});

add("a field that cannot be emptied, where the step ends with the key typed", async (check) => {
    const v = await visitor({ fold: "go", keyReturns: true });
    try {
        const ran = await walked(v);
        const holds = (await v.p.page.inputValue("#import-key")) !== "";
        check(holds && v.told("off").length === 0, "the mark stays on: it is not taken off while the field holds the key", { ...ran.found, fieldHolds: holds, off: v.told("off").length });
        check(
            !!ran.error?.message.startsWith('the form\'s "Import" is not inside the window as it stands (1000x700)') && ran.error.message.endsWith(MAY_STAND) && ran.error.keyMayStand === true && same(ran.error.did, ["name", "no-passkey", "key-file", "key"]),
            "what is thrown says, in fixed words at its end, that a key may still stand in the window, and carries that (`keyMayStand`) beside what was done",
            { ...ran.found, keyMayStand: ran.error?.keyMayStand },
        );
    } finally {
        await v.end();
    }
});

add("a page that keeps the key in its field after the press", async (check) => {
    const v = await visitor({ keepsKey: 1500 });
    try {
        const ran = await walked(v);
        const order = v.events.filter((one) => ["on", "import", "emptied", "off"].includes(one.what)).map((one) => one.what).join(" ");
        check(!!ran.gave && order === "on import emptied off on import emptied off", "in each round the mark stays on while the field holds the key after the press, and comes off only after the page has emptied it: the step reads the field, and no press takes the mark off", { ...ran.found, order });
    } finally {
        await v.end();
    }
});

add("a key's file that is gone when the step comes to read it", async (check) => {
    const v = await visitor({ keyFileGone: true });
    try {
        const ran = await walked(v);
        const folder = path.dirname(v.operated[0]?.pub ?? "-");
        check(
            !!ran.error?.message.startsWith("the key's file could not be read (its place is not said); did: name, no-passkey, key-file, key;") && !ran.error.message.includes(folder) && !ran.error.message.includes(".pem") && v.told("field").length === 0,
            "the step ends with fixed words that name no file and no folder, and nothing was typed",
            { ...ran.found, threw: ran.error?.message.split(folder).join("<THE FOLDER>") },
        );
    } finally {
        await v.end();
    }
});

add("a key the page does not take", async (check) => {
    const v = await visitor({ refuse: 1 });
    try {
        const ran = await walked(v, { limit: 15000 });
        check(!!ran.error?.message.startsWith(`the page did not take the key: "That key is neither the owner key nor the signing key of ${NAME}."; did: name, no-passkey, key-file, key;`), "the step ends with the page's own words, and what was done", ran.found);
        check(v.told("import").length === 1 && v.events.at(-1)?.what === "off", "the key was sent once, and the mark was off when the step ended", ran.found);
    } finally {
        await v.end();
    }
});

add("an operator that makes no account", async (check) => {
    const v = await visitor({ createFails: true });
    try {
        const ran = await walked(v);
        check(
            !!ran.error?.message.startsWith(`the chain's operator did not make the account: Error: ${NAME} already exists (`) && v.events.length === 0 && (await v.p.page.inputValue("#start-name")) === "",
            "the step ends with the tool's last words, and no page was touched",
            ran.found,
        );
        check(!!ran.error?.message.endsWith("((the key files' folder)/" + path.basename(v.operated[0]?.pub ?? "") + ")") && !ran.error.message.includes(path.dirname(v.operated[0].pub)), "the folder of the key files is not in what it says: fixed words stand in its place", { said: ran.error?.message.split(path.dirname(v.operated[0]?.pub ?? "-")).join("<THE FOLDER>") });
    } finally {
        await v.end();
    }
});

add("the door", async (check) => {
    const both = { PSIBASE: "/a/tool", CHAIN_DIR: "/a/chain" };
    check(
        [{}, { PSIBASE: "/a/tool" }, { CHAIN_DIR: "/a/chain" }].every((env) => operatorDoor({ env, host: ROOT }) === undefined) && typeof operatorDoor({ env: both, host: ROOT })?.create === "function",
        "there is none where the tool or the node's folder is not named, and one where both are",
        [{}, { PSIBASE: "/a/tool" }, { CHAIN_DIR: "/a/chain" }, both].map((env) => typeof operatorDoor({ env, host: ROOT })),
    );
    const ran = [];
    const run = (tool, args) => void ran.push([tool, ...args]);
    operatorDoor({ env: both, host: ROOT, run }).create("/k/key-1.pub", NAME);
    operatorDoor({ env: { ...both, BOOT_KEY: "/a/boot.pem" }, host: ROOT, run }).create("/k/key-2.pub", NAME);
    check(
        same(ran, [
            ["/a/tool", "create", "-k", "/k/key-1.pub", NAME, "-a", `http://${ROOT}/`, "--proxy", "unix:/a/chain/socket"],
            ["/a/tool", "create", "--sign", "/a/boot.pem", "-k", "/k/key-2.pub", NAME, "-a", `http://${ROOT}/`, "--proxy", "unix:/a/chain/socket"],
        ]),
        "its `create` runs the tool's `create -k` with the public key's file, at the network's name, over the node's socket; signed where the chain was booted with a key",
        ran,
    );
    const ended = [];
    await noDoor({ close: async () => void ended.push("closed"), proc: { stderr: { write: (text) => void ended.push(text) }, exit: (status) => void ended.push(status) } });
    check(same(ended, [`${NO_DOOR}\n`, "closed", 2]) && NO_DOOR.startsWith("cannot make a person: this walk needs the chain's operator."), "a walk with no door writes the one line on the error stream, ends what it was given to end, and ends with 2", ended);
    const v = await visitor();
    try {
        // (The window is at no page: a step that goes on all the same ends at this limit.)
        const none = await personByKey(v.p, NAME, { ...v.options, host: APP, limit: 2000, operator: undefined }).then(() => "it went on", (error) => error.message);
        check(none.startsWith("personByKey: no operator was given"), "the step itself goes nowhere without a door", none);
        const bare = await personByKey(v.p, NAME, { ...v.options, host: APP, limit: 2000, secrets: undefined }).then(() => "it went on", (error) => error.message);
        check(bare.startsWith("personByKey: the library's guard was not given") && v.operated.length === 0, "and without its library's guard it types nothing, and the operator is not asked", { said: bare, operatorAsked: v.operated.length });
        const said = (options) => personByKey(v.p, NAME, { ...v.options, host: APP, limit: 2000, ...options }).then(() => "it went on", (error) => error.message);
        const lacking = [await said({ toKeys: undefined, asks: undefined }), await said({ by: "secret-key", typeSecret: undefined }), await said({ host: undefined })];
        check(
            same(lacking, ["toKeys, asks", "typeSecret", "host"].map((what) => `personByKey: not given: ${what}. Nothing was done, and the operator was not asked`)) && v.operated.length === 0,
            "what else it is to be handed (where it goes, the way to the keys page, the count of the passkey requests; the typing of a secret key, by secret key) is asked for before anything is done: it throws naming what is missing, and the operator is not asked",
            { said: lacking, operatorAsked: v.operated.length },
        );
    } finally {
        await v.end();
    }
});

add("a walk with no door, whose browser does not close", async (check) => {
    const ended = [];
    const began = Date.now();
    let late;
    const how = await Promise.race([
        noDoor({ close: () => new Promise(() => {}), proc: { stderr: { write: (text) => void ended.push(text) }, exit: (status) => void ended.push(status) } }).then(() => "ended"),
        new Promise((over) => {
            late = setTimeout(() => over("it still waits"), 25000);
        }),
    ]);
    clearTimeout(late);
    const waited = Date.now() - began;
    check(how === "ended" && same(ended, [`${NO_DOOR}\n`, 2]) && waited >= 9000, "the closing has a bound: the walk ends with its line and the status 2 all the same, about ten seconds on", { how, ended, seconds: Math.round(waited / 1000) });
});

add("by secret key, for a visitor with no passkey", async (check) => {
    const v = await visitor({ device: false });
    try {
        const ran = await walked(v, { by: "secret-key" });
        check(
            !!ran.gave && same(ran.gave.did, ["name", "secret-key", "key-file", "other-options", "key", "keys-page", "change", "owner-key"]) && same(v.told("secret"), [{ what: "secret", at: "get", ok: true }, { what: "secret", at: "create", ok: true }, { what: "secret", at: "get", ok: true }]) && same(v.typedSecret, ["get", "create", "get"]),
            '"Other options" on the first screen and on the vault\'s page where it waits for a passkey; the key typed once wherever it is asked for: at the log-in, for the key file, and to confirm round two',
            { ...ran.found, secret: v.told("secret"), typed: v.typedSecret },
        );
        check(ran.wrote.length === 1 && ran.wrote[0].startsWith("     a person by key import: in, signing with the secret key; asked of the passkey: create "), "its line says what signs", ran.wrote);
        // (A typing is told once for each piece the browser puts in: the pieces of one typing are taken as one.)
        const order = v.events
            .filter((one, at, all) => ["on", "read", "field", "import", "off", "sk", "secret"].includes(one.what) && !(["field", "sk"].includes(one.what) && all[at - 1]?.what === one.what))
            .map((one) => one.what)
            .join(" ");
        check(
            order === "on sk secret off on sk secret off on read field import off on sk secret off on read field import off",
            "the window is marked before the secret key is typed on the vault's page, each time, and the mark comes off only after the page has taken the key and the field is gone",
            order,
        );
    } finally {
        await v.end();
    }
});

add("a typing of the secret key that throws with the key half typed", async (check) => {
    const v = await visitor({ device: false });
    try {
        // (As a caller's typing can fail: part of the key is in the field, and what is thrown says how the field begins.)
        const typeSecret = async (window) => {
            await window.fill("#sk-field", SECRET.slice(0, 20));
            throw new Error(`the field for the key holds "${SECRET.slice(0, 6)}…", and the whole key was typed`);
        };
        const ran = await walked(v, { by: "secret-key", typeSecret });
        check(
            !!ran.error?.message.startsWith("the secret key was not typed and sent on the vault's page: the caller's typing (`typeSecret`) threw, and what it said is not repeated, since it can hold characters of the key; did: name, secret-key;") && !ran.error.message.includes(SECRET.slice(0, 6)),
            "the step ends with fixed words: nothing of what the caller's typing threw is repeated, and no character of the key is in what is thrown",
            ran.found,
        );
        const sk = v.told("sk").map((one) => one.holds);
        check(sk.includes(true) && sk.at(-1) === false && (await v.p.page.inputValue("#sk-field")) === "" && v.events.at(-1)?.what === "off" && !ran.error?.keyMayStand, "the step emptied the vault page's field for the secret key itself before it threw, and the mark came off after that", { ...ran.found, fieldHeld: sk.join(" ") });
    } finally {
        await v.end();
    }
});

add("a screen for the secret key that stays after the key was typed", async (check) => {
    const v = await visitor({ device: false, keyStays: true });
    try {
        const ran = await walked(v, { by: "secret-key", limit: 5000 });
        check(!!ran.error?.message.startsWith("did not become a person by key import in 5 s") && v.typedSecret.length === 1, "it is not typed into again: the step ends at its limit, with the key typed once", { ...ran.found, typed: v.typedSecret.length });
    } finally {
        await v.end();
    }
});

add("a screen for the secret key that comes again where the key was typed", async (check) => {
    const v = await visitor({ device: false, keyAgain: true });
    try {
        const ran = await walked(v, { by: "secret-key", limit: 6000 });
        check(!!ran.error?.message.startsWith("the vault's page asks for the secret key again where it was typed already") && v.typedSecret.length === 1, "the step ends there, with words, and the key was typed once", { ...ran.found, typed: v.typedSecret.length });
    } finally {
        await v.end();
    }
});

add("the vault's page asks for a password", async (check) => {
    const v = await visitor({ password: true });
    try {
        const ran = await walked(v, { limit: 6000 });
        check(!!ran.error?.message.startsWith("the vault's page asks for a password (a passkey that gives no secret): this step does not walk that; did: name;"), "the step ends there, with words", ran.found);
    } finally {
        await v.end();
    }
});

add("on the way to another app than the one the keys page leaves the person in", async (check) => {
    const v = await visitor();
    try {
        const ran = await walked(v, { host: WALLET });
        check(!!ran.gave && same(ran.gave.did, [...ROAD, "to-app", "continue"]) && ran.at === WALLET && v.told("continue").length === 1, 'after round two it goes on to the person\'s app, "Continue as" pressed once, and returns there', ran.found);
    } finally {
        await v.end();
    }
});

add("the vault page's button, where the passkey needs the press", async (check) => {
    const v = await visitor({ gesture: true });
    try {
        const ran = await walked(v);
        const pressed = [{ what: "act", heading: "Creating your passkey", button: "Create the passkey" }];
        check(!!ran.gave && same(v.told("act"), pressed) && same(ran.gave.did.pressed, [{ at: VAULT, heading: "Creating your passkey", button: "Create the passkey" }]), "it is pressed once, the road goes on, and `did.pressed` names the press", { ...ran.found, act: v.told("act"), pressed: ran.gave?.did.pressed });
    } finally {
        await v.end();
    }
});

add("the limit", async (check) => {
    const v = await visitor({ notImported: true });
    try {
        const ran = await walked(v, { limit: 12000 });
        check(
            ran.error?.message === `did not become a person by key import in 12 s: the window is at ${SIGN_IN}; did: name, no-passkey, key-file, key, keys-page; pressed on the vault's page: nothing`,
            "it says where the window stands (its host and path, nothing of its address's query) and what was done",
            ran.found,
        );
    } finally {
        await v.end();
    }
});

/** LAST, AND BY ITSELF: the key files of every case above are the process's. */
const atTheEnd = (check) => {
    if (!keptFile) return check(false, "a step ended well, so that its key file can be looked for", "none did");
    const folder = path.dirname(keptFile);
    const before = fs.readdirSync(folder).length;
    removeKeyFiles();
    check(before > 0 && !fs.existsSync(keptFile) && !fs.existsSync(folder), "no key file is left, nor their folder", { before, file: fs.existsSync(keptFile), folder: fs.existsSync(folder) ? fs.readdirSync(folder).length : "gone" });
    check(process.listeners("exit").includes(removeKeyFiles), "the process's end runs that", { listeners: process.listeners("exit").length });
};

// ------------------------------------------------------------------ run
try {
    browser = await chromium.launch({ headless: true, ...(process.env.CHROME ? { executablePath: process.env.CHROME } : {}) });
} catch (error) {
    console.error(`NOT RUN: the browser could not be started: ${String(error?.message ?? error).split("\n")[0]}`);
    process.exit(2);
}
for (const [signal, number] of [["SIGINT", 2], ["SIGTERM", 15], ["SIGHUP", 1]])
    process.on(signal, () => {
        void browser.close().finally(() => process.exit(128 + number));
    });

const lines = cases.map(() => []);
const checker = (at, name) => (ok, what, found) => void (lines[at] ??= []).push(ok ? `ok   ${at + 1}. ${name}: ${what}` : `FAIL ${at + 1}. ${name}: ${what}\n        found: ${typeof found === "string" ? found : JSON.stringify(found)}`);
const queue = [...cases.entries()];
const worker = async () => {
    for (let next = queue.shift(); next; next = queue.shift()) {
        const [at, one] = next;
        const check = checker(at, one.name);
        // (A case that throws is red, and the next one is run.)
        await Promise.resolve()
            .then(() => one.body(check))
            .catch((error) => check(false, "the case ran to its end", String(error?.stack ?? error)));
    }
};
try {
    await Promise.all(Array.from({ length: 4 }, worker));
} finally {
    await browser.close().catch(() => {});
}
atTheEnd(checker(cases.length, "the key files at the end"));
for (const line of lines.flat()) console.log(line);
const bad = lines.flat().filter((line) => line.startsWith("FAIL ")).length;
console.log(bad ? `\n${bad} RED` : `\nall ok (${cases.length + 1} cases)`);
process.exit(bad ? 1 : 0);
