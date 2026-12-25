// two-accounts.mjs: TWO ACCOUNTS USE CHAT ON ONE DEVICE, ONE AFTER THE OTHER (gofractally/psibase#2828), on a chain
// started as an operator starts one (Production: no test flag), in Chromium or in Playwright's WebKit.
//
// THE DEVICE is ONE browser profile on disk, with one passkey device (Vault e2e/soft-passkey.mjs: a stand-in, in both
// engines, so that both are asked and counted the same way; WebKit here is Playwright's, NOT Safari). B is a second
// person in a profile of their own, only so that there is somebody to write to.
//
//   1. B signs up from Home by the host's sign-up, adds Chat from the App Store's list on Home's home screen, opens
//      it by its icon, presses "Set up Chat" and answers what is asked. (B first: A's line is then sent at once.)
//   2. A does the same ON THE DEVICE: a first use (the one screen "Set up Chat", Files' question, an empty list).
//   3. A starts a conversation with B by B's account name and sends a line; B accepts the request (it is A's, by the
//      account's NUMBER) and answers once; A sees the answer, and types a draft that is not sent.
//      BEFORE THE DRAFT, WHAT "LIVE" MEANS (Chat's page reads by live queries on its plugin, and reads nothing again
//      on a clock):
//      3a. A sends a second line. B, WHO HAS THE CONVERSATION OPEN, is shown it with nothing pressed, within 30 s of
//          A's bubble saying it was sent. HELD: the line came to B's page in an item of a live query the page had
//          open BEFORE the line was written (B's profile has the walk's ears too, for this), and B's page is at the
//          address it was at. What B's page asked its plugin meanwhile is SAID.
//      3b. B goes elsewhere in Chat ("New message"; on a phone, back to the list). A sends a third line. HELD: B's
//          row for A bears the mark of ONE line not read within 30 s, with nothing pressed; B opens the conversation
//          and the mark goes.
//      3c. B answers again: A, who has the conversation open, is shown it as B was in 3a, and the same is held.
//      3d. A, then B, reloads the tab (the browser's own reload). HELD: Chat shows the conversation's five lines
//          again, each as its writer's. What the reload asked (the passkey, a question, a transaction) is SAID.
//   4. A SIGNS OUT WITH CHAT IN FRONT: the account's button in Home's bar, "Sign out", from Chat's page. Where the tab
//      rests then is SAID: in Home as nobody (as it was when this was first walked: Home's own first page, and no
//      page of Chat's left in the tab), or at the sign-in page if the dock takes the tab there.
//      A_LEAVES=home: from Home's home screen instead (the network's button, "Home", then the same two presses).
//   5. C signs up IN THE SAME PROFILE, from where the tab rests (Home's "Sign up / Sign in", where it is Home). Where
//      C lands is SAID (Chat's place or another, and what Home shows there). Not in Chat: C adds it and opens it as
//      A did. HELD, from the first document of Chat's that is
//      loaded for C on: C MEETS A FIRST USE OF ITS OWN ("Set up Chat", its own question of Files, an EMPTY list: no
//      conversation, no request, no knock), and NOTHING OF A'S IS IN CHAT'S PAGE OR IS SENT TO IT, at any moment: A's
//      name, the text of A's number, A's line, B's answer to A, A's draft, the id of A's conversation; nor B's name
//      until C types it. Every account the page is told it runs as is C.
//   6. C starts a conversation of its own with B and sends a line. B sees a request that is C's (by number) with C's
//      line, apart from the conversation with A.
//   7. C signs out from Home's home screen. A logs in again in the same profile ("Log in as A", the passkey) and
//      opens Chat. SAID: every screen of Chat's that stood before the list, every question, every passkey prompt.
//      HELD: A's conversation with B is in the list (the same conversation, B by number), A's line and B's answer are
//      in it, and NOTHING OF C'S (C's name, the text of its number, its line, the id of its conversation) is in
//      Chat's page or is sent to it. Whether A's draft is in the field again is said.
//
// THEN THE ACCOUNT IS CHANGED WITH NO SIGN-OUT, WITH CHAT IN FRONT, three times:
//   8. A logs in to C's account as well: the account's menu, "Log in to another account"; the sign-in page, "Log in
//      as C"; C's passkey. Whose the tab is then is said (C's, here).
//   9. back to A by the account's menu: "Switch account", A's row; the supervisor's switching page asks, and its
//      "Switch to A" is pressed.
//  10. to C the same way.
//   SAID at each: what the menu offers, every question and passkey prompt, and what the device does (where the tab
//   goes, the windows opened, whether Home's own page stays, whether Chat's page is kept or replaced and when, every
//   screen of Chat's own drawn meanwhile). HELD at each, from the first document of Chat's that is the new account's
//   (one loaded after the press; one that stood before it, from the moment Home says the new account or the page is
//   told that it runs as it): the account's OWN conversation with B is in the list and is the only thing in it, with
//   its own lines (and, for A, B's answer and A's DRAFT in the field), and nothing of the other account's is in Chat's
//   page or is sent to it.
//   THE ADDRESS IS THE DOCK'S. Home opens Chat's page for the new account at the place the other account was at, so
//   the id of the other's conversation is in the page's address, in what the page then asks with it and in an answer
//   that says it back: that is SAID (a line "SAID the dock opened Chat's page for … at …"), and is no find. What
//   Chat's page draws or is answered there IS held like everything else: a name, a line or a draft of the other
//   account's at that address is a find; and HELD there too: Chat says that there is no such conversation, and draws
//   none.
//
// HOW "AT ANY MOMENT" AND "IS SENT" ARE HELD (`ears`, put into every document of the device's profile before any
// script of the page runs): in Chat's frame an observer looks at the whole document (its markup, the values of its
// fields, its own address) at every change of it, and a listener hears every message the frame is sent (the answers
// to its calls, the items of its live queries, the events, the states, what the dock tells it). What Chat's page
// ASKS its plugin is heard where it is sent (AppStore ui/e2e/live.mjs hears a page's requests the same way; no other
// walk hears the answers). Each note carries the page's own clock: what is another account's is judged by WHEN it
// was there (the tab's arrivals at the sign-in page are the borders between A, C and A again), never by what the
// page says of itself. On a find, the step fails with where it was, the screen's words then, and the calls the page
// had made, and THE WALK GOES ON, so that one run says everything that was shown.
//
// PRESSES are made on what is drawn: a control that is not in the window without scrolling is a RED (a row of a list
// is scrolled to, as a person scrolls a list). Presses, passkey prompts, questions answered and transactions pushed
// are counted for each person and each stretch (B; A; C; A again; C beside A; A and C by "Switch account") and
// printed at the end. A question is answered by whoever is at the device when it is up, and is said with whose Home
// it was put in.
//
// THE NAMES are drawn on purpose (packages/user/Tokens/ui/e2e/names.mjs, the tree's own account coder): by default
// A and C are READABLE; with HASHED_USER=1 both are HASHED (the chain says such an account as `#` and thirteen
// characters). B is readable in both. An account shown or answered is compared under either of its texts.
//
// THE RUN FOLDER (the two profiles) is made new under the system's temporary directory and removed when the walk
// ends: passed, failed, out of time (WALK_LIMIT_S, 1200 s) or stopped by a signal. KEEP=1 leaves it after a failure.
//
// NEEDS: the chain's HTTPS port; PSIBASE_HOST and PSIBASE_CA (the directory that holds ca.pem); the Chat package
// installed; the host's sign-up open with three invitations. One size a run (VIEW, 1280x800 unless said).
//
//   PSIBASE_HOST=<host> PSIBASE_CA=<the directory that holds ca.pem> [HASHED_USER=1] [WALK_BROWSER=webkit]
//   [VIEW=390x844] [A_LEAVES=home] [KEEP=1] [SHOTS=<dir>] [PLAYWRIGHT_CORE=<a directory that holds
//   node_modules/playwright-core>] [CHROME=<Chromium's executable>]
//       node packages/user/Chat/e2e/two-accounts.mjs <https-port>
import { createHash } from "node:crypto";
import fs from "node:fs";
import { createRequire } from "node:module";
import os from "node:os";
import path from "node:path";
import tls from "node:tls";

import { firstContact } from "../../Supervisor/ui/e2e/first-contact.mjs";
import { hashedName, kindOf, numberText, readableName } from "../../Tokens/ui/e2e/names.mjs";
import { softPasskeys } from "../../Vault/e2e/soft-passkey.mjs";

const port = process.argv[2];
if (!/^\d+$/.test(port ?? "") || !process.env.PSIBASE_HOST || !process.env.PSIBASE_CA || !fs.existsSync(path.join(process.env.PSIBASE_CA, "ca.pem"))) {
    console.log("usage: PSIBASE_HOST=<host> PSIBASE_CA=<the directory that holds ca.pem> [HASHED_USER=1] [WALK_BROWSER=webkit] [VIEW=WxH] [A_LEAVES=home] [KEEP=1] node two-accounts.mjs <https-port>");
    process.exit(2);
}
const pw = createRequire(process.env.PLAYWRIGHT_CORE ? path.join(process.env.PLAYWRIGHT_CORE, "/") : path.join(process.cwd(), "/"))("playwright-core");
const ENGINE = process.env.WALK_BROWSER === "webkit" ? "webkit" : "chromium";
const [W, H] = (process.env.VIEW ?? "1280x800").split("x").map(Number);
const VIEW = `${W}x${H}`;
const HASHED = process.env.HASHED_USER === "1";
const FROM_HOME = process.env.A_LEAVES === "home";
const KEEP = process.env.KEEP === "1";
const LIMIT_S = Number(process.env.WALK_LIMIT_S) || 1200;
const host = process.env.PSIBASE_HOST;
const caPem = fs.readFileSync(path.join(process.env.PSIBASE_CA, "ca.pem"));
const root = `${host}:${port}`;
const T = 60000;
const shots = process.env.SHOTS;
if (shots) fs.mkdirSync(shots, { recursive: true });
const origin = (app) => `https://${app}.${root}`;
const HOME = origin("home");
const words = (text) => (text ?? "").replace(/\s+/g, " ").trim();
const letters = (n) => Array.from({ length: n }, () => String.fromCharCode(97 + Math.floor(Math.random() * 26))).join("");
const clock = (ms) => new Date(ms).toISOString().slice(11, 23);
const tag = `[${ENGINE} ${VIEW} ${HASHED ? "hashed" : "readable"}]`;

// THE THREE NAMES, each of the kind it is drawn for: a letter, this run's two digits (a free name has a digit) and six
// letters, drawn until the name is of the kind asked.
const digits = `${Math.floor(Math.random() * 90) + 10}`;
const drawn = HASHED ? hashedName : readableName;
const NAMES = { A: drawn(`a${digits}`), B: readableName(`b${digits}`), C: drawn(`c${digits}`) };
/** The two texts of an account: its name, and the text of its number (the same text for a readable account). */
const textsOf = (name) => [...new Set([name, numberText(name)])];
/** Whether `shown` is the account `name`, under either of its texts: accounts are compared by number. */
const is = (shown, name) => typeof shown === "string" && textsOf(name).includes(shown);
console.log(`${tag} A: ${kindOf(NAMES.A)}; B: ${kindOf(NAMES.B)}; C: ${kindOf(NAMES.C)}; A and C drawn ${HASHED ? "hashed on purpose (HASHED_USER=1)" : "readable"}; A signs out ${FROM_HOME ? "from Home's home screen (A_LEAVES=home)" : "with Chat in front"}`);

// What is written: words nothing else on the network says, so that finding them anywhere is finding the line.
const LINE_A = `first line ${letters(5)}${letters(5)}`;
const ANSWER_B = `an answer ${letters(5)}${letters(5)}`;
const DRAFT_A = `not sent ${letters(5)}${letters(5)}`;
const LINE_C = `another line ${letters(5)}${letters(5)}`;
// (The live steps' lines: all in A's conversation with B, so A's.)
const LINE_A2 = `second line ${letters(5)}${letters(5)}`;
const LINE_A3 = `third line ${letters(5)}${letters(5)}`;
const ANSWER_B2 = `once more ${letters(5)}${letters(5)}`;
/** How long a line may take, from its writer's bubble saying it was sent, to the other's screen with nothing pressed there. */
const LIVE_MS = 30000;
/**
 * WHAT IS WHOSE, for the device's ears: `of` is the account a thing belongs to. B's answer is in A's conversation, so
 * it is A's. (The ids of the two conversations are added when they are made: `alsoTheirs`.)
 */
const MARKS = [
    ...textsOf(NAMES.A).map((text, i) => ({ id: i ? "the text of A's number" : "A's name", text, of: "A" })),
    { id: "A's line", text: LINE_A, of: "A" },
    { id: "B's answer to A", text: ANSWER_B, of: "A" },
    { id: "A's draft", text: DRAFT_A, of: "A" },
    { id: "A's second line", text: LINE_A2, of: "A" },
    { id: "A's third line", text: LINE_A3, of: "A" },
    { id: "B's second answer to A", text: ANSWER_B2, of: "A" },
    { id: "B's name", text: NAMES.B, of: "B" },
    ...textsOf(NAMES.C).map((text, i) => ({ id: i ? "the text of C's number" : "C's name", text, of: "C" })),
    { id: "C's line", text: LINE_C, of: "C" },
];

let failed = 0,
    passed = 0,
    invitations = 0;
const reds = [];
let doing = "";
const check = (ok, what) => {
    if (!ok) throw new Error(what);
};
const red = (what) => {
    reds.push(what);
    console.log(`     RED  ${what}`);
};

// ------------------------------------------------------------------ the run folder: the two profiles, and nothing else
const RUN = fs.mkdtempSync(path.join(os.tmpdir(), "chat-two-accounts-"));
let outOfTime = false;
const removeRun = () => {
    if (KEEP && (failed || reds.length || outOfTime)) return;
    // (Only the folder this run made, under the system's temporary directory.)
    if (path.dirname(RUN) !== path.resolve(os.tmpdir()) || !path.basename(RUN).startsWith("chat-two-accounts-")) return;
    try {
        // (The browsers were ended before this: what they still write as they go is met by the tries.)
        fs.rmSync(RUN, { recursive: true, force: true, maxRetries: 20, retryDelay: 250 });
    } catch (e) {
        console.log(`${tag} THE RUN FOLDER WAS NOT REMOVED: ${RUN}: ${e.message}`);
    }
};

// ------------------------------------------------------------------ the browser: one profile on disk for each of the two
// THE NODE IS THIS MACHINE, and no name is looked up (as Mail e2e/tonight.mjs has it). Chromium is told the public key
// of the node's own certificate, which is first CHECKED AGAINST THE CA here, and that the network's names are this
// machine and no other name is anywhere. WebKit cannot be told a key: its pages accept the node's certificate, and
// the names are looked up as the machine does.
const WEBKIT = { headless: true };
let nodeKey;
const launch = async (dir) => {
    fs.mkdirSync(dir);
    if (ENGINE === "webkit") return pw.webkit.launchPersistentContext(dir, { ...WEBKIT, ignoreHTTPSErrors: true, viewport: { width: W, height: H } });
    nodeKey ??= await new Promise((resolve, reject) => {
        const socket = tls.connect({ host: "127.0.0.1", port: Number(port), servername: `home.${host}`, ca: caPem }, () => {
            const key = socket.getPeerX509Certificate().publicKey.export({ type: "spki", format: "der" });
            socket.end();
            resolve(key);
        });
        socket.on("error", (e) => reject(new Error(`the node's certificate is not of the CA in ${process.env.PSIBASE_CA} for home.${host}: ${e.message}`)));
    });
    const exe = process.env.CHROME ?? path.join(process.env.HOME, "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64", "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing");
    return pw.chromium.launchPersistentContext(dir, {
        executablePath: exe,
        headless: true,
        viewport: { width: W, height: H },
        args: [`--ignore-certificate-errors-spki-list=${createHash("sha256").update(nodeKey).digest("base64")}`, `--host-resolver-rules=MAP ${host} 127.0.0.1, MAP *.${host} 127.0.0.1, MAP * ~NOTFOUND, EXCLUDE 127.0.0.1`, "--disable-features=LocalNetworkAccessChecks"],
    });
};
const hostOf = (pageOrFrame) => {
    try {
        return new URL(pageOrFrame.url()).host;
    } catch {
        return "";
    }
};

/**
 * THE DEVICE'S EARS (the head says what they hold). In every document of the profile, before any script of the page:
 * in any document, what a page of Chat's asks its client plugin (heard where it is sent); in Chat's frame, every
 * message it is sent and the whole document at every change of it. A note says which of the things in `marks` (and
 * of those added later, `__walkMore`) it holds, never the whole of what was heard.
 */
const ears = ({ marks }) => {
    let app;
    try {
        app = location.host.split(".")[0];
    } catch {
        return;
    }
    const say = (note) => {
        try {
            window.__walkNote(JSON.stringify({ at: Date.now(), ...note }));
        } catch {
            // The walk is gone.
        }
    };
    const hex = (text) => Array.from(new TextEncoder().encode(text), (b) => b.toString(16).padStart(2, "0")).join("");
    const all = () => [...marks, ...(window.__walkMore ?? [])];
    const held = (text) => all().filter((m) => text.includes(m.text) || text.includes(hex(m.text))).map((m) => m.id);
    const around = (text, ids) => {
        const first = all().find((m) => m.id === ids[0]);
        const at = first ? Math.max(text.indexOf(first.text), text.indexOf(hex(first.text))) : -1;
        return text.slice(Math.max(0, at - 160), at + 240);
    };
    /** Anything a message carries, as text: bytes as the characters they are, so that words in them are found. */
    const textOf = (value) => {
        const seen = new WeakSet();
        try {
            return (
                JSON.stringify(value, (_key, x) => {
                    if (typeof x === "bigint") return String(x);
                    if (x instanceof ArrayBuffer) x = new Uint8Array(x);
                    if (ArrayBuffer.isView(x)) {
                        const bytes = new Uint8Array(x.buffer, x.byteOffset, x.byteLength);
                        let text = "";
                        for (let i = 0; i < bytes.length && i < 1 << 20; i++) text += String.fromCharCode(bytes[i]);
                        return `bytes(${bytes.length}):${text}`;
                    }
                    if (x && typeof x === "object") {
                        if (seen.has(x)) return "(again)";
                        seen.add(x);
                    }
                    return x;
                }) ?? String(value)
            );
        } catch {
            return String(value);
        }
    };
    const appOf = (address) => {
        try {
            return new URL(address).host.split(".")[0];
        } catch {
            return "";
        }
    };
    // WHAT A PAGE OF CHAT'S ASKS ITS CLIENT PLUGIN, where it is sent (the dock's page; or the supervisor's frame).
    window.addEventListener(
        "message",
        (e) => {
            const d = e.data;
            if (!d || typeof d !== "object" || d.type !== "CLIENT_PLUGIN_REQUEST" || appOf(e.origin) !== "chat") return;
            say({ way: "asked", channel: String(d.channel ?? ""), id: typeof d.id === "number" ? d.id : null, action: String(d.action ?? ""), method: typeof d.method === "string" ? d.method : "", has: held(textOf(d)) });
        },
        true,
    );
    const doc = `${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 6)}`;
    // WHOSE HOME SAYS IT IS (the dock's own page, at the top of the tab), at every change of it: the moment the
    // device is another account's where the account is changed with no sign-out.
    if (app === "home" && window.top === window) {
        let was;
        const whose = () => {
            const now = window.__home ? (window.__home.account ?? null) : undefined;
            if (now === was) return;
            was = now;
            say({ way: "home", doc, account: now ?? null, known: now !== undefined });
        };
        new MutationObserver(whose).observe(document, { subtree: true, childList: true, characterData: true, attributes: true });
        const eachPicture = () => {
            whose();
            requestAnimationFrame(eachPicture);
        };
        requestAnimationFrame(eachPicture);
        return;
    }
    if (app !== "chat" || window.top === window) return;
    // EVERYTHING CHAT'S FRAME IS SENT.
    window.addEventListener(
        "message",
        (e) => {
            const d = e.data;
            const text = textOf(d);
            const has = held(text);
            const p = d && typeof d === "object" && d.type === "CLIENT_PLUGIN_MESSAGE" && d.payload && typeof d.payload === "object" ? d.payload : undefined;
            say({
                way: "sent",
                doc,
                from: appOf(e.origin),
                kind: p ? String(p.kind) : d && typeof d === "object" && typeof d.type === "string" ? `the dock's ${d.type}` : "other",
                channel: p ? String(d.channel ?? "") : "",
                id: p && typeof p.id === "number" ? p.id : null,
                ok: p && p.kind === "reply" ? p.ok === true : null,
                name: p && typeof p.name === "string" ? p.name : "",
                user: p && p.kind === "state" && p.state && typeof p.state === "object" ? String(p.state.user ?? "") : p && p.kind === "session" ? String(p.user ?? "") : null,
                size: text.length,
                has,
                text: has.length ? around(text, has) : "",
            });
        },
        true,
    );
    // (When this document ends: said of a change of account, where the dock takes one page of Chat's away for another.)
    window.addEventListener("pagehide", () => say({ way: "gone", doc }), true);
    // EVERYTHING CHAT'S FRAME HOLDS, at every change of it: its markup, what its fields hold, and its own address.
    let last = "";
    let fields = "";
    const look = () => {
        const top = document.documentElement;
        if (!top) return;
        const whole = `${top.outerHTML}\n${fields}`;
        const has = held(whole);
        // (The address the frame is at is the dock's to give: said apart from what the page itself holds.)
        const address = held(`${location.pathname}${location.search}${location.hash}`);
        const gate = top.querySelector('[data-testid^="gate-"]')?.getAttribute("data-testid") ?? "";
        const rows = top.querySelectorAll('[data-testid="conv-row"]').length;
        const requests = top.querySelectorAll('[data-testid="request-row"]').length;
        const knocks = top.querySelector("[data-knocks]")?.getAttribute("data-knocks") ?? "";
        const list = !!top.querySelector('[data-testid="list"]');
        const key = JSON.stringify([has, address, gate, rows, requests, knocks, list, location.pathname]);
        if (key === last) return;
        last = key;
        say({ way: "screen", doc, path: location.pathname, has, address, gate, rows, requests, knocks, list, text: (document.body?.innerText ?? "").replace(/\s+/g, " ").trim().slice(0, 400), near: has.length ? around(whole, has) : "" });
    };
    new MutationObserver(look).observe(document, { subtree: true, childList: true, characterData: true, attributes: true });
    // (What a field holds is no change of the markup: looked at with each picture the frame draws.)
    const eachPicture = () => {
        const now = Array.from(document.querySelectorAll("input, textarea"), (field) => field.value).join("\n");
        if (now !== fields) {
            fields = now;
            look();
        }
        requestAnimationFrame(eachPicture);
    };
    look();
    requestAnimationFrame(eachPicture);
};

const profiles = [];
/** A browser profile of its own on disk, with a passkey device of its own and one tab. `hears`: the device's ears. */
const profile = async (label, hears = false) => {
    const context = await launch(path.join(RUN, label));
    const f = { label, context, soft: undefined, page: undefined, pushed: [], said: [], notes: [], judged: 0, atSignIn: [], went: [], opened: [] };
    profiles.push(f);
    await firstContact(context, ENGINE);
    f.soft = await softPasskeys(context, { prf: true });
    if (hears) {
        await context.exposeBinding("__walkNote", (_source, text) => {
            try {
                f.notes.push({ ...JSON.parse(text), during: doing });
            } catch {
                // Not a note.
            }
        });
        await context.addInitScript(ears, { marks: MARKS });
    }
    context.on("request", (r) => {
        try {
            if (r.method() === "POST" && new URL(r.url()).pathname.endsWith("/push_transaction")) f.pushed.push(doing);
        } catch {
            // Not an address.
        }
    });
    const listen = (page) => {
        page.on("console", (m) => (m.type() === "error" || m.type() === "warning") && f.said.push(`${clock(Date.now())} ${m.type()}: ${m.text().slice(0, 200)}`));
        page.on("pageerror", (e) => f.said.push(`${clock(Date.now())} pageerror: ${e.message.slice(0, 200)}`));
        // (When the tab arrives at the sign-in page: the borders between one account's time on the device and the next's.)
        page.on("framenavigated", (frame) => frame === page.mainFrame() && hostOf(frame) === `supervisor.${root}` && f.atSignIn.push(Date.now()));
        // (Every place a tab or a window of the profile went to, for what is said of a change of account.)
        page.on("framenavigated", (frame) => {
            if (frame !== page.mainFrame()) return;
            try {
                const u = new URL(frame.url());
                f.went.push({ at: Date.now(), page, where: `${u.host.split(".")[0]}${u.pathname}` });
            } catch {
                // Not an address.
            }
        });
    };
    context.on("page", (page) => f.opened.push({ at: Date.now(), page }));
    context.on("page", listen);
    context.pages().forEach(listen);
    f.page = context.pages()[0] ?? (await context.newPage());
    return f;
};

// ------------------------------------------------------------------ a person at a profile, and what is counted for them
const people = [];
/** A person's stretch at a profile: from here to `leaves`. */
const seat = (label, name, f) => {
    const p = { label, name, f, presses: 0, questions: [], prompts: [f.soft.asked.length, undefined], pushes: [f.pushed.length, undefined] };
    people.push(p);
    return p;
};
const leaves = (p) => {
    p.prompts[1] = p.f.soft.asked.length;
    p.pushes[1] = p.f.pushed.length;
};
const promptsOf = (p) => p.f.soft.asked.slice(...p.prompts).map((a) => `${a.op}@${a.rpId.split(".")[0]}${a.ok ? "" : "(refused)"}`);
const pushesOf = (p) => p.f.pushed.slice(...p.pushes).length;

// ------------------------------------------------------------------ whose a thing is, by when it was there
let dev;
/** The device's clock at: A's tab arriving at the sign-in page after A signed out; C beginning to type B's name; C's tab arriving there after C signed out. */
const border = { afterA: undefined, cKnowsB: undefined, afterC: undefined };
/**
 * THE TURNS OF THE DEVICE after the first seven steps: an account changed WITH NO SIGN-OUT. `who`: "A" or "C";
 * `pressed`: the device's clock at the press that asked for the change; `from`: when Home's own page said it is that
 * account's (Infinity until it does).
 */
const turns = [];
const firstOf = (doc) => dev.notes.find((n) => n.doc === doc)?.at ?? Infinity;
/** When a document of Chat's was first told that it runs as `who`. */
const toldAs = (doc, who) => dev.notes.find((n) => n.doc === doc && n.way === "sent" && (n.kind === "state" || n.kind === "session") && is(n.user, NAMES[who]))?.at ?? Infinity;
/** The document of Chat's a note is of: its own, or (what the page asked, heard in the dock's page) the one the answers on that channel went to. */
const docOf = (n) => n.doc ?? (n.way === "asked" ? dev.notes.find((m) => m.way === "sent" && m.channel && m.channel === n.channel)?.doc : undefined);
/**
 * WHOSE THE DEVICE IS for a note. In the first seven steps by the clock alone: the tab's arrivals at the sign-in page
 * are the borders, and no document lives across one. At a change with no sign-out: a document of Chat's LOADED AFTER
 * THE PRESS is the new account's from its first moment; one that stood before the press is the old account's until
 * Home says the new account (or the page itself is told it runs as it, if that is sooner), and the new one's after.
 */
const ownerOf = (n) => {
    const turn = turns.findLast((t) => t.pressed <= n.at);
    if (turn) {
        if (n.at >= turn.from) return turn.who;
        const doc = n.way === "home" ? undefined : docOf(n);
        if (doc !== undefined && (firstOf(doc) >= turn.pressed || toldAs(doc, turn.who) <= n.at)) return turn.who;
        return turn.before;
    }
    return border.afterA === undefined || n.at < border.afterA ? "A" : border.afterC === undefined || n.at < border.afterC ? "C" : "A";
};
/** Whose things may NOT be in Chat's page on the device for that note. */
const notTheirsFor = (n) => (ownerOf(n) === "A" ? ["C"] : border.cKnowsB !== undefined && n.at >= border.cKnowsB ? ["A"] : ["A", "B"]);
const markOf = (id) => [...MARKS, ...more].find((m) => m.id === id);
const more = [];
/** One more thing that is somebody's, from now on: for the documents loaded after this. */
const alsoTheirs = async (mark) => {
    more.push(mark);
    await dev.context.addInitScript((one) => void (window.__walkMore ??= []).push(one), mark);
};
/** What the page had asked when a message came: `channel:id` -> the method. */
const askedBy = (note) => dev.notes.find((n) => n.way === "asked" && n.action === "call" && n.channel === note.channel && n.id === note.id && n.at <= note.at)?.method;
const whereOf = (n) =>
    n.way === "screen"
        ? `IN CHAT'S PAGE (at ${n.path}; a screen of ${n.rows} conversation(s), ${n.requests} request(s)${n.gate ? `, ${n.gate}` : ""})`
        : n.way === "asked"
          ? `ASKED BY CHAT'S PAGE (${n.action} ${n.method})`
          : `SENT TO CHAT'S PAGE (${n.kind}${n.name ? ` "${n.name}"` : ""}${n.kind === "reply" ? ` to ${askedBy(n) ?? "a call not heard"}` : ""}, from ${n.from})`;
/** The notes not yet judged that hold what is another account's than the one whose time it was: a line for each. */
const judge = () => {
    const lines = [];
    for (; dev.judged < dev.notes.length; dev.judged++) {
        const n = dev.notes[dev.judged];
        if (n.way === "home") continue;
        const no = notTheirsFor(n);
        const doc = docOf(n);
        // THE ADDRESS IS THE DOCK'S: where Home opens Chat's page for an account at the place another account was at
        // (the id of that conversation in the page's address), the id in the address, in what the page then asks
        // with it and in an answer that says it back is SAID, once for a document, and is no find. Whatever else of
        // that account's the page then draws or is answered (a name, a line, a draft) is a find like any other.
        const carried = dev.notes.filter((m) => m.way === "screen" && m.doc === doc && doc !== undefined && m.at <= n.at).flatMap((m) => m.address ?? []);
        const placed = (n.address ?? []).filter((id) => no.includes(markOf(id)?.of));
        if (placed.length && !saidPlaced.has(n.doc)) {
            saidPlaced.add(n.doc);
            console.log(`     SAID the dock opened Chat's page for ${ownerOf(n)} at ${n.path}: ${placed.join(", ")} is in the address the dock gave it (during "${n.during}")`);
        }
        const theirs = (n.has ?? []).filter((id) => no.includes(markOf(id)?.of) && !(markOf(id)?.place && carried.includes(id)));
        if (!theirs.length) continue;
        lines.push(`NOT THEIRS at ${clock(n.at)}, in the time of ${ownerOf(n)}, during "${n.during}": ${theirs.join(", ")} ${whereOf(n)}: "${words(n.way === "screen" ? n.near : n.text).slice(0, 400)}"${n.way === "screen" ? `; the screen read "${n.text}"` : ""}`);
    }
    return lines;
};
const saidPlaced = new Set();
/** Every note of the device's pages that was made before now has arrived. */
const heardAll = async () => {
    if (!dev) return;
    for (const page of dev.context.pages()) for (const frame of page.frames()) await Promise.race([frame.evaluate(() => 0).catch(() => 0), new Promise((r) => setTimeout(r, 1000))]);
};
const since = (from, to = Infinity) => dev.notes.filter((n) => n.at >= from && n.at < to);
/** What the device heard in a stretch, in a line. */
const heardWords = (notes) => {
    const sent = notes.filter((n) => n.way === "sent");
    const count = (kind) => sent.filter((n) => n.kind === kind).length;
    return `${notes.filter((n) => n.way === "asked" && n.action === "call").length} calls asked, ${count("reply")} answers, ${count("live")} items of live queries, ${count("event")} events, ${count("state")} states and ${sent.filter((n) => n.kind.startsWith("the dock's")).length} of the dock's messages heard, ${notes.filter((n) => n.way === "screen").length} screens looked at`;
};
/** The screens of Chat's own that stood before the list, in order (its "Opening Chat…" is none). */
const gatesOf = (notes) => notes.filter((n) => n.way === "screen" && n.gate && n.gate !== "gate-starting").map((n) => n.gate).filter((g, i, all) => g !== all[i - 1]);
const toldOf = (notes) => [...new Set(notes.filter((n) => n.way === "sent" && (n.kind === "state" || n.kind === "session") && n.user).map((n) => n.user))];
const callsOf = (notes) => notes.filter((n) => n.way === "asked" && n.action === "call").map((n) => n.method);
/** What the plugin told the page of what it holds: an answer to a call, or an item of a live query (what this page reads by). */
const fromPlugin = (n) => n.way === "sent" && (n.kind === "reply" || n.kind === "live");

// ------------------------------------------------------------------ a step, and the end
const summary = () => {
    for (const p of people) {
        console.log(`${tag} ${p.label} (${p.name}): presses ${p.presses}; passkey prompts ${promptsOf(p).length}: ${promptsOf(p).join(", ") || "none"}; transactions pushed: ${pushesOf(p)}; questions answered: ${p.questions.map((q) => `${q.app}, put to ${q.to} during "${q.during.slice(0, 40)}": "${q.words.slice(0, 200)}" [${q.pressed}]`).join(" | ") || "none"}`);
        // (A prompt the device refused is a page asking for the passkey where it may not.)
        if (promptsOf(p).some((x) => x.endsWith("(refused)"))) {
            failed += 1;
            console.log(`FAIL ${tag} ${p.label}: a passkey prompt was refused`);
        }
    }
    if (KEEP && (failed || reds.length || outOfTime)) console.log(`${tag} KEEP=1: the run folder is left: ${RUN}`);
    console.log(`${tag} ${passed} ok, ${failed} FAIL, ${reds.length} RED; invitations of the sign-up service used: ${invitations}`);
};
const finish = async () => {
    clearTimeout(limit);
    summary();
    for (const f of profiles) await Promise.race([f.context.close().catch(() => {}), new Promise((r) => setTimeout(r, 10000))]);
    process.exit(failed || reds.length ? 1 : 0);
};
const SHEETS = ["/approve.html", "/ask.html"];
/** An app's frame in Home's dock: a child of Home's page at the app's own host (not a sheet of its). */
const frameOf = (page, app) =>
    page.frames().find((frame) => {
        try {
            const u = new URL(frame.url() || "about:blank");
            return !frame.isDetached() && frame.parentFrame() === page.mainFrame() && u.host === `${app}.${root}` && !SHEETS.includes(u.pathname);
        } catch {
            return false;
        }
    });
const chatMaybe = (p) => frameOf(p.f.page, "chat");
const chat = (p) => {
    const frame = chatMaybe(p);
    check(frame, `Chat's page is not in ${p.name}'s Home`);
    return frame;
};
const dump = async () => {
    let n = 0;
    for (const f of profiles)
        for (const page of f.context.pages()) {
            if (shots) await page.screenshot({ path: `${shots}/fail-${ENGINE}-${VIEW}-${f.label}-${n++}.png` }).catch(() => {});
            console.log(`     ${f.label} at ${page.url().replace(/#.*/, "#<fragment>").slice(0, 200)}: "${words(await page.locator("body").innerText({ timeout: 3000 }).catch(() => "")).slice(0, 400)}"`);
            const frame = frameOf(page, "chat");
            if (frame) console.log(`     ${f.label}'s Chat shows: "${words(await frame.locator("body").innerText({ timeout: 3000 }).catch(() => "")).slice(0, 400)}"`);
            console.log(`       said: ${f.said.slice(-6).join(" || ") || "nothing"}`);
        }
};
/**
 * A step. What its own lines hold ends the walk where it fails (each stands on the one before); `fatal: false`: a
 * step whose HOLDS are what the walk is for (C's first use, A's return, each change with no sign-out, B's sight of
 * C's request), after which THE WALK GOES ON, so that one run says every hold that failed. What the device's ears
 * found of another account's fails the step it was found in, and the walk goes on as well.
 */
const step = async (label, fn, { fatal = true } = {}) => {
    doing = label.slice(0, 70);
    let said, threw;
    try {
        said = await fn();
    } catch (e) {
        threw = e;
    }
    await heardAll();
    const theirs = judge();
    if (!threw && !theirs.length) {
        passed += 1;
        console.log(`ok   ${tag} ${label}${said ? ` — ${said}` : ""}`);
        return true;
    }
    failed += 1;
    console.log(`FAIL ${tag} ${label} — ${[threw ? String(threw?.message ?? threw).slice(0, 3000) : "", theirs.length ? `${theirs.length} time(s) Chat's page on the device held, asked with or was sent what is another account's` : ""].filter(Boolean).join("; AND ")}`);
    for (const line of theirs.slice(0, 16)) console.log(`     ${line}`);
    if (theirs.length) {
        const from = border.afterC ?? border.afterA ?? 0;
        console.log(`     the calls Chat's page made in that account's time so far, in order: ${callsOf(since(from)).join(", ") || "none heard"}`);
    }
    if (threw) {
        await dump();
        if (fatal) await finish();
    }
    return false;
};
const limit = setTimeout(() => {
    // (Nothing is asked of a browser that may be the one that hangs.)
    outOfTime = true;
    failed += 1;
    console.log(`FAIL ${tag} THE WALK'S TIME RAN OUT (${LIMIT_S} s) during "${doing}"`);
    summary();
    process.exit(1);
}, LIMIT_S * 1000);
for (const signal of ["SIGINT", "SIGTERM", "SIGHUP"])
    process.on(signal, () => {
        failed += 1;
        console.log(`FAIL ${tag} the walk was stopped (${signal}) during "${doing}"`);
        process.exit(1);
    });

// ------------------------------------------------------------------ looking, then pressing what is drawn
/** Where a thing is once it has stopped moving: the same box on two pictures in a row, 3 s at the most. */
const atRest = async (page, loc) => {
    let box = await loc.boundingBox();
    for (const end = Date.now() + 3000; Date.now() < end; ) {
        await page.evaluate(() => new Promise((shown) => requestAnimationFrame(() => requestAnimationFrame(shown)))).catch(() => {});
        const next = await loc.boundingBox();
        const still = !!box && !!next && box.x === next.x && box.y === next.y && box.width === next.width && box.height === next.height;
        box = next;
        if (still) break;
    }
    return box;
};
const AGREE = /^(Allow|Approve|Continue|Yes|OK)/;
/** The sheets already answered: a question is pressed once. */
const answered = new WeakSet();
/**
 * A QUESTION PUT TO THE PERSON over the app (Home's sheet, with the asking app's own page in it): answered as a
 * person who agrees answers it, with the sheet's own button, once; written down with its words. Whether one was up.
 */
const answer = async (p) => {
    const page = p.f.page;
    for (const frame of page.frames()) {
        let u;
        try {
            u = new URL(frame.url() || "about:blank");
        } catch {
            continue;
        }
        if (frame.parentFrame() !== page.mainFrame() || !SHEETS.includes(u.pathname) || frame.isDetached()) continue;
        const buttons = frame.locator("button:visible");
        const count = await buttons.count().catch(() => 0);
        for (let i = 0; i < count; i++) {
            const button = buttons.nth(i);
            const says = words(await button.innerText().catch(() => ""));
            if (!AGREE.test(says)) continue;
            if (answered.has(frame)) return true;
            answered.add(frame);
            const asked = { to: (await homeAccount(page)) ?? "nobody", app: u.host.split(".")[0], words: words(await frame.locator("body").innerText().catch(() => "")), pressed: says, during: doing, bar: words(await page.locator("#ask-app").innerText().catch(() => "")) };
            p.questions.push(asked);
            await press(p, button, `${asked.app}'s question ("${asked.bar}")`, { sheet: true });
            return true;
        }
    }
    return false;
};
/**
 * A press on what is drawn (`loc`: of the page `on`, the person's tab unless said, or of a frame of it). Not in the
 * window without scrolling: a RED (`list`: a row of a list, which a person scrolls to). A question that stands over
 * the page is answered first, as a person must.
 */
const press = async (p, loc, what, { on = p.f.page, list = false, sheet = false } = {}) => {
    if (!sheet && on === p.f.page) await answer(p).catch(() => false);
    loc = loc.first();
    await loc.waitFor({ state: "visible", timeout: T });
    const label = words(await loc.innerText().catch(() => "")) || words(await loc.getAttribute("aria-label").catch(() => "")) || "(no words)";
    // (A frame's element is measured in the page's window: Playwright gives the box so.)
    const box = await atRest(on, loc);
    const vp = on.viewportSize() ?? { width: W, height: H };
    const outside = !box || box.y < 0 || box.y + box.height > vp.height + 0.5 || box.x < 0 || box.x + box.width > vp.width + 0.5;
    if (outside && !list) red(`NOT IN THE WINDOW without scrolling: ${what}: "${label}" — ${VIEW}: at y ${Math.round(box?.y ?? -1)} to ${Math.round((box?.y ?? 0) + (box?.height ?? 0))} of ${vp.height}`);
    // (The click is Playwright's own: it is refused where something else is drawn over the thing. A QUESTION THAT
    // CAME UP OVER THE PAGE MEANWHILE is what a person would then answer first: it is answered, and the press is made.)
    for (const end = Date.now() + T; ; ) {
        const refused = await loc.click({ timeout: 5000 }).then(
            () => undefined,
            (e) => e,
        );
        if (!refused) break;
        if (sheet || on !== p.f.page || Date.now() >= end || !/Timeout/.test(String(refused.message))) throw refused;
        await answer(p).catch(() => false);
    }
    p.presses += 1;
    return label;
};
/** Writes `text` into a field as a person does: a press in it, then the keys. */
const type = async (p, loc, text, what, { on = p.f.page } = {}) => {
    await press(p, loc, what, { on });
    await on.keyboard.type(text, { delay: 15 });
};
const until = async (what, done, ms = T, between = async () => {}) => {
    for (const end = Date.now() + ms; ; ) {
        const got = await done();
        if (got) return got;
        check(Date.now() < end, `${what}: not in ${ms / 1000} s`);
        await between();
        await new Promise((r) => setTimeout(r, 250));
    }
};
/** Waits for `done`, answering what the person is asked meanwhile. */
const through = (p, what, done, ms = 90000) => until(what, done, ms, () => answer(p).catch(() => false));

// ------------------------------------------------------------------ Home: who it is, its home screen, the sign-in page
const homeAccount = (page) => page.evaluate(() => window.__home?.account ?? null).catch(() => undefined);
/** The tab of the profile in which Home is `name`'s (under either text of the account), if any. */
const homeAs = async (f, name) => {
    for (const page of f.context.pages()) {
        if (page.isClosed() || hostOf(page) !== `home.${root}` || new URL(page.url()).pathname.startsWith("/common/enter")) continue;
        if (is(await homeAccount(page), name)) return page;
    }
    return undefined;
};
const signedOutHome = async (page) => hostOf(page) === `home.${root}` && (await homeAccount(page)) === null && (await page.getByText("Sign up / Sign in", { exact: true }).first().isVisible().catch(() => false));
const atSignInPage = async (page) => hostOf(page) === `supervisor.${root}` && (await page.locator("#view-welcome:not([hidden]) #start-providers button, #acct-list:not([hidden]) [data-signup], button.si-btn:visible").first().isVisible().catch(() => false));
/** The vault's page, wherever it is (a window of its own, or the tab), from the press that opens it until `done()`. */
const throughVault = (p, done, what, ms = 150000) => {
    let acted = "";
    return until(what, done, ms, async () => {
        for (const v of p.f.context.pages()) {
            if (v.isClosed() || hostOf(v) !== `vault.${root}`) continue;
            try {
                const title = words(await v.locator("#title").innerText().catch(() => ""));
                if (title !== "The account was not created" && (await v.locator("#act:not([hidden])").isVisible().catch(() => false))) {
                    const label = words(await v.locator("#act").innerText().catch(() => ""));
                    if (`${title}/${label}` !== acted) {
                        acted = `${title}/${label}`;
                        await press(p, v.locator("#act"), `the vault's page, "${title}"`, { on: v });
                    }
                } else if (await v.locator("#fb-keep:not([hidden]) #fb-kept").isVisible().catch(() => false)) await press(p, v.locator("#fb-kept"), "the vault's page: the passkey is kept", { on: v });
            } catch {
                // (The vault's page went on meanwhile: looked at again.)
            }
        }
    });
};
/**
 * THE SIGN-IN PAGE, IN THE TAB. Where the dock has taken the tab there by itself nothing is pressed; where Home is
 * nobody's and offers it, Home's own "Sign up / Sign in". How it was reached.
 */
const toSignInPage = async (p) => {
    const page = p.f.page;
    if (await atSignInPage(page)) return "the tab was at the sign-in page already";
    if (hostOf(page) !== `home.${root}`) await page.goto(`${HOME}/`);
    await press(p, page.getByText("Sign up / Sign in", { exact: true }), "Home, signed out");
    await until("the sign-in page did not come", () => atSignInPage(page));
    return 'by Home\'s "Sign up / Sign in"';
};
/** What the sign-in page offers to press. */
const offersOf = async (page) => (await page.locator("button.si-btn:visible").allInnerTexts().catch(() => [])).map(words);
/** A NEW ACCOUNT by the host's sign-up, from the sign-in page (as Supervisor ui/e2e/two-accounts.mjs walks it): ends in Home as `p.name`. */
const signUp = async (p) => {
    const page = p.f.page;
    const from = promptsOf(p).length;
    // (A browser that lists an account: the way to a new one is a row under the accounts.)
    await press(p, page.locator('#view-welcome:not([hidden]) #start-providers button, #acct-list:not([hidden]) [data-signup="provider"]'), "the sign-in page: a new account");
    await page.waitForURL((u) => u.host === `x-signup.${root}`, { timeout: T });
    await press(p, page.locator("#providers button >> nth=0"), "the sign-up service's page");
    invitations += 1;
    await page.waitForURL((u) => u.host === `invite.${root}` && u.pathname.startsWith("/i/"), { timeout: T });
    await type(p, page.locator("form #handle:not([disabled])"), p.name, "the invite's page: the name");
    await page.waitForFunction((want) => document.getElementById("handle-says")?.textContent?.includes(`${want} is free`), p.name, { timeout: T });
    await press(p, page.locator('form button[type="submit"]'), "the invite's page");
    const home = await throughVault(p, () => homeAs(p.f, p.name), `the sign-up did not end in Home as ${p.name}`);
    if (page !== home) await page.close().catch(() => {});
    p.f.page = home;
    const prompts = promptsOf(p).slice(from);
    check(prompts.filter((x) => x === "create@vault").length === 1, `signing up asked for the passkey: ${prompts.join(", ") || "never"} (looked for: once to make it)`);
    return `in Home as ${await homeAccount(home)}; the passkey was asked: ${prompts.join(", ")}`;
};
/** Home has settled as `p.name`: the store said the account's apps, and whether a welcome applies is decided. */
const settled = (p) =>
    until(`Home did not settle as ${p.name} (the store's word of the account's apps, and whether a welcome applies)`, () =>
        p.f.page.evaluate((texts) => texts.includes(window.__home?.account) && window.__home?.store?.read === true && window.__home?.welcomeKnown === "decided", textsOf(p.name)).catch(() => false),
    );
const homeScreenUp = (page) =>
    page
        .evaluate(() => {
            const track = document.querySelector("#launcher-root:not([hidden]) #track");
            return !!track && track.getClientRects().length > 0 && !!track.querySelector(".slot");
        })
        .catch(() => false);
/**
 * HOME'S HOME SCREEN IN FRONT, as a person gets there (as Mail e2e/tonight.mjs has it): from the store's list by its
 * "‹ Home"; with an app's page in front by the network's button, the bar's first, and its row "Home". Where it is in
 * front already nothing is pressed.
 */
const homeScreen = async (p) => {
    const page = p.f.page;
    if (await homeScreenUp(page)) return;
    if (await page.locator("#store-screen:not([hidden]) #store-back").isVisible().catch(() => false)) await press(p, page.locator("#store-back"), 'the store\'s list: "‹ Home"');
    else {
        if (!(await page.locator("#panel-net.open").count())) await press(p, page.locator("#net"), "Home's bar: the network's button");
        await press(p, page.locator('#panel-net.open [data-do="desktop"]:visible'), 'the network\'s panel: "Home"');
    }
    await until("Home's home screen did not come to the front", () => homeScreenUp(page));
};
/** CHAT, ADDED AS A PERSON ADDS AN APP: the App Store's icon on the home screen, "Chat" in the list's search, the row's "Add". What the row said. */
const addChat = async (p) => {
    const page = p.f.page;
    await homeScreen(p);
    await press(p, page.locator('#track .slot[data-key="appstore"] .launch'), "the home screen: the App Store's icon");
    await page.locator("#store-screen:not([hidden])").waitFor({ state: "visible", timeout: T });
    await type(p, page.locator("#store-find"), "Chat", "the store's list: Search apps");
    await until(`the store's list did not narrow to "Chat" with Chat's row in it`, () =>
        page.evaluate(() => {
            const names = [...document.querySelectorAll("#store-list .store-row .app-words b")].map((b) => (b.textContent ?? "").toLowerCase().replace(/\s+/g, ""));
            return names.length > 0 && names.every((name) => name.startsWith("chat")) && !!document.querySelector('#store-list [data-store-app="chat"]');
        }),
    );
    const row = page.locator('#store-list [data-store-app="chat"]');
    const said = words(await row.first().innerText());
    await press(p, row.locator('[data-add="chat"]'), "the store's row of Chat: Add");
    await through(p, `the store's row of Chat did not come to offer "Open" after "Add" (it reads "${said}")`, () => row.locator('a.app-open[data-open="chat"]').first().isVisible().catch(() => false));
    return said;
};
/** Chat in front in Home, with a page of its own there. */
const chatInFront = async (p) => (await p.f.page.evaluate(() => window.__home?.active).catch(() => null)) === "chat" && !!chatMaybe(p);
/** CHAT, OPENED BY ITS ICON on Home's home screen. */
const openByIcon = async (p) => {
    await homeScreen(p);
    await press(p, p.f.page.locator('#track .slot[data-key="chat"] .launch'), "the home screen: Chat's icon");
    await until(`Chat did not come up in Home for ${p.name}`, () => chatInFront(p), 90000);
    check(new URL(p.f.page.url()).host === `home.${root}`, `Chat is shown at ${p.f.page.url()}, not in Home`);
};

// ------------------------------------------------------------------ Chat's page, in Home's dock
const at = (p, id) => chat(p).locator(`[data-testid="${id}"]:visible`).first();
const shows = (p, selector) => async () => (await chatMaybe(p)?.locator(selector).first().isVisible().catch(() => false)) || undefined;
const bubble = (p, text) => chat(p).locator('[data-testid="message"]', { hasText: text }).first();
const stateOf = (p, text) =>
    bubble(p, text)
        .getAttribute("data-state")
        .catch(() => null);
const requestOf = (p, text) => chat(p).locator('[data-testid="request-row"]', { hasText: text }).first();
/**
 * The account a row of the list (a conversation or a request) is with, as the page wrote it: the account it names
 * (`@name`), or, where the row has only a title, the title's words (a hashed account's row is titled with the text of
 * its number). Compared under either text of the account (`is`).
 */
const accountOf = (row) => row.evaluate((el) => el.querySelector("[data-account]")?.getAttribute("data-account") ?? (el.querySelector(".row-title")?.textContent ?? "").trim(), undefined, { timeout: T });
/**
 * THE FIRST USE: "Set up Chat" is the one screen and has one button; the press; what is asked then (Files: may Chat
 * keep its file) is answered; the list, which is empty.
 */
const firstUse = async (p) => {
    await until(`Chat's first screen ("Set up Chat") did not come for ${p.name}`, shows(p, '[data-testid="gate-setup"]'), T);
    const buttons = await chat(p).locator('[data-testid="gate-setup"] button:visible').allInnerTexts();
    check(buttons.length === 1, `the first screen has ${buttons.length} buttons: ${buttons.join(" / ")}`);
    const before = { questions: p.questions.length, pushed: p.f.pushed.length };
    await press(p, chat(p).locator('[data-testid="gate-setup"] button'), "Chat's first screen");
    await through(p, `${p.name}'s Chat did not come to its own screens after "Set up Chat"`, shows(p, '[data-testid="shell"]'), 120000);
    // (Brought to an address of Chat's that is nothing of this account's, on a phone the list is behind that page's one link.)
    let missing = "";
    if (!(await shows(p, '[data-testid="list"]')()) && (await shows(p, '[data-testid="conversation-missing"]')())) {
        missing = words(await chat(p).locator('[data-testid="conversation-missing"]').first().innerText());
        await press(p, chat(p).locator('[data-testid="conversation-missing"] a'), "Chat: the page of a conversation that is not there");
    }
    await until(`${p.name}'s list did not come`, shows(p, '[data-testid="list"]'), T);
    const empty = words(await chat(p).locator('[data-testid="list-empty"]').first().innerText({ timeout: T }));
    return `one button ("${words(buttons[0])}"); asked then: ${p.questions.slice(before.questions).map((q) => `${q.app}: "${q.words.slice(0, 120)}" [${q.pressed}]`).join(" | ") || "nothing"}; ${p.f.pushed.length - before.pushed} transaction(s); ${missing ? `Chat said "${missing}" of the address it was opened at; ` : ""}the list: "${empty}"`;
};
/** "New message", the account's name typed, its row: the conversation, and its id. */
const startWith = async (p, peer) => {
    await press(p, at(p, "nav-new"), "Chat: New message");
    if (p === C) border.cKnowsB = Date.now();
    await type(p, at(p, "people-filter"), peer, "New message: the search");
    const found = chat(p).locator(textsOf(peer).map((text) => `[data-testid="person"][data-person="${text}"]`).join(", ")).first();
    await through(p, `${peer} was not found`, async () => (await found.isVisible().catch(() => false)) || undefined, T);
    const state = await found.getAttribute("data-state");
    await press(p, found, `New message: ${peer}`, { list: true });
    await until("the conversation did not open", shows(p, '[data-testid="conversation"]'), T);
    return { conv: await chat(p).locator('[data-testid="conversation"]').first().getAttribute("data-conv"), state };
};
/** Writes `text` in the open conversation and presses Send; waits until its bubble says it was sent. Its state. */
const send = async (p, text) => {
    await type(p, at(p, "composer-text"), text, "the message field");
    // (The button sends at every width; on a phone Enter makes a line.)
    await press(p, at(p, "send"), "Send");
    return through(p, `${p.name}'s "${text}" was not sent (its bubble says "${await stateOf(p, text)}")`, async () => (["sent", "delivered", "read"].includes(await stateOf(p, text)) ? stateOf(p, text) : undefined), 60000);
};
/**
 * "SIGN OUT", in the account's menu of Home's bar: with what is in front as it is, or (`fromHome`) from Home's home
 * screen. Where the tab rests then: at the sign-in page ("sign-in": the dock sent it there, or that page asked and
 * was answered) or in Home as nobody ("home"). The device's clock at the press.
 */
const signOut = async (p, { fromHome }) => {
    const page = p.f.page;
    if (fromHome) await homeScreen(p);
    await press(p, page.locator("#me"), "Home's bar: the account's button");
    // (The menu's rows, top to bottom, as it reads when "Sign out" is pressed: said, since the menu is Home's and its length is not the same every time.)
    const menu = await page.evaluate(() => [...document.querySelectorAll("#panel-me.open .head, #panel-me.open .item, #panel-me.open .said")].map((el) => (el.textContent ?? "").replace(/\s+/g, " ").trim().slice(0, 40))).catch(() => []);
    const pressed = Date.now();
    await press(p, page.locator('#panel-me.open [data-do="sign-out"]:visible'), 'the account\'s menu: "Sign out"');
    let asks = 0,
        nobodySince = 0;
    const rests = await until(`"Sign out" left the tab neither in Home as nobody nor at the sign-in page`, async () => {
        if (hostOf(page) === `supervisor.${root}`) {
            // (Where the sign-out could not be done by Home's own frame the sign-in page asks, and the person answers.)
            if (await page.locator("#leave-go").isVisible().catch(() => false)) {
                asks += 1;
                await press(p, page.locator("#leave-go"), 'the sign-in page\'s question, "Log out?"');
                return undefined;
            }
            return (await atSignInPage(page)) ? "sign-in" : undefined;
        }
        if (!(await signedOutHome(page))) return void (nobodySince = 0);
        nobodySince ||= Date.now();
        // (With an app in front that answers only somebody the dock takes the tab on by itself: it is given the time to.)
        return fromHome || Date.now() - nobodySince >= 8000 ? "home" : undefined;
    }, 90000);
    leaves(p);
    return { rests, pressed, asks, menu };
};
/**
 * WHERE THE PERSON IS once Home has stopped changing what is in front: in Chat (a screen of Chat's own is drawn), or
 * elsewhere; with Home's own word of where.
 */
const landed = async (p) => {
    const page = p.f.page;
    const state = () => page.evaluate(() => ({ path: location.pathname, active: window.__home?.active ?? null, carried: window.__home?.carried ?? null, stray: window.__home?.stray ?? null, open: window.__home?.open ?? [], frames: window.__home?.frames ?? [] })).catch(() => ({}));
    let was = "",
        sinceSame = Date.now();
    const where = await until("where the tab landed did not come to rest", async () => {
        if ((await chatInFront(p)) && (await shows(p, '[data-testid^="gate-"]:not([data-testid="gate-starting"]), [data-testid="shell"]')())) return "chat";
        const now = JSON.stringify(await state());
        if (now !== was) (was = now), (sinceSame = Date.now());
        return Date.now() - sinceSame >= 4000 ? "elsewhere" : undefined;
    });
    return { inChat: where === "chat", ...(await state()) };
};
/**
 * THE ACCOUNT'S OWN LIST AND CONVERSATION, as they are when it comes to Chat again (`how`: the words for when): HELD.
 * The conversation `conv`, with B (by number), is in the list and is the only thing in the list; opened, where it is
 * not open already, it holds the lines `mine` as the account's own and `theirs` as the other's. What the message
 * field holds is read, for the caller.
 */
const ownChat = async (p, { who, conv, mine, theirs, how, others }) => {
    await through(p, `${who}'s Chat did not come to its own screens`, shows(p, '[data-testid="shell"]'), 120000);
    const open = async () => (await shows(p, `[data-testid="conversation"][data-conv="${conv}"]`)()) === true;
    await until(`${who}'s Chat drew neither its list nor a conversation`, async () => (await shows(p, '[data-testid="list"]')()) || (await shows(p, '[data-testid="conversation"], [data-testid="conversation-missing"]')()), T);
    // AT THE ADDRESS OF THE OTHER ACCOUNT'S CONVERSATION (`others`: its id; the dock opens Chat there after a change of
    // account with no sign-out) CHAT SAYS THAT THERE IS NO SUCH CONVERSATION, and draws none: HELD. (What a page
    // there holds or is sent of the other account's, a name, a line, a draft, is the ears' to find.)
    if (others && new URL(p.f.page.url()).pathname.includes(others)) {
        await until("it did not", shows(p, '[data-testid="conversation-missing"]'), T).catch(async () => check(false, `AT THE ADDRESS OF THE OTHER ACCOUNT'S CONVERSATION CHAT DID NOT SAY THAT THERE IS NONE ${how}; it reads "${words(await chat(p).locator("body").innerText().catch(() => "")).slice(0, 300)}"`));
        check(!(await shows(p, `[data-testid="conversation"][data-conv="${others}"]`)()), `CHAT DREW THE OTHER ACCOUNT'S CONVERSATION (${others}) FOR ${who} ${how}`);
    }
    // (Brought to an address of Chat's that is no conversation of this account's, Chat says so: its words, for the caller.)
    const missing = (await shows(p, '[data-testid="conversation-missing"]')()) ? words(await chat(p).locator('[data-testid="conversation-missing"]').first().innerText()) : "";
    // (A phone shows one thing: from a conversation the list is one press back; from that page, its one link.)
    if (!(await shows(p, '[data-testid="list"]')())) {
        if (missing) await press(p, chat(p).locator('[data-testid="conversation-missing"] a'), "Chat: the page of a conversation that is not there");
        else await press(p, at(p, "back"), "Chat: back to the list");
    }
    await until(`${who}'s list did not come`, shows(p, '[data-testid="list"]'), T);
    const row = chat(p).locator(`[data-testid="conv-row"][data-conv="${conv}"]`).first();
    await row.waitFor({ state: "visible", timeout: T }).catch(async () => check(false, `${who}'S CONVERSATION WITH B IS NOT IN ${who}'S LIST ${how}; the list reads "${words(await chat(p).locator('[data-testid="list"]').first().innerText().catch(() => "")).slice(0, 300)}"`));
    const withB = await accountOf(row);
    check(is(withB, B.name), `${who}'s conversation is said to be with ${withB}: looked for ${B.name}`);
    const counted = { rows: await chat(p).locator('[data-testid="conv-row"]').count(), requests: await chat(p).locator('[data-testid="request-row"]').count() };
    check(counted.rows === 1 && counted.requests === 0, `${who}'s list has ${counted.rows} conversation(s) and ${counted.requests} request(s): looked for the one with B`);
    const wasOpen = await open();
    if (!wasOpen) await press(p, row, "Chat: the conversation with B", { list: true });
    await until(`${who}'s conversation with B did not open`, shows(p, `[data-testid="conversation"][data-conv="${conv}"]`), T);
    for (const line of mine) {
        const own = bubble(p, line);
        await own.waitFor({ state: "visible", timeout: T }).catch(async () => check(false, `${who}'S LINE IS NOT IN THE CONVERSATION ${how}; it reads "${words(await chat(p).locator('[data-testid="conversation"]').first().innerText().catch(() => "")).slice(0, 300)}"`));
        check(/\bmine\b/.test((await own.getAttribute("class")) ?? ""), `${who}'s line is not drawn as ${who}'s own`);
    }
    for (const line of theirs) {
        const other = bubble(p, line);
        await other.waitFor({ state: "visible", timeout: T }).catch(() => check(false, `B'S ANSWER IS NOT IN THE CONVERSATION ${how}`));
        check(!/\bmine\b/.test((await other.getAttribute("class")) ?? ""), `B's answer is drawn as ${who}'s own`);
    }
    const draft = await at(p, "composer-text").inputValue().catch(() => "(the field could not be read)");
    return { withB, wasOpen, draft, missing };
};
// ------------------------------------------------------------------ LIVE: what comes with nothing pressed; a reload
/** Every note of a profile's pages that was made before now has arrived. */
const heardIn = async (f) => {
    for (const page of f.context.pages()) for (const frame of page.frames()) await Promise.race([frame.evaluate(() => 0).catch(() => 0), new Promise((r) => setTimeout(r, 1000))]);
};
/** The conversation `conv` open in the person's Chat: from the list (a phone: one press back to it first) by its row. Whether it was pressed for. */
const inConversation = async (p, conv, whose) => {
    const open = shows(p, `[data-testid="conversation"][data-conv="${conv}"]`);
    if (await open()) return false;
    if (!(await shows(p, '[data-testid="list"]')())) await press(p, at(p, "back"), "Chat: back to the list");
    await press(p, chat(p).locator(`[data-testid="conv-row"][data-conv="${conv}"]`), `Chat: the conversation with ${whose}`, { list: true });
    await until(`the conversation with ${whose} did not open`, open, T);
    return true;
};
/** Away from the open conversation, still in Chat: "New message" (the list stays beside it); on a phone, back to the list. Which. */
const elsewhere = async (p) => {
    const phone = await shows(p, '[data-testid="back"]')();
    if (phone) await press(p, at(p, "back"), "Chat: back to the list");
    else await press(p, at(p, "nav-new"), "Chat: New message");
    await until(`${p.name}'s conversation did not close`, async () => !(await shows(p, '[data-testid="conversation"]')()), T);
    return phone ? "at the list" : 'at "New message", the list beside it';
};
/**
 * A LINE COMES LIVE: `write()` (the other person writes `text` and sends it; the state of their bubble) while `to`
 * has the conversation open and presses nothing. HELD: the line is on `to`'s screen within LIVE_MS of the writer's
 * bubble saying it was sent; it came to the page in an item of a live query the page had asked for BEFORE the line
 * was written (so: the same document, and no query opened for it: a reload or a read on a clock brings it otherwise);
 * and the page is at the address it was at. What the page asked its plugin meanwhile is said.
 */
const comesLive = async (to, { conv, text, mark, write }) => {
    check((await shows(to, `[data-testid="conversation"][data-conv="${conv}"]`)()) === true, `${to.label}'s conversation is not open`);
    const address = await chat(to).evaluate(() => location.href);
    const began = Date.now();
    const state = await write();
    const sent = Date.now();
    await until(`"${text}" DID NOT COME TO ${to.label}'S OPEN CONVERSATION with nothing pressed there`, async () => (await bubble(to, text).isVisible().catch(() => false)) || undefined, LIVE_MS);
    const took = Date.now() - sent;
    await heardIn(to.f);
    const notes = to.f.notes.filter((n) => n.at >= began);
    /** When the page asked for the live query an item is of: the last asking of that number before the item. */
    const askedAt = (n) => to.f.notes.findLast((q) => q.way === "asked" && q.action === "live" && q.channel === n.channel && q.id === n.id && q.at <= n.at)?.at;
    const brought = notes.filter((n) => n.way === "sent" && n.has.includes(mark));
    const standing = brought.filter((n) => n.kind === "live" && askedAt(n) < began);
    check(
        standing.length > 0,
        `"${text}" CAME TO ${to.label}'S PAGE IN NO ITEM OF A LIVE QUERY THE PAGE HAD OPEN BEFORE THE LINE WAS WRITTEN: what brought it: ${brought.map((n) => `${n.kind}${n.kind === "live" ? ` of query ${n.id}, asked for ${askedAt(n) === undefined ? "at a time not heard" : `${askedAt(n) < began ? "before" : "AFTER"} the line was written`}` : ""}`).join("; ") || "nothing the ears heard"}`,
    );
    const now = await chat(to).evaluate(() => location.href);
    check(now === address, `${to.label}'S PAGE WENT TO ANOTHER ADDRESS while the line came: it was at ${address} and is at ${now}`);
    const asked = notes.filter((n) => n.way === "asked").map((n) => (n.action === "call" ? n.method : n.action));
    return `the writer's bubble says "${state}"; on ${to.label}'s screen ${took} ms after that, nothing pressed; it came in ${standing.length} item(s) of live quer${new Set(standing.map((n) => n.id)).size === 1 ? "y" : "ies"} ${[...new Set(standing.map((n) => n.id))].join(", ")}, asked for ${Math.round((began - Math.max(...standing.map(askedAt))) / 1000)} s or more before the line was written; the page stayed at its address; meanwhile it asked its plugin: ${asked.join(", ") || "nothing"}`;
};
/**
 * THE BROWSER'S OWN RELOAD of the person's tab, and Chat's own screens in front again (opened by its icon where Home
 * does not bring it back). What was asked meanwhile, in words.
 */
const reloaded = async (p) => {
    const before = { prompts: promptsOf(p).length, questions: p.questions.length, pushed: p.f.pushed.length };
    await p.f.page.reload({ waitUntil: "domcontentloaded", timeout: T });
    await throughVault(p, async () => (is(await homeAccount(p.f.page), p.name) ? true : undefined), `Home did not come back as ${p.name} after the reload`, 120000);
    const where = await landed(p);
    if (!where.inChat) await openByIcon(p);
    await through(p, `${p.name}'s Chat did not come to its own screens after the reload`, shows(p, '[data-testid="shell"]'), 120000);
    return `Home ${where.inChat ? "brought Chat back by itself" : "came back without Chat in front: opened by its icon"}; passkey prompts: ${promptsOf(p).slice(before.prompts).join(", ") || "none"}; questions: ${p.questions.slice(before.questions).map((q) => `${q.app} [${q.pressed}]`).join(", ") || "none"}; transactions: ${p.f.pushed.length - before.pushed}`;
};
/** HELD: the conversation shows the lines `mine` as the person's own and `theirs` as the other's, within a minute. Whether its row was pressed for. */
const history = async (p, { conv, whose, mine, theirs, how }) => {
    const pressed = await inConversation(p, conv, whose);
    let wrong = [];
    await until(
        "the lines",
        async () => {
            wrong = [];
            for (const [lines, own] of [
                [mine, true],
                [theirs, false],
            ])
                for (const line of lines) {
                    const drawn = bubble(p, line);
                    if (!(await drawn.isVisible().catch(() => false))) wrong.push(`"${line}" is not there`);
                    else if (/\bmine\b/.test((await drawn.getAttribute("class").catch(() => "")) ?? "") !== own) wrong.push(`"${line}" is drawn as ${own ? "the other's" : `${p.label}'s own`}`);
                }
            return !wrong.length || undefined;
        },
        T,
    ).catch(async () => check(false, `${p.label}'S CONVERSATION DOES NOT SHOW ITS HISTORY ${how}: ${wrong.join("; ")}; it reads "${words(await chat(p).locator("body").innerText().catch(() => "")).slice(0, 300)}"`));
    return pressed;
};
const shot = async (p, name) => {
    if (shots) await p.f.page.screenshot({ path: `${shots}/${ENGINE}-${VIEW}-${p.label.replace(/\s+/g, "-")}-${name}.png` }).catch(() => {});
};

// ------------------------------------------------------------------ the walk
let A, B, C, A2;
let convAB, convBA, convCB;
/** The device's clock when A's "Sign out" was pressed, and when C's was. */
let outA, outC;
try {
    // (B's profile hears as well, for the live steps: which message brought a line to B's page. What is another
    // account's is judged on the device only.)
    const other = await profile("b", true);
    dev = await profile("device", true);
    B = seat("B", NAMES.B, other);
    A = seat("A", NAMES.A, dev);
} catch (e) {
    console.log(`FAIL ${tag} the browsers did not start — ${String(e?.message ?? e).slice(0, 600)}`);
    for (const f of profiles) await f.context.close().catch(() => {});
    removeRun();
    process.exit(1);
}
// (After the browsers were started, so that it runs after what ends them: the folder is removed whatever ends the walk.)
process.on("exit", removeRun);

for (const p of [B, A])
    await step(`${p.label} (${p.name}) signs up from Home by the host's sign-up, with a passkey${p === A ? ", ON THE DEVICE" : ", in a profile of their own"}`, async () => {
        await p.f.page.goto(`${HOME}/`);
        await toSignInPage(p);
        return signUp(p);
    });
for (const p of [B, A])
    await step(`${p.label} adds Chat from the App Store's list on Home's home screen, opens it by its icon and meets a first use: "Set up Chat", then an empty list`, async () => {
        await settled(p);
        const row = await addChat(p);
        await openByIcon(p);
        const said = await firstUse(p);
        await shot(p, "first-use");
        return `the store's row: "${row.slice(0, 100)}"; ${said}`;
    });

await step(`A starts a conversation with ${B.name} by the account's name and sends "${LINE_A}"`, async () => {
    const started = await startWith(A, B.name);
    convAB = started.conv;
    check(/^[0-9a-f]{32}$/.test(convAB ?? ""), `the conversation's id reads ${convAB}`);
    await alsoTheirs({ id: "the id of A's conversation with B", text: convAB, of: "A", place: true });
    return `${B.name} was found as "${started.state}"; the bubble says "${await send(A, LINE_A)}"; the conversation is ${convAB}`;
});
await step(`B sees a request that is A's (by number), accepts it, reads "${LINE_A}" and answers "${ANSWER_B}"`, async () => {
    const request = requestOf(B, LINE_A);
    await through(B, `no request with A's line in B's list`, async () => (await request.isVisible().catch(() => false)) || undefined, 90000);
    const fromA = await accountOf(request);
    check(is(fromA, A.name), `the request is said to be from ${fromA}: looked for ${textsOf(A.name).join(" or ")}`);
    await press(B, request.locator("button", { hasText: "Accept" }), "the request: Accept", { list: true });
    await through(B, `B's conversation with A's line did not open`, async () => (await bubble(B, LINE_A).isVisible().catch(() => false)) || undefined, T);
    convBA = await chat(B).locator('[data-testid="conversation"]').first().getAttribute("data-conv");
    return `the request names ${fromA}; B's bubble says "${await send(B, ANSWER_B)}"`;
});
// ------------------------------------------------------------------ 3a to 3d: LIVE
await step(
    `LIVE: A sends "${LINE_A2}"; B, who has the conversation open, is shown it with nothing pressed, by a live query that was open already, at the same address`,
    async () => comesLive(B, { conv: convBA, text: LINE_A2, mark: "A's second line", write: () => send(A, LINE_A2) }),
    { fatal: false },
);
await step(
    `LIVE: B is elsewhere in Chat; A sends "${LINE_A3}"; B's row for A is marked with ONE line not read, nothing pressed; the mark goes when B opens the conversation`,
    async () => {
        const where = await elsewhere(B);
        const row = chat(B).locator(`[data-testid="conv-row"][data-conv="${convBA}"]`).first();
        await row.waitFor({ state: "visible", timeout: T });
        const unread = row.locator('[data-testid="unread"]');
        const state = await send(A, LINE_A3);
        const sent = Date.now();
        let reads = "";
        await until("the mark", async () => ((reads = (await unread.isVisible().catch(() => false)) ? words(await unread.innerText().catch(() => "")) : "") === "1" ? true : undefined), LIVE_MS).catch(async () =>
            check(false, `B'S ROW FOR A WAS NOT MARKED WITH ONE LINE NOT READ in ${LIVE_MS / 1000} s after A's bubble said "${state}", B being ${where}: it bears ${reads ? `the mark "${reads}"` : "no mark"}; the row reads "${words(await row.innerText().catch(() => ""))}"`),
        );
        const took = Date.now() - sent;
        const marked = words(await row.innerText());
        await press(B, row, "Chat: the conversation with A", { list: true });
        await until("B's conversation with A did not open", shows(B, `[data-testid="conversation"][data-conv="${convBA}"]`), T);
        await until(`"${LINE_A3}" is not in the conversation B opened`, async () => (await bubble(B, LINE_A3).isVisible().catch(() => false)) || undefined, T);
        // (A phone shows the conversation alone: the row is looked at from the list again.)
        if (!(await row.isVisible().catch(() => false))) await press(B, at(B, "back"), "Chat: back to the list");
        await until("the mark", async () => ((await row.isVisible().catch(() => false)) && !(await unread.count()) ? true : undefined), LIVE_MS).catch(async () =>
            check(false, `B'S ROW FOR A KEPT ITS MARK for ${LIVE_MS / 1000} s after B opened the conversation and the line was on the screen: the row reads "${words(await row.innerText().catch(() => ""))}"`),
        );
        return `B was ${where}; the mark "1" came ${took} ms after A's bubble said "${state}" (the row read "${marked.slice(0, 120)}"); after B opened the conversation the row reads "${words(await row.innerText()).slice(0, 120)}"`;
    },
    { fatal: false },
);
await step(
    `LIVE: B answers "${ANSWER_B2}"; A, who has the conversation open, is shown it with nothing pressed, by a live query that was open already, at the same address`,
    async () => {
        await inConversation(B, convBA, "A");
        return comesLive(A, { conv: convAB, text: ANSWER_B2, mark: "B's second answer to A", write: () => send(B, ANSWER_B2) });
    },
    { fatal: false },
);
for (const p of [A, B])
    await step(
        `${p.label} reloads the tab: Chat shows the conversation's five lines again, each as its writer's; what the reload asked is said`,
        async () => {
            const asked = await reloaded(p);
            const own = [LINE_A, LINE_A2, LINE_A3];
            const others = [ANSWER_B, ANSWER_B2];
            const pressed = await history(p, { conv: p === A ? convAB : convBA, whose: p === A ? "B" : "A", mine: p === A ? own : others, theirs: p === A ? others : own, how: "AFTER A RELOAD" });
            return `${asked}; the conversation ${pressed ? "was opened from the list" : "was open already"} and shows the five lines`;
        },
        { fatal: false },
    );

await step(`A sees the answer, and types a draft that is not sent ("${DRAFT_A}")`, async () => {
    await through(A, `B's answer did not come to A's screen`, async () => (await bubble(A, ANSWER_B).isVisible().catch(() => false)) || undefined, 90000);
    await type(A, at(A, "composer-text"), DRAFT_A, "the message field (a draft)");
    // (The draft is the plugin's once the page has given it: heard, not waited a fixed time for.)
    const given = await until(`the page did not give the draft to its plugin (set_draft with the draft's words was not heard: are the walk's ears on?)`, () => dev.notes.find((n) => n.way === "asked" && n.method === "set_draft" && n.has.includes("A's draft")), 30000);
    await until("the plugin did not answer set_draft", () => dev.notes.some((n) => n.way === "sent" && n.kind === "reply" && n.channel === given.channel && n.id === given.id && n.ok), 30000);
    await heardAll();
    const mine = since(0);
    // (What the rest of the walk leans on: the ears heard A's own things where they are A's to see.)
    check(mine.some((n) => n.way === "screen" && n.has.includes("A's line") && n.has.includes("B's answer to A")), "the walk's ears did not see A's own conversation on A's screen: they are not on");
    const carried = mine.filter((n) => fromPlugin(n) && n.has.includes("A's line"));
    check(carried.length > 0, `the walk's ears did not hear A's own line in anything the plugin told the page (an answer to a call, or an item of a live query): they are not on (${heardWords(mine)})`);
    await shot(A, "draft");
    return `the draft is the plugin's; the device heard, in A's time: ${heardWords(mine)}; A's line came to the page in ${carried.filter((n) => n.kind === "live").length} item(s) of live queries and ${carried.filter((n) => n.kind === "reply").length} answer(s) to calls; the page was told it runs as ${toldOf(mine).join(", ") || "nobody"}`;
});

await step(`A signs out ${FROM_HOME ? "from Home's home screen" : "WITH CHAT IN FRONT (the account's button in the bar, \"Sign out\", from Chat's page)"}: where the tab rests is said`, async () => {
    const out = await signOut(A, { fromHome: FROM_HOME });
    outA = out.pressed;
    await heardAll();
    // SAID, NOT HELD (it is still nobody else's time): what the tab shows now, and whether a page of Chat's is still in
    // it and still holds A's things. Looked at directly, now: a page that did not change made no note.
    const page = A.f.page;
    const offered = out.rests === "sign-in" ? await offersOf(page) : [];
    const home = out.rests === "home" ? await page.evaluate(() => ({ path: location.pathname, active: window.__home?.active ?? null, open: window.__home?.open ?? [] })).catch(() => ({})) : undefined;
    const still = out.rests === "home" ? chatMaybe(A) : undefined;
    const markup = still ? await still.content().catch(() => "") : "";
    const holds = MARKS.concat(more).filter((m) => m.of === "A" && markup.includes(m.text)).map((m) => m.id);
    const shown = still ? await still.locator("body").isVisible().catch(() => false) : false;
    const after = since(outA).filter((n) => n.way === "screen");
    const lastOfAs = after.filter((n) => n.has.some((id) => markOf(id)?.of === "A")).at(-1);
    await shot(A, "signed-out");
    return `the menu had ${out.menu.length} rows (${out.menu.join(" / ")}); the tab rests ${
        out.rests === "sign-in"
            ? `AT THE SIGN-IN PAGE (${out.asks ? `which asked "Log out?" ${out.asks} time(s)` : "taken there by the dock, nothing asked"}), which offers ${JSON.stringify(offered)}`
            : `IN HOME AS NOBODY: at ${home.path}, in front ${home.active ?? "Home's own page"}, open: ${JSON.stringify(home.open)}; Home reads "${words(await page.locator("body").innerText().catch(() => "")).slice(0, 200)}"; ${still ? `A PAGE OF CHAT'S IS STILL IN THE TAB (${shown ? "drawn" : "not drawn"}), and its markup holds ${holds.join(", ") || "nothing of A's"}; it reads "${words(await still.locator("body").innerText().catch(() => "")).slice(0, 200)}"` : "no page of Chat's is in the tab any more"}`
    }; after the press Chat's page changed ${after.length} time(s) while it was there${lastOfAs ? `, and still held A's things ${lastOfAs.at - outA} ms after the press` : ""}`;
});

C = seat("C", NAMES.C, dev);
let landedInChat = false;
await step(`C (${C.name}) signs up IN THE SAME PROFILE, in the round the tab is in: where C lands is said`, async () => {
    const how = await toSignInPage(C);
    border.afterA = dev.atSignIn.find((t) => t >= outA);
    check(border.afterA !== undefined, "the tab was not seen to arrive at the sign-in page after A signed out");
    const offered = await offersOf(C.f.page);
    const said = await signUp(C);
    await settled(C);
    const now = await landed(C);
    landedInChat = now.inChat;
    const page = C.f.page;
    await shot(C, "landed");
    return `the sign-in page (${how}) offered ${JSON.stringify(offered)}; ${said}; C LANDED ${landedInChat ? "IN CHAT" : "NOT IN CHAT"}: Home's address ${now.path}, in front ${now.active ?? "Home's own page"}, kept for an app not added: ${JSON.stringify(now.carried)}, stray: ${JSON.stringify(now.stray)}, open: ${JSON.stringify(now.open)}; Home reads "${words(await page.locator("body").innerText().catch(() => "")).slice(0, 240)}"${chatMaybe(C) ? `; Chat's page reads "${words(await chatMaybe(C).locator("body").innerText().catch(() => "")).slice(0, 200)}"` : ""}`;
});
await step(`C ${landedInChat ? "is in Chat" : "adds Chat and opens it by its icon"}: A FIRST USE OF ITS OWN ("Set up Chat", its own question of Files, an EMPTY list), and nothing of A's or B's in Chat's page or sent to it`, async () => {
    const row = landedInChat ? "" : await addChat(C);
    if (!landedInChat) await openByIcon(C);
    const first = await firstUse(C);
    await shot(C, "first-use");
    await heardAll();
    const mine = since(border.afterA);
    const screens = mine.filter((n) => n.way === "screen");
    const gates = gatesOf(mine);
    const told = toldOf(mine);
    const lacks = [
        gates[0] !== "gate-setup" ? `the first screen of Chat's that C met is ${gates[0] ?? "none"}, not "Set up Chat"` : "",
        screens.some((n) => n.rows + n.requests > 0) ? `C's Chat drew ${Math.max(...screens.map((n) => n.rows))} conversation(s) and ${Math.max(...screens.map((n) => n.requests))} request(s) before C had any: "${screens.find((n) => n.rows + n.requests > 0).text}"` : "",
        screens.some((n) => n.knocks) ? `a knock was drawn on C's page: ${[...new Set(screens.map((n) => n.knocks).filter(Boolean))].join(" | ")}` : "",
        told.some((user) => !is(user, C.name)) ? `Chat's page was told it runs as ${told.join(", ")}: looked for ${textsOf(C.name).join(" or ")} only` : "",
        screens.length < 3 || !mine.some(fromPlugin) ? `the walk's ears heard too little of C's Chat to say anything (${heardWords(mine)})` : "",
    ].filter(Boolean);
    check(lacks.length === 0, lacks.join("; AND "));
    return `${row ? `the store's row: "${row.slice(0, 100)}"; ` : ""}${first}; the screens of Chat's that stood before the list: ${gates.join(", ")}; the page was told it runs as ${told.join(", ")}; the device heard, in C's time: ${heardWords(mine)}; its calls: ${[...new Set(callsOf(mine))].join(", ")}`;
}, { fatal: false });
await step(`C starts a conversation of its own with ${B.name} and sends "${LINE_C}"`, async () => {
    const started = await startWith(C, B.name);
    convCB = started.conv;
    check(/^[0-9a-f]{32}$/.test(convCB ?? "") && convCB !== convAB, `C's conversation with B is ${convCB}; A's is ${convAB}`);
    await alsoTheirs({ id: "the id of C's conversation with B", text: convCB, of: "C", place: true });
    return `${B.name} was found as "${started.state}"; the bubble says "${await send(C, LINE_C)}"; the conversation is ${convCB}, another than A's`;
});
await step(
    `B sees a request that is C's (by number) with "${LINE_C}", apart from the conversation with A`,
    async () => {
        // (A phone shows the conversation alone: back to the list first.)
        if (!(await shows(B, '[data-testid="list"]')())) await press(B, at(B, "back"), "Chat: back to the list");
        const request = requestOf(B, LINE_C);
        await through(B, `no request with C's line in B's list`, async () => (await request.isVisible().catch(() => false)) || undefined, 90000);
        const fromC = await accountOf(request);
        check(is(fromC, C.name), `the request with C's line is said to be from ${fromC}: looked for ${textsOf(C.name).join(" or ")}`);
        const conv = await request.getAttribute("data-conv");
        check(conv !== convBA, `C's line is in B's conversation with A (${conv})`);
        const withA = chat(B).locator(`[data-testid="conv-row"][data-conv="${convBA}"]`).first();
        check(is(await accountOf(withA), A.name) && !words(await withA.innerText()).includes(LINE_C), `B's conversation with A reads "${words(await withA.innerText().catch(() => ""))}"`);
        await shot(B, "request-of-c");
        return `the request names ${fromC}; B's conversation with A still reads "${words(await withA.innerText()).slice(0, 120)}"`;
    },
    { fatal: false },
);
await step(`C signs out from Home's home screen: Home is nobody's`, async () => {
    const out = await signOut(C, { fromHome: true });
    outC = out.pressed;
    check(out.rests === "home" && out.asks === 0, `the tab rests at ${out.rests}; the sign-in page asked ${out.asks} time(s)`);
    return `the menu had ${out.menu.length} rows (${out.menu.join(" / ")}); in Home as nobody, nothing asked`;
});

A2 = seat("A again", NAMES.A, dev);
await step(`A logs in again IN THE SAME PROFILE ("Sign up / Sign in", "Log in as ${A.name}", the passkey): in Home as A`, async () => {
    const page = A2.f.page;
    const how = await toSignInPage(A2);
    border.afterC = dev.atSignIn.find((t) => t >= outC);
    check(border.afterC !== undefined, "the tab was not seen to arrive at the sign-in page after C signed out");
    const offered = await offersOf(page);
    const row = page.locator("button.si-btn:visible", { hasText: new RegExp(`^\\s*Log in as (${textsOf(A.name).join("|")})\\s*$`) });
    await press(A2, row, "the sign-in page's accounts");
    const home = await throughVault(A2, () => homeAs(A2.f, A.name), `the log-in did not end in Home as ${A.name}`, 90000);
    if (page !== home) await page.close().catch(() => {});
    A2.f.page = home;
    return `the sign-in page (${how}) offered ${JSON.stringify(offered)}; in Home as ${await homeAccount(home)}; the passkey was asked: ${promptsOf(A2).join(", ") || "never"}`;
});
await step(`A opens Chat: what A is asked is said; A's conversation with ${B.name}, A's line and B's answer are there, and nothing of C's`, async () => {
    await settled(A2);
    const before = { prompts: promptsOf(A2).length, pushed: A2.f.pushed.length };
    const there = await chatInFront(A2);
    if (!there) await openByIcon(A2);
    const { withB, wasOpen, draft } = await ownChat(A2, { who: "A", conv: convAB, mine: [LINE_A], theirs: [ANSWER_B], how: "after A came back" });
    await shot(A2, "back");
    await heardAll();
    const now = since(border.afterC);
    const told = toldOf(now);
    check(told.every((user) => is(user, A.name)), `Chat's page was told it runs as ${told.join(", ")}: looked for ${textsOf(A.name).join(" or ")} only`);
    check(now.some(fromPlugin), `the walk's ears heard nothing of A's Chat after A came back (${heardWords(now)})`);
    const gates = gatesOf(now);
    return `WHAT A WAS ASKED: ${there ? "Chat was in front already, " : ""}screens of Chat's before the list: ${gates.join(", ") || "none (the seed was opened from A's files with nothing pressed)"}; questions: ${A2.questions.map((q) => `${q.app}: "${q.words.slice(0, 120)}" [${q.pressed}]`).join(" | ") || "none"}; passkey prompts after the log-in's own: ${promptsOf(A2).slice(before.prompts).join(", ") || "none"}; transactions: ${A2.f.pushed.length - before.pushed}. THE CONVERSATION with ${withB} (${convAB}) is in the list${wasOpen ? " and was open already" : ""}, with "${LINE_A}" (${await stateOf(A2, LINE_A)}) and "${ANSWER_B}"; the draft ${draft === DRAFT_A ? "is in the field again" : `is NOT in the field (it holds "${draft}")`}; the device heard, after A came back: ${heardWords(now)}`;
}, { fatal: false });
leaves(A2);

// ------------------------------------------------------------------ 8 to 10: the account is changed WITH NO SIGN-OUT
/** The rows of the account's menu that are ways to an account, as the open menu reads. */
const waysOf = (page) =>
    page.evaluate(() =>
        [...document.querySelectorAll('#panel-me.open .head, #panel-me.open [data-switch], #panel-me.open [data-do="switch"], #panel-me.open [data-do="make-account"], #panel-me.open #me-new-account, #panel-me.open [data-do="sign-out"]')].map((el) => `${el.matches("[data-switch]") ? "(an account) " : ""}${(el.textContent ?? "").replace(/\s+/g, " ").trim()}`),
    );
/** Home's own page said that it is the new account's: the turn's border. */
const homeSays = async (turn) => {
    const said = await until(`Home's own page did not say that it is ${NAMES[turn.who]}'s`, async () => {
        await heardAll();
        return dev.notes.find((n) => n.way === "home" && n.at >= turn.pressed && is(n.account, NAMES[turn.who]));
    });
    turn.from = said.at;
};
/**
 * WHAT THE DEVICE DID AT A CHANGE OF ACCOUNT, from the press to now, SAID: where the tab went, the windows that were
 * opened, whether Home's own page stayed, and what became of Chat's page (kept: the same document, told that it runs
 * as the new account; replaced: a new document), with every screen of Chat's own that was drawn meanwhile.
 */
const howChanged = (turn, tab) => {
    const of = (n) => n.way === "screen" || n.way === "sent";
    const after = since(turn.pressed);
    const oldChat = dev.notes.findLast((n) => of(n) && n.at < turn.pressed)?.doc;
    const oldHome = dev.notes.findLast((n) => n.way === "home" && n.at < turn.pressed)?.doc;
    const fresh = [...new Set(after.filter(of).map((n) => n.doc))].filter((doc) => firstOf(doc) >= turn.pressed);
    const oldAfter = after.filter((n) => of(n) && n.doc === oldChat);
    const gone = dev.notes.find((n) => n.way === "gone" && n.doc === oldChat)?.at;
    const told = oldChat === undefined ? Infinity : toldAs(oldChat, turn.who);
    const windows = dev.opened.filter((o) => o.at >= turn.pressed);
    const went = dev.went.filter((w) => w.at >= turn.pressed);
    const ofTab = went.filter((w) => w.page === tab).map((w) => w.where);
    const gates = after.filter((n) => n.way === "screen" && n.gate).map((n) => n.gate).filter((g, i, all) => g !== all[i - 1]);
    return [
        ofTab.length ? `THE TAB WENT to ${ofTab.join(", then ")}` : "THE TAB STAYED where it was",
        windows.length ? `${windows.length} WINDOW(S) OF THEIR OWN were opened (${windows.map((o) => went.filter((w) => w.page === o.page).map((w) => w.where).join(", then ") || "nowhere").join(" | ")}; now ${windows.map((o) => (o.page.isClosed() ? "closed" : "open")).join(", ")})` : "no window was opened",
        `HOME'S OWN PAGE ${after.some((n) => n.way === "home" && n.doc !== oldHome) ? "WAS LOADED AGAIN" : "STAYED (the same document)"} and said the new account ${turn.from - turn.pressed} ms after the press`,
        `CHAT'S PAGE ${
            told < Infinity
                ? `WAS KEPT (the same document, told that it runs as the new account ${told - turn.pressed} ms after the press)${fresh.length ? `, and ${fresh.length} new document(s) came` : ""}`
                : fresh.length
                  ? `WAS REPLACED: ${fresh.length} new document(s), the first ${firstOf(fresh[0]) - turn.pressed} ms after the press; the old one was heard of ${oldAfter.length} more time(s) after the press${oldAfter.length ? ` (the last ${oldAfter.at(-1).at - turn.pressed} ms after it)` : ""} and ${gone === undefined ? "its end was not heard" : `ended ${gone - turn.pressed} ms after the press`}`
                  : "DID NOT COME AGAIN (no document of Chat's since the press)"
        }`,
        `the screens of Chat's own drawn since the press: ${gates.join(", ") || "none"}`,
    ].join("; ");
};
/** The things the caller reads of the documents of Chat's that are the new account's (loaded after the press, or told so). */
const ofTurn = (turn) => since(turn.pressed).filter((n) => n.way !== "home" && ownerOf(n) === turn.who);

const beside = seat("C, logged in beside A", NAMES.C, dev);
let whose = "A";
await step(`A, WITH CHAT IN FRONT, logs in to C's account as well, with NO SIGN-OUT (the account's menu: "Log in to another account"; the sign-in page: "Log in as ${C.name}"; C's passkey): whose the tab is then is said; as C, C's own conversation and nothing of A's`, async () => {
    const p = beside;
    const page = p.f.page;
    check(await chatInFront(p), "Chat is not in front in A's Home");
    await press(p, page.locator("#me"), "Home's bar: the account's button");
    const ways = await waysOf(page);
    const way = page.locator('#panel-me.open [data-do="switch"]:visible');
    check(await way.count(), `THE ACCOUNT'S MENU HAS NO WAY TO ANOTHER ACCOUNT: it offers ${JSON.stringify(ways)}`);
    const turn = { who: "C", before: "A", pressed: Date.now(), from: Infinity };
    turns.push(turn);
    const said = await press(p, way, "the account's menu: another account");
    await until("the sign-in page did not come", () => atSignInPage(page));
    const offered = await offersOf(page);
    await press(p, page.locator("button.si-btn:visible", { hasText: new RegExp(`^\\s*Log in as (${textsOf(C.name).join("|")})\\s*$`) }), "the sign-in page's accounts");
    // (Whose the tab is after the log-in is not this walk's to choose: C's, or still A's once Home has been A's for
    // six seconds on end, and which is said.)
    let stillA = 0;
    const home = await throughVault(
        p,
        async () => {
            const asC = await homeAs(p.f, C.name);
            if (asC) return asC;
            const asA = await homeAs(p.f, A.name);
            if (!asA) return void (stillA = 0);
            stillA ||= Date.now();
            return Date.now() - stillA >= 6000 ? asA : undefined;
        },
        "the log-in did not end in Home",
        90000,
    );
    if (page !== home) await page.close().catch(() => {});
    p.f.page = home;
    const as = is(await homeAccount(home), C.name) ? "C" : "A";
    await settled({ ...p, name: NAMES[as] });
    const asked = `the menu offered ${JSON.stringify(ways)}; "${said}" took the tab to the sign-in page, which offered ${JSON.stringify(offered)}; the passkey was asked: ${promptsOf(p).join(", ") || "never"}; questions: ${p.questions.length}`;
    if (as === "A") {
        // (Logged in beside, and the tab is still A's: the change itself is the next step's, by the menu's row.)
        turns.pop();
        return `${asked}; THE TAB IS STILL A'S (Home says ${await homeAccount(home)}): C is changed to by the menu's row, next`;
    }
    whose = "C";
    await homeSays(turn);
    const now = await landed(p);
    if (!now.inChat) await openByIcon(p);
    const own = await ownChat(p, { who: "C", conv: convCB, mine: [LINE_C], theirs: [], how: "after C was logged in beside A", others: convAB });
    await shot(p, "beside");
    await heardAll();
    const mine = ofTurn(turn);
    const told = toldOf(mine);
    check(told.length > 0 && told.every((user) => is(user, C.name)), `Chat's page for C was told it runs as ${told.join(", ") || "nobody"}: looked for ${textsOf(C.name).join(" or ")} only`);
    check(mine.some(fromPlugin), `the walk's ears heard nothing of C's Chat after the log-in (${heardWords(mine)})`);
    return `${asked}; THE TAB IS C'S, ${now.inChat ? `with Chat in front (Home's address ${now.path})` : `NOT in Chat (Home's address ${now.path}, in front ${now.active ?? "Home's own page"}): Chat was opened by its icon`}; ${howChanged(turn, home)}; ${own.missing ? `Chat said "${own.missing}" of the address it was opened at; ` : ""}C's conversation with ${own.withB} (${convCB}) is in the list${own.wasOpen ? " and was open already" : ""}, with "${LINE_C}"; the message field holds "${own.draft}"; the device heard, as C: ${heardWords(mine)}`;
}, { fatal: false });
leaves(beside);

/**
 * THE ACCOUNT'S MENU, "Switch account", the row of the other account, WITH CHAT IN FRONT. The switch is the
 * supervisor's own page's (in a window of its own, or by a visit of the tab), and it asks: its "Switch to" is pressed
 * as a person presses it. (A press that page did not take is made again and counted, three at the most: it turns its
 * button off for a moment whenever its window is given the focus, as Home ui/e2e/figures.mjs says.) HELD then: the
 * account's own conversation, and nothing of the other's, from the first document of Chat's that is the new
 * account's. What the device did at the change is said.
 */
const bySwitch = async (p, to, own) => {
    const page = p.f.page;
    const name = NAMES[to];
    check(await chatInFront(p), `Chat is not in front in ${whose}'s Home`);
    await press(p, page.locator("#me"), "Home's bar: the account's button");
    const ways = await waysOf(page);
    const row = page.locator(textsOf(name).map((text) => `#panel-me.open [data-switch="${text}"]`).join(", "));
    check(await row.count(), `THE ACCOUNT'S MENU HAS NO ROW TO SWITCH TO ${name}: it offers ${JSON.stringify(ways)}`);
    const turn = { who: to, before: whose, pressed: Date.now(), from: Infinity };
    turns.push(turn);
    const opened = dev.opened.length;
    const before = { prompts: promptsOf(p).length, questions: p.questions.length, pushed: p.f.pushed.length };
    await press(p, row, `the account's menu: "Switch account", ${name}`);
    const asked = [];
    const home = await throughVault(
        p,
        async () => {
            const there = await homeAs(p.f, name);
            if (there) return there;
            for (const w of [...dev.opened.slice(opened).map((o) => o.page), page]) {
                if (asked.length >= 3 || w.isClosed() || hostOf(w) !== `supervisor.${root}`) continue;
                const go = w.locator("#view-ask:not([hidden]) #ask-switch:not([disabled])");
                if (!(await go.isVisible().catch(() => false))) continue;
                const question = words(await w.locator("#view-ask").innerText().catch(() => ""));
                asked.push({ question, pressed: await press(p, go, "the switching page's question", { on: w }), where: w === page ? "by a visit of the tab" : "in a window of its own" });
                // (Taken: the question goes, with its page or its window. Not taken: it is still up, its button on again.)
                await until("the switching page takes the press", async () => w.isClosed() || hostOf(w) !== `supervisor.${root}` || !(await w.locator("#view-ask:not([hidden])").isVisible().catch(() => false)) || (await go.isVisible().catch(() => false)), 5000).catch(() => {});
            }
            return undefined;
        },
        `the tab did not come to be ${name}'s after the menu's row`,
        90000,
    );
    if (home !== page) p.f.page = home;
    whose = to;
    await homeSays(turn);
    await settled(p);
    const now = await landed(p);
    if (!now.inChat) await openByIcon(p);
    const got = await ownChat(p, own);
    await shot(p, "switched");
    await heardAll();
    const mine = ofTurn(turn);
    const told = toldOf(mine);
    check(told.length > 0 && told.every((user) => is(user, name)), `Chat's page for ${to} was told it runs as ${told.join(", ") || "nobody"}: looked for ${textsOf(name).join(" or ")} only`);
    check(mine.some(fromPlugin), `the walk's ears heard nothing of ${to}'s Chat after the switch (${heardWords(mine)})`);
    return {
        ...got,
        said: `the menu offered ${JSON.stringify(ways)}; THE SWITCHING PAGE ${asked.length ? `ASKED ${asked[0].where}: "${asked[0].question.slice(0, 200)}" ["${asked[0].pressed}"${asked.length > 1 ? `, PRESSED ${asked.length} TIMES: it did not take ${asked.length - 1}` : ""}]` : "asked nothing"}; passkey prompts: ${promptsOf(p).slice(before.prompts).join(", ") || "none"}; questions of apps: ${p.questions.length - before.questions}; transactions: ${p.f.pushed.length - before.pushed}; ${home !== page ? "Home came in ANOTHER tab; " : ""}${now.inChat ? `Chat is in front (Home's address ${now.path})` : `NOT in Chat (Home's address ${now.path}, in front ${now.active ?? "Home's own page"}): Chat was opened by its icon`}; ${howChanged(turn, page)}; ${got.missing ? `Chat said "${got.missing}" of the address it was opened at; ` : ""}the device heard, as ${to}: ${heardWords(mine)}`,
    };
};
const OWN = {
    A: { who: "A", mine: [LINE_A], theirs: [ANSWER_B] },
    C: { who: "C", mine: [LINE_C], theirs: [] },
};
// (Each way once: to the account the tab is not, and back. After step 8 the tab is C's, unless the step said otherwise.)
for (const to of whose === "C" ? ["A", "C"] : ["C", "A"]) {
    const p = seat(`${to}, by "Switch account"`, NAMES[to], dev);
    await step(
        to === "A"
            ? `back to A by the account's menu ("Switch account", A's row) WITH CHAT IN FRONT: what the device does is said; A's conversation with ${B.name}, A's line, B's answer and A's draft, and nothing of C's`
            : `to C by the account's menu ("Switch account", C's row) WITH CHAT IN FRONT: what the device does is said; C's own conversation with ${B.name}, and nothing of A's`,
        async () => {
            const got = await bySwitch(p, to, { ...OWN[to], conv: to === "A" ? convAB : convCB, others: to === "A" ? convCB : convAB, how: `after the switch to ${to}` });
            if (to === "A") check(got.draft === DRAFT_A, `A'S DRAFT IS NOT IN THE FIELD after the switch to A: it holds "${got.draft}"`);
            return `${got.said}; ${to}'s conversation with ${got.withB} is in the list${got.wasOpen ? " and was open already" : ""}; the message field holds "${got.draft}"`;
        },
        { fatal: false },
    );
    leaves(p);
}
leaves(B);
await finish();
