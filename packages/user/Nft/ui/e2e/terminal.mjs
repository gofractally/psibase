// terminal.mjs: NIFTY'S TERMINAL VIEW BESIDE ITS PAGE. `clpsi open nft` (../../cli-view) and the page of the nft
// service (../src, drawn in Home's frame) are two views of the same client plugin's one live query: what is made,
// given or taken back in one shows in the other, open and only looked at, with nothing pressed there. TWO CHANGES
// EACH WAY: a new NFT and a Give from the terminal, a new NFT and a Take back from the page. (live.mjs is the page's
// own half: a page beside other pages.)
//
// TWO PEOPLE: A, with the page open in a browser and a terminal signed in as the same account; and B, who is only
// somebody to give to (a browser of its own, left on Home).
//
//   1. A signs up by the host's invitation in a headless browser and is in Home;
//   2. B signs up the same way, in a browser of its own;
//   3. A opens Nifty in Home (a link to it; where Home shows the store's page of it first, "Add app", pressed once
//      the store lets it be). The page is drawn for the account, its lists empty. A mark is set in its window: it
//      is gone if the page is loaded again;
//   4. the terminal: clpsi with A SCRATCH HOME OF ITS OWN, a new directory under /tmp (a short path: a UNIX socket's
//      path is at most 104 bytes on macOS), NEVER ~/.clpsi (the step fails before clpsi is run if the directory is
//      under the home of whoever runs the walk); its vault's password is kept in a file there, never in a keychain.
//      The account's key is handed to the terminal by the Vault's cli-login page in A's browser;
//   5. `clpsi open nft --headless` is dumped: its title is "Nifty" with the account's name, and its three lists are
//      the page's (each "None");
//   6. THE TERMINAL TO THE PAGE, a new NFT: n in the terminal view. The open page shows it under "Yours", with
//      nothing pressed in the page and the page not loaded again; the view shows the same NFT;
//   7. THE PAGE TO THE TERMINAL, a new NFT: with a terminal view open (its screen written about three times a
//      second, NO KEY SENT to it), "New NFT" is pressed on the page. A screen of the view has the second NFT;
//   8. THE TERMINAL TO THE PAGE, a Give: in the terminal view g on the first NFT, B's name, Tab, a memo, Enter. The
//      open page shows it "offered to @B" with Take back, nothing pressed in it;
//   9. THE PAGE TO THE TERMINAL, a Take back: with a terminal view open again (no key sent), Take back is pressed
//      on that row of the page. A screen of the view has the NFT as A's alone again; the page and the view then
//      list the same.
// Held to: the other side shows a change within 30 s; the page is never loaded again (the mark of step 3 is still
// there at each step) and says nothing ("Not live", a refusal); the view does not say "Not updating by itself"; a
// change made in the terminal asks nothing of the browser's passkey (the terminal's vault signs), one made on the
// page at most once, and only the vault.
// HOW LONG EACH CHANGE TOOK TO SHOW ON THE OTHER SIDE is said in the step's line and in the FELT lines at the end.
// From the terminal: counted from the screen the view writes just before the key that sends the change, which the
// walk reads as it is written (clpsi sends that key 60 ms to 2 s after it writes the screen: the time said is too
// long by that much), to the moment the page wrote down that it shows it (the page writes down what it shows at
// every change of it; it looks only).
// From the page: from the press of the mouse to the first screen of the view that has it; the line also says when
// the screen before it, which did not have it, was written (the view came to show it between the two). All read
// the device's one clock.
// One line a step ("ok" or "FAIL"); the last line is "[engine size] <n> ok, <m> FAIL" and the exit code is 0 only
// with no FAIL. Steps 1 to 5 end the walk when they fail (the rest stands on them). The terminal's broker and vault
// are stopped by the walk at its end; its home is left for a look and named in the last lines.
//
// NOT WALKED HERE: Accept, Burn, "Accept at once" and a refusal's words in the terminal view (../../cli-view/tests
// draw them on the plugin itself); B's side of a Give (live.mjs, steps 8 to 11); two terminal views open at once;
// the view while the node sends no changes; a phone's width, a finger's size and Dark (live.mjs, steps 13 and 14).
// One engine and one size a run. WebKit is Playwright's WebKit with a software passkey (Vault e2e/soft-passkey.mjs):
// NOT Safari.
//
//   PSIBASE_HOST=<host> PSIBASE_CA=<the CA's directory> CLPSI=<the clpsi built from this tree> [WALK_BROWSER=webkit]
//   [VIEW=1280x800] [SHOTS=<dir>: pictures of the page, and every screen the terminal wrote, as text]
//   [PLAYWRIGHT_CORE=<a directory that holds node_modules/playwright-core>] [CHROME=<Chromium's executable>]
//       node terminal.mjs <https-port>
import { execFile, execFileSync, spawn } from "node:child_process";
import { createHash } from "node:crypto";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { createRequire } from "node:module";
import { softPasskeys } from "../../../Vault/e2e/soft-passkey.mjs";
import { firstContact } from "../../../Supervisor/ui/e2e/first-contact.mjs";

const port = process.argv[2];
const lacking = ["PSIBASE_HOST", "PSIBASE_CA", "CLPSI"].filter((name) => !process.env[name]);
if (!/^\d+$/.test(port ?? "") || lacking.length) {
    console.error(`not started: ${lacking.length ? `not set: ${lacking.join(", ")}` : "the first argument is the chain's https port"} (see the top of this file)`);
    process.exit(2);
}
const pw = createRequire(process.env.PLAYWRIGHT_CORE ? path.join(process.env.PLAYWRIGHT_CORE, "/") : path.join(process.cwd(), "/"))("playwright-core");
const ENGINE = process.env.WALK_BROWSER === "webkit" ? "webkit" : "chromium";
const [W, Hh] = (process.env.VIEW ?? "1280x800").split("x").map(Number);
const VIEW = `${W}x${Hh}`;
const host = process.env.PSIBASE_HOST;
const ca = process.env.PSIBASE_CA;
const CLPSI = process.env.CLPSI;
const root = `${host}:${port}`;
const T = 60000;
/** How long the other side has to show a change. */
const LIMIT = 30000;
const shots = process.env.SHOTS;
if (shots) fs.mkdirSync(shots, { recursive: true });
const HOME = `https://home.${root}`;
const APP = "nft";
/** The app whose welcome page Home shows a new account. */
const WELCOME = "profiles";
/** The terminal's size, in cells. */
const SIZE = "120x34";
const words = (text) => (text ?? "").replace(/\s+/g, " ").trim();
const letters = (n) => Array.from({ length: n }, () => String.fromCharCode(97 + Math.floor(Math.random() * 26))).join("");
// (Free names: four characters or more, with a digit.)
const newName = (first) => `${first}${letters(5)}${Math.floor(Math.random() * 90) + 10}`;
const MEMO = `from a walk, ${letters(5)}`;
const tag = `[${ENGINE} ${VIEW}]`;

let failed = 0, passed = 0;
/** How long each change took to show on the other side, for the lines at the end. */
const felt = [];
const ms = (n) => (Number.isFinite(n) ? `${n} ms` : "not seen");
const check = (ok, what) => {
    if (!ok) throw new Error(what);
};
let browser;
/** The two people: { name, context, soft, page, opened, home }. */
const people = [];
/** Nifty in A's window (a frame of Home), and the mark set in it when it was opened. */
let first, MARK;
/** The terminal: its home, what clpsi is run with there, and every view of it that was opened. */
let clHome, env;
const views = [];
const node = ["-a", `https://${root}`, "--ca", ca];
const asked = (who) => who?.soft?.asked.map((a) => `${a.op}@${a.rpId.split(".")[0]}${a.ok ? "" : "(refused)"}`) ?? [];
// (However the walk ends: no view is left running, and the terminal's own broker and vault are stopped.)
process.on("exit", () => {
    for (const view of views) view.child.kill();
    if (env) for (const which of ["broker", "vault"]) try { execFileSync(CLPSI, [...node, which, "stop"], { env, timeout: 15000, stdio: "ignore" }); } catch {}
});
const finish = async () => {
    for (const line of felt) console.log(`FELT ${tag} ${line}`);
    console.log(`${tag} prompts of the passkey: ${people.map((who) => `${who.name} ${asked(who).length} (${asked(who).join(", ")})`).join("; ")}`);
    if (clHome) console.log(`${tag} the terminal's home, left for a look (its broker and vault are stopped as the walk ends): ${clHome}`);
    console.log(`${tag} ${passed} ok, ${failed} FAIL`);
    await browser?.close().catch(() => {});
    process.exit(failed ? 1 : 0);
};
/** The window a view is drawn in: itself, or (a frame of Home) the page that holds it. */
const windowOf = (view) => (typeof view.page === "function" ? view.page() : view);
const everyPage = () => people.flatMap((who) => who.context?.pages() ?? []);
let shotN = 0;
const shot = async (view, name) => {
    if (shots) await windowOf(view).screenshot({ path: `${shots}/terminal-${ENGINE}-${VIEW}-${String(++shotN).padStart(2, "0")}-${name}.png` }).catch(() => {});
};
/** A step. `fatal`: a FAIL ends the walk (what follows stands on it). */
const step = async (label, fn, fatal = false) => {
    try {
        const said = await fn();
        passed += 1;
        console.log(`ok   ${tag} ${label}${said ? ` — ${said}` : ""}`);
    } catch (e) {
        failed += 1;
        console.log(`FAIL ${tag} ${label} — ${String(e?.message ?? e).slice(0, 4000)}`);
        let n = 0;
        if (shots) for (const p of everyPage()) await p.screenshot({ path: `${shots}/terminal-fail-${ENGINE}-${VIEW}-${failed}-${n++}.png` }).catch(() => {});
        for (const p of everyPage()) console.log(`     at ${p.url().slice(0, 200)}: "${words(await p.locator("body").innerText().catch(() => "")).slice(0, 500)}"`);
        // (The screen of the terminal view opened last, as it was written last.)
        const last = views.at(-1);
        if (last) console.log(`     the terminal (${last.name}, exit ${last.code ?? "none yet"}), its last screen:\n${lastScreen(last).split("\n").filter((l) => l.trim()).map((l) => `     | ${l}`).join("\n")}${last.err.trim() ? `\n     it said: ${words(last.err).slice(-400)}` : ""}`);
        if (fatal) await finish();
    }
};
const pause = (n) => new Promise((done) => setTimeout(done, n));

// ------------------------------------------------------------------ the browser, and a person's own part of it
if (ENGINE === "webkit") browser = await pw.webkit.launch({ headless: true });
else {
    const exe = process.env.CHROME ?? path.join(process.env.HOME, "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64", "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing");
    // (The node's own certificate is pinned: the leaf the CA signed.)
    const key = execFileSync("openssl", ["x509", "-in", path.join(ca, `${host}.pem`), "-pubkey", "-noout"]);
    const der = execFileSync("openssl", ["pkey", "-pubin", "-outform", "der"], { input: key });
    browser = await pw.chromium.launch({ executablePath: exe, headless: true, args: [`--ignore-certificate-errors-spki-list=${createHash("sha256").update(der).digest("base64")}`, "--disable-features=LocalNetworkAccessChecks"] });
}
/** A person: a context of the browser of their own (nothing is shared with the other's), with a passkey device of their own. */
const person = async (name) => {
    const who = { name, opened: undefined, home: undefined };
    if (ENGINE === "webkit") {
        who.context = await browser.newContext({ ignoreHTTPSErrors: true, viewport: { width: W, height: Hh } });
        await firstContact(who.context, "webkit");
    } else who.context = await browser.newContext({ viewport: { width: W, height: Hh } });
    who.soft = await softPasskeys(who.context, { prf: true });
    who.context.on("page", (p) => {
        if (who.page && p !== who.page) who.opened = p;
    });
    who.page = await who.context.newPage();
    people.push(who);
    return who;
};

// ------------------------------------------------------------------ looking, then pressing where it is drawn
const inWindow = (box, vp) => !!box && box.y >= 0 && box.y + box.height <= vp.height && box.x >= 0 && box.x + box.width <= vp.width;
/** Presses a thing of a view (a window, or a frame of one) where it is drawn, with the mouse. */
const press = async (view, selector, what) => {
    const p = windowOf(view);
    const loc = typeof selector === "string" ? view.locator(selector).first() : selector;
    await loc.waitFor({ state: "visible", timeout: T });
    const label = words(await loc.innerText().catch(() => "")) || "(no words)";
    const vp = p.viewportSize();
    // (A menu slides in: the thing is looked at where it comes to rest, as a person waits for it.)
    let box = await loc.boundingBox();
    for (const end = Date.now() + 3000; Date.now() < end; ) {
        await p.evaluate(() => new Promise((drawn) => requestAnimationFrame(() => requestAnimationFrame(drawn))));
        const next = await loc.boundingBox();
        const still = !!box && !!next && box.x === next.x && box.y === next.y && box.width === next.width && box.height === next.height;
        box = next;
        if (still) break;
    }
    // (What is further down is scrolled to, as a person does.)
    if (!inWindow(box, vp)) {
        await loc.scrollIntoViewIfNeeded().catch(() => {});
        box = await loc.boundingBox();
    }
    check(box, `${what}: "${label}" is not drawn`);
    const x = box.x + box.width / 2, y = box.y + box.height / 2;
    // (What is at that point of its page: the thing itself. A menu fades in as well as slides: for up to three
    // seconds the thing is waited for, as a person waits for it; what is over it after that is named.)
    const over = () =>
        loc.evaluate((el) => {
            const r = el.getBoundingClientRect();
            const at = document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2);
            if (!!at && (el === at || el.contains(at) || at.contains(el))) return "";
            return at ? `${at.tagName.toLowerCase()}${at.id ? `#${at.id}` : ""}${typeof at.className === "string" && at.className ? `.${at.className.trim().split(/\s+/).join(".")}` : ""}` : "nothing of the page";
        }).catch(() => "it could not be asked");
    let covering = await over();
    for (const end = Date.now() + 3000; covering && Date.now() < end; covering = await over()) await pause(100);
    check(!covering, `SOMETHING ELSE IS DRAWN OVER IT: ${what}: "${label}" is under ${covering}`);
    // (A thing in a frame: the WINDOW must show that frame at that point. Home loads an app's frame before it brings
    // it on, and what is in a frame that is not yet on is drawn for nobody: a press there reaches Home, not the app.
    // It is waited for, as a person waits for the page to appear.)
    const holder = typeof view.frameElement === "function" && view !== p.mainFrame() ? await view.frameElement().catch(() => null) : null;
    if (holder) {
        const shown = () => holder.evaluate((frame, [px, py]) => document.elementFromPoint(px, py) === frame, [x, y]).catch(() => false);
        let on = await shown();
        for (const end = Date.now() + T; !on && Date.now() < end; on = await shown()) await pause(100);
        check(on, `ITS FRAME IS NOT WHAT THE WINDOW SHOWS THERE: ${what}: "${label}"`);
    }
    await p.mouse.click(x, y);
    return label;
};
const hostOf = (p) => {
    try {
        return new URL(p.url()).host;
    } catch {
        return "";
    }
};
const pathOf = (p) => {
    try {
        return new URL(p.url()).pathname;
    } catch {
        return "";
    }
};
const homeState = (p) => p.evaluate(() => ({ account: window.__home?.account ?? null, active: window.__home?.active ?? null, known: window.__home?.welcomeKnown ?? null })).catch(() => ({}));
const until = async (what, fn, limit = T, every = 150) => {
    const end = Date.now() + limit;
    for (;;) {
        const got = await fn().catch(() => undefined);
        if (got) return got;
        check(Date.now() < end, `${what}: not in ${Math.round(limit / 100) / 10} s`);
        await pause(every);
    }
};
const by = (testid) => `[data-testid="${testid}"]`;
/** The row of an NFT under "Yours". */
const yours = (id) => `[data-testid="owned-row"][data-id="${id}"]`;
/** What a Nifty page shows now (run in the page). */
const snapshot = () => {
    const text = (node) => (node?.textContent ?? "").replace(/\s+/g, " ").trim();
    const seen = (node) => !!node && node.getClientRects().length > 0;
    const one = (testid) => document.querySelector(`[data-testid="${testid}"]`);
    const rows = (testid) =>
        [...document.querySelectorAll(`[data-testid="${testid}"]`)].map((row) => ({
            id: row.dataset.id ?? row.dataset.issuer ?? "",
            words: text(row.querySelector(".what")),
            buttons: [...row.querySelectorAll(".do button")].map(text),
            said: text(row.querySelector('[data-testid="said"]')),
        }));
    const line = (id) => (seen(document.getElementById(id)) ? text(document.getElementById(id)) : "");
    const owned = rows("owned-row"), incoming = rows("incoming-row"), issuers = rows("issuer-row");
    return {
        who: text(document.getElementById("who")),
        banner: line("banner"),
        state: line("state"),
        lists: seen(one("lists")),
        pending: seen(one("pending")),
        notLive: seen(one("not-live")),
        more: seen(one("more")),
        owned,
        incoming,
        issuers,
        counts: [text(one("yours-count")), text(one("offered-count")), text(one("auto-count"))].join("/"),
        // Everything the plugin is shown to have said of something it did not do.
        said: [...[...owned, ...incoming, ...issuers].map((row) => row.said), line("mint-said"), line("add-said")].filter(Boolean),
        mark: window.__walkMark ?? null,
    };
};
const drawn = (view) => view.evaluate(snapshot);
/**
 * Writes down, in a window, what its page shows at each change of it and when (the device's clock, which the walk
 * reads too), and when the mouse was last pressed in it. It looks only: nothing of the page is touched.
 */
const record = (view) =>
    view.evaluate(`((snap) => {
        window.__walkRec?.stop();
        const log = [];
        let pressed = 0;
        const note = () => log.push({ at: Date.now(), ...snap() });
        const down = () => (pressed = Date.now());
        const watch = new MutationObserver(note);
        watch.observe(document.querySelector("main"), { subtree: true, childList: true, attributes: true, characterData: true });
        document.addEventListener("mousedown", down, true);
        window.__walkRec = { log, pressed: () => pressed, stop: () => (watch.disconnect(), document.removeEventListener("mousedown", down, true)) };
        note();
    })(${snapshot})`);
const recorded = (view) => view.evaluate(() => ({ pressed: window.__walkRec.pressed(), log: window.__walkRec.log }));
/** The page, drawn for the account: its name, and the lists of an answer. */
const pageUp = (view, name) => until(`Nifty, drawn for ${name}`, async () => {
    const d = await drawn(view);
    return d.who === `@${name}` && d.lists ? d : undefined;
});
/** A mark in a window: gone if the window is loaded again. */
const mark = (view) => view.evaluate(() => (window.__walkMark = `${Date.now()}-${Math.random()}`));
const row = (d, id) => d.owned.find((r) => r.id === String(id));
const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);
/** The page's three lists, in a line. */
const listed = (lists) => `Yours: ${lists.yours.join(", ") || "None"} / Offered to you: ${lists.offered.join(", ") || "None"} / Accept at once: ${lists.issuers.join(", ") || "None"}`;
const pageLists = (d) => ({ yours: d.owned.map((r) => r.words), offered: d.incoming.map((r) => r.words), issuers: d.issuers.map((r) => r.words) });
/** What the page shows, for a FAIL's line. */
const brief = (d) => `${listed(pageLists(d))}; the rows of Yours offer ${d.owned.map((r) => `[${r.buttons.join(", ")}]`).join(" ") || "nothing"}${d.pending ? '; marked "Pending"' : ""}${d.notLive ? '; says "Not live"' : ""}${[d.banner, d.state, ...d.said].filter(Boolean).length ? `; says "${[d.banner, d.state, ...d.said].filter(Boolean).join(" / ")}"` : ""}`;
/** What a page that is only looked at is held to: the mark of step 3 still in it, and nothing said. */
const lookedAt = (d, label) => {
    check(d.mark === MARK, `${label}: the page was loaded again (the mark set in its window in step 3 is gone)`);
    check(!d.notLive, `${label}: the page says "Not live"`);
    check(d.banner === "" && d.state === "" && d.said.length === 0, `${label}: the page says "${[d.banner, d.state, ...d.said].filter(Boolean).join(" / ")}"`);
};

// ------------------------------------------------------------------ the terminal: clpsi, and a view's screens
/** clpsi, run to its end in the terminal's home. */
const clpsi = (args, input) =>
    new Promise((resolve) => {
        const child = execFile(CLPSI, [...node, ...args], { env, timeout: 200000 }, (error, out, err) => resolve({ code: error ? (error.code ?? 1) : 0, out: String(out), err: String(err) }));
        child.stdin.end(input ?? "");
    });
/** Where a screen written by `dump` ends. */
const END = "----\n";
/**
 * `clpsi open [app] --headless`, playing `keys`: every screen it writes (`dump`) is kept with the time it came.
 * `app` undefined: clpsi's own screen.
 */
const openView = (app, keys, name) => {
    const child = spawn(CLPSI, [...node, "open", ...(app ? [app] : []), "--headless", "--size", SIZE, "--keys", keys], { env, stdio: ["ignore", "pipe", "pipe"] });
    const view = { name, child, out: "", err: "", dumps: [], code: undefined };
    let from = 0;
    child.stdout.setEncoding("utf8");
    child.stderr.setEncoding("utf8");
    child.stdout.on("data", (d) => {
        view.out += d;
        for (let at; (at = view.out.indexOf(END, from)) >= 0; from = at + END.length) view.dumps.push({ at: Date.now(), text: view.out.slice(from, at) });
    });
    child.stderr.on("data", (d) => (view.err += d));
    child.on("error", (e) => {
        view.err += String(e?.message ?? e);
        view.code ??= 1;
    });
    child.on("close", (code) => {
        view.code = code ?? 1;
        // (What it wrote after its last `dump`: the screen at its end, or the screen it gave up on.)
        view.rest = view.out.slice(from);
        if (shots) fs.writeFileSync(`${shots}/terminal-${ENGINE}-${VIEW}-screens-${String(views.indexOf(view) + 1).padStart(2, "0")}-${name}.txt`, `${view.out}\n${view.err}`);
    });
    views.push(view);
    return view;
};
/** The screen a view wrote last. */
const lastScreen = (view) => (view.rest?.trim() ? view.rest : (view.dumps.at(-1)?.text ?? view.out));
/** The same in a line, with what clpsi said against it. */
const told = (view) => `"${words(lastScreen(view)).slice(0, 900)}"${view.err.trim() ? `; clpsi said: ${words(view.err).slice(-300)}` : ""}`;
/** The first screen a view writes: fails where the view ends before it. */
const firstScreen = async (view, what) => {
    for (const end = Date.now() + T; !view.dumps.length; await pause(50)) {
        check(view.code === undefined, `${what}: clpsi ended (exit ${view.code}) before it wrote that screen. Its last screen: ${told(view)}`);
        check(Date.now() < end, `${what}: not in ${T / 1000} s. Its last screen: ${told(view)}`);
    }
    return view.dumps[0];
};
/** A view's end, waited for at most `limit`: its exit code, or undefined where it still runs. */
const ended = async (view, limit) => {
    for (const end = Date.now() + limit; view.code === undefined && Date.now() < end; ) await pause(50);
    return view.code;
};
/**
 * What a screen of the nft view says (a `dump` of it, as text): the account in its title, its three lists, and its
 * marks. (clpsi's own frame around the view is left out: lines are read without the frame's strokes.)
 */
const screenOf = (text) => {
    const lines = text.split("\n").map((l) => words(l.replace(/[\u2500-\u257f]/g, " ")));
    const head = (label) => lines.findIndex((l) => l === label || (l.startsWith(`${label} `) && /^\d+$/.test(l.slice(label.length + 1))));
    const [y, o, a] = ["Yours", "Offered to you", "Accept at once"].map(head);
    const title = lines.map((l) => /Nifty @(\S+)( \(sending…\))?/.exec(l)).find(Boolean);
    // (A list is the lines under its heading, to the next empty one.)
    const under = (at) => {
        if (at < 0) return [];
        const end = lines.findIndex((l, i) => i > at && l === "");
        return lines.slice(at + 1, end < 0 ? lines.length : end);
    };
    const rows = (at, shape, make) => under(at).map((l) => shape.exec(l)).filter(Boolean).map(make);
    return {
        // (Drawn from an answer: the title names the account and the three headings are there, in their order.)
        answered: !!title && y >= 0 && o > y && a > o,
        account: title?.[1] ?? "",
        sending: !!title?.[2],
        notFollowed: /Not updating by itself/.test(text),
        yours: rows(y, /^(▸ )?#(\d+) @(\S+)(?: → @(\S+) waiting)?$/, (m) => ({ id: m[2], issuer: m[3], offeredTo: m[4] ?? "", pointed: !!m[1] })),
        offered: rows(o, /^(?:▸ )?#(\d+) @(\S+) from @(\S+)$/, (m) => ({ id: m[1], issuer: m[2], from: m[3] })),
        issuers: rows(a, /^(?:▸ )?@(\S+)$/, (m) => m[1]),
        none: [y, o, a].map((at) => under(at)[0] === "None"),
    };
};
/** A view's three lists, worded as the page words its rows. */
const viewLists = (s) => ({
    yours: s.yours.map((r) => `#${r.id} by @${r.issuer}${r.offeredTo ? ` offered to @${r.offeredTo}` : ""}`),
    offered: s.offered.map((r) => `#${r.id} by @${r.issuer} from @${r.from}`),
    issuers: s.issuers.map((name) => `@${name}`),
});
const held = (s, id) => s.yours.find((r) => r.id === String(id));

// ------------------------------------------------------------------ 1 and 2: two new people
/** A new person signs up by the host's invitation, in their own browser, and is in Home. */
const signUp = async (who) => {
    let page = who.page;
    await page.goto(`${HOME}/`);
    await press(page, page.getByText("Sign up / Sign in", { exact: true }).first(), "Home, signed out");
    await page.waitForURL((u) => u.host === `supervisor.${root}`, { timeout: T });
    await press(page, "#view-welcome:not([hidden]) #start-providers button >> nth=0", "the sign-in page, New here?");
    await page.waitForURL((u) => u.host === `x-signup.${root}`, { timeout: T });
    await press(page, "#providers button >> nth=0", "the sign-up service's page");
    await page.waitForURL((u) => u.host === `invite.${root}` && u.pathname.startsWith("/i/"), { timeout: T });
    await page.locator("form #handle:not([disabled])").waitFor({ state: "visible", timeout: T });
    const field = await page.locator("form #handle").first().boundingBox();
    await page.mouse.click(field.x + field.width / 2, field.y + field.height / 2);
    await page.keyboard.type(who.name, { delay: 15 });
    await page.waitForFunction((want) => document.getElementById("handle-says")?.textContent?.includes(`${want} is free`), who.name, { timeout: T });
    await press(page, 'form button[type="submit"]', "the invite's page");
    // (The vault's window, to its end: Home as the new account, with the welcome's first page in front or none to come.)
    let home, acted = "", decidedAt = 0;
    for (const end = Date.now() + 150000; !home; ) {
        check(Date.now() < end, `did not end in Home as ${who.name} in 150 s`);
        for (const p of who.context.pages()) {
            if (p.isClosed() || hostOf(p) !== `home.${root}`) continue;
            const st = await homeState(p);
            if (st.account !== who.name) continue;
            if (st.known === "decided") decidedAt ||= Date.now();
            if (st.active || (decidedAt && Date.now() - decidedAt > 15000)) home = p;
        }
        const v = who.opened && !who.opened.isClosed() ? who.opened : undefined;
        if (!home && v && hostOf(v) === `vault.${root}`) {
            const title = words(await v.locator("#title").innerText().catch(() => ""));
            if (title !== "The account was not created" && (await v.locator("#act:not([hidden])").isVisible().catch(() => false))) {
                const label = words(await v.locator("#act").innerText().catch(() => ""));
                if (`${title}/${label}` !== acted) {
                    acted = `${title}/${label}`;
                    await press(v, "#act", `the vault's window, "${title}"`);
                }
            } else if (await v.locator("#fb-keep:not([hidden]) #fb-kept").isVisible().catch(() => false)) await press(v, "#fb-kept", "the vault's window: the passkey is kept");
        }
        if (!home) await pause(100);
    }
    const invite = page;
    who.page = who.home = page = home;
    if (invite !== home) await invite.close().catch(() => {});
    who.opened = undefined;
    // (The welcome's page for a name and a picture, where Home shows it: passed.)
    let passedBy = "";
    if ((await homeState(page)).active === WELCOME) {
        const welcome = await until("the welcome's page for a name and a picture", async () => {
            const f = page.frames().find((f) => hostOf(f) === `${WELCOME}.${root}` && pathOf(f) === "/welcome.html");
            return f && (await f.locator("#skip").isVisible()) ? f : undefined;
        });
        passedBy = `; the welcome's page was passed by "${await press(welcome, "#skip", "the welcome's page for a name and a picture")}"`;
        await until("the welcome's page, gone", async () => !page.frames().some((f) => hostOf(f) === `${WELCOME}.${root}` && pathOf(f) === "/welcome.html"));
    }
    return `in Home as ${who.name}; the passkey was asked for ${asked(who).length} time(s): ${asked(who).join(", ")}${passedBy}`;
};
const A = await person(newName("a"));
await step(`1. ${A.name} signs up by the host's invitation and is in Home`, () => signUp(A), true);
const B = await person(newName("b"));
await step(`2. ${B.name} signs up the same way, in a browser of its own (somebody to give to: its window stays on Home)`, () => signUp(B), true);

// ------------------------------------------------------------------ 3: the page, open under Home
/** Nifty's own document ("/"), in a window that shows Home: a frame of it. */
const niftyIn = (p) => p.frames().find((f) => hostOf(f) === `${APP}.${root}` && pathOf(f) === "/");
/** Opens Nifty in a window of `who` that shows Home, by a link to it. Returns the view and how it was reached. */
const openNifty = async (who, homePage) => {
    const before = asked(who).length;
    await homePage.bringToFront();
    await homePage.goto(`${HOME}/@${APP}/`);
    await until(`Home as ${who.name}`, async () => (await homeState(homePage)).account === who.name);
    const how = await until("Nifty in Home's frame, or the store's page of it", async () => {
        if (niftyIn(homePage)) return "Home opened the page at once";
        const store = homePage.frames().find((f) => hostOf(f) === `appstore.${root}`);
        // (The store draws "Add app" before it knows who is signed in, and keeps it disabled until then: it is
        // pressed once it can be, as a person waits for a dimmed button.)
        const add = store?.locator("button:has-text('Add app')");
        if (add && (await add.isVisible().catch(() => false)) && (await add.isEnabled().catch(() => false))) return `the store's page of it, "${await press(store, "button:has-text('Add app')", "the store's page of Nifty")}"`;
    });
    // (After "Add app" Home opens the place the link named by itself; where it has not in a while, the link is followed again.)
    for (const end = Date.now() + 15000; !niftyIn(homePage) && Date.now() < end; ) await pause(250);
    if (!niftyIn(homePage)) await homePage.goto(`${HOME}/@${APP}/`);
    const view = await until("Nifty in Home's frame", async () => niftyIn(homePage));
    await pageUp(view, who.name);
    const onTheWay = asked(who).slice(before);
    check(onTheWay.length <= 1 && onTheWay.every((a) => a === "get@vault"), `the passkey was asked for on the way: ${onTheWay.join(", ")}`);
    return { view, said: `${how}; in Home's frame; the passkey was asked for ${onTheWay.length} time(s) on the way${onTheWay.length ? ` (${onTheWay.join(", ")})` : ""}` };
};
await step(`3. ${A.name} opens Nifty in Home: the page is drawn for the account, its lists empty, nothing marked, nothing said`, async () => {
    const got = await openNifty(A, A.home);
    first = got.view;
    MARK = await mark(first);
    await shot(first, "page");
    const d = await drawn(first);
    check(!d.pending, 'the page is marked "Pending" with nothing done');
    lookedAt(d, "opened");
    check(d.counts === "0/0/0" && d.owned.length + d.incoming.length + d.issuers.length === 0, `a new account's page lists something: ${brief(d)}`);
    return `${got.said}; Yours/Offered to you/Accept at once: ${d.counts}`;
}, true);

// ------------------------------------------------------------------ 4: the terminal, signed in as A
const password = `walk ${Math.random().toString(36).slice(2)} ${Math.random().toString(36).slice(2)}`;
const unlock = () => clpsi(["vault", "unlock", "--password-stdin"], password + "\n");
await step(`4. the terminal: clpsi with a scratch home of its own, signed in as ${A.name} by the Vault's page in ${A.name}'s browser`, async () => {
    clHome = fs.mkdtempSync("/tmp/nft-term-");
    // (Never the home of whoever runs the walk, nor anything in it: not ~/.clpsi.)
    check(!fs.realpathSync(clHome).startsWith(fs.realpathSync(os.homedir()) + path.sep) && path.basename(clHome) !== ".clpsi", `the terminal's home ${clHome} is under ${os.homedir()}`);
    env = { PATH: process.env.PATH, HOME: clHome, CLPSI_HOME: clHome, CLPSI_NO_BROWSER: "1", CLPSI_PASSPHRASE_STORE: "file", CLPSI_LOG: path.join(clHome, "dev.log"), CLPSI_SIGNIN_LINK_FILE: path.join(clHome, "link.txt") };
    const nobody = await clpsi(["whoami"]);
    const set = await unlock();
    const locked = await clpsi(["vault", "lock"]);
    check(set.code === 0 && locked.code === 0, `the terminal's vault: a password chosen (exit ${set.code}), locked (exit ${locked.code}): ${words(set.err + locked.err).slice(-300)}`);
    // clpsi's own screen: sign in with the browser. It writes the link and the code where the walk reads them.
    const signIn = openView(undefined, `until:Create_an_account Enter until:Sign_in_with_your_browser Enter until:Which_account text:${A.name} Enter until:Type_it_there dump until:taken_in dump`, "sign-in");
    await firstScreen(signIn, "the terminal's sign-in screen");
    const [link, code] = await until("the link and the code of the terminal's sign-in", async () => {
        const lines = fs.existsSync(env.CLPSI_SIGNIN_LINK_FILE) ? fs.readFileSync(env.CLPSI_SIGNIN_LINK_FILE, "utf8").split("\n") : [];
        return lines.length >= 2 ? lines : undefined;
    }, 15000);
    const before = asked(A).length;
    const cl = await A.context.newPage();
    await cl.goto(link);
    await cl.waitForSelector("#view-start:not([hidden]) #cl-name", { timeout: T });
    await cl.fill("#cl-name", A.name);
    await cl.fill("#cl-code", code);
    await cl.waitForSelector("#cl-approve:not([disabled])", { timeout: T });
    await cl.click("#cl-approve");
    const said = await until("the Vault's page to finish", async () => {
        const s = words(await cl.locator("main").innerText().catch(() => ""));
        if (/signed in as|not signed in/i.test(s)) return s;
        if (await cl.locator("#act:not([hidden])").isVisible().catch(() => false)) await cl.click("#act").catch(() => {});
    }, 90000);
    const end = await ended(signIn, 100000);
    await unlock();
    // (The account whose key is now in this terminal is chosen on clpsi's own screen.)
    const chosen = await clpsi(["open", "--headless", "--size", SIZE, "--keys", "until:Create_an_account Enter until:its_key_is_in_this_terminal Down Enter wait:6000 dump"]);
    const who = await clpsi(["whoami"]);
    check(words(who.out).includes(`${A.name} on`), `the terminal is not signed in as ${A.name}: whoami says "${words(who.out + who.err)}"; the Vault's page said "${said.slice(0, 200)}"; the sign-in ended with ${end ?? "no end in 100 s"}; clpsi's screen: "${words(chosen.out + chosen.err).slice(-700)}"`);
    await cl.close();
    // (The page is in front again, as it is beside a terminal: looked at, and not touched.)
    await A.home.bringToFront();
    lookedAt(await drawn(first), "after the terminal's sign-in");
    return `its home: ${clHome} (whoami there before: "${words(nobody.out + nobody.err).slice(0, 80)}"); the Vault's page: "${said.slice(0, 120)}"; whoami: "${words(who.out + who.err)}"; the passkey was asked for ${asked(A).length - before} time(s) for it: ${asked(A).slice(before).join(", ")}`;
}, true);

// ------------------------------------------------------------------ 5: the terminal view, beside the page
await step(`5. clpsi open ${APP}: the title "Nifty" with the account, and the three lists the page shows (each "None")`, async () => {
    const started = Date.now();
    const view = openView(APP, "until:Yours dump", "opened");
    const s = screenOf((await firstScreen(view, "the terminal view, drawn from an answer")).text);
    const took = Date.now() - started;
    check((await ended(view, 30000)) === 0, `clpsi open ${APP} ended with ${view.code ?? "no end in 30 s"}: ${told(view)}`);
    check(s.answered && s.account === A.name, `the terminal view is not Nifty drawn for ${A.name}: ${told(view)}`);
    check(!s.notFollowed, `the terminal view says "Not updating by itself right now": ${told(view)}`);
    const d = await drawn(first);
    lookedAt(d, "beside the terminal view");
    check(same(viewLists(s), pageLists(d)), `the terminal view and the page do not list the same. THE VIEW: ${listed(viewLists(s))}. THE PAGE: ${listed(pageLists(d))}`);
    check(s.none.every(Boolean) && s.yours.length + s.offered.length + s.issuers.length === 0, `a new account's terminal view lists something: ${told(view)}`);
    return `drawn ${took} ms after the command began; "Nifty   @${s.account}"; ${listed(viewLists(s))}; the page: ${listed(pageLists(d))}`;
}, true);

/**
 * ONE CHANGE MADE IN THE TERMINAL VIEW, with the page open and only looked at. `keys`: what is played in the view;
 * its first `dump` is the screen just before the key that sends the change, and its last the screen at its end.
 * `shown`: what the page is to show of it, with nothing pressed there. `done`: the word the view says of it.
 */
const fromTerminal = async (label, keys, shown, done) => {
    const before = asked(A).length;
    lookedAt(await drawn(first), `before ${label}`);
    await record(first);
    await unlock();
    const view = openView(APP, keys, label.replace(/\W+/g, "-"));
    const keyAt = (await firstScreen(view, `the terminal view, ready for ${label}`)).at;
    // The page: nothing is pressed in it, and it is not brought to the front.
    let seen;
    for (;;) {
        const d = await drawn(first).catch(() => undefined);
        if (d && shown(d) && !d.pending) seen = d;
        if (seen || Date.now() > keyAt + LIMIT) break;
        await pause(100);
    }
    // (The view, to its end: what it said, and what it shows of its own change.)
    await ended(view, 45000);
    const last = screenOf(lastScreen(view));
    if (!seen) {
        const d = await drawn(first);
        check(false, `${label}: THE OPEN PAGE DID NOT SHOW IT within ${LIMIT / 1000} s of the key. THE PAGE (${d.mark === MARK ? "not loaded again" : "LOADED AGAIN"}): ${brief(d)}. THE TERMINAL VIEW (exit ${view.code ?? "none yet"}): ${told(view)}`);
    }
    lookedAt(seen, label);
    check(view.code === 0, `${label}: the page shows it, and clpsi ended with ${view.code ?? "no end in 45 s"}: ${told(view)}`);
    check(view.out.includes(done), `${label}: the terminal view never said "${done}": ${told(view)}`);
    check(!last.notFollowed, `${label}: the terminal view says "Not updating by itself right now"`);
    // What the page wrote down, and when: the first time it showed the change, confirmed.
    const at = (await recorded(first)).log.find((d) => shown(d) && !d.pending)?.at;
    const saidAt = view.dumps.find((dump) => dump.text.includes(done))?.at;
    const prompts = asked(A).slice(before);
    check(prompts.length === 0, `${label}: the browser's passkey was asked for ${prompts.length} time(s) for a change made in the terminal: ${prompts.join(", ")}`);
    felt.push(`${label}: on the open page ${ms(at - keyAt)} after the screen written just before the key; the terminal view said "${done}" ${ms(saidAt - keyAt)} after that screen`);
    return { seen, view, last, said: `the open page showed it ${ms(at - keyAt)} after the screen the view wrote just before the key (the view said "${done}" ${ms(saidAt - keyAt)} after that screen); nothing pressed in the page, not loaded again; the browser's passkey was not asked for` };
};
/** Screens written again and again with no key sent: about three a second, for two minutes at the least. */
const WATCH = Array.from({ length: 400 }, () => "wait:200 dump").join(" ");
/**
 * ONE CHANGE MADE ON THE PAGE, with a terminal view open and only looked at: opened before the press (`ready`: the
 * words its screen is waited for before its first `dump`), and NO KEY is sent to it. `shown`: what the page shows of
 * the change once the network has it. `inView`: what a screen of the view is to say of it.
 */
const fromPage = async (label, ready, make, shown, inView) => {
    const view = openView(APP, `until:${ready} dump ${WATCH}`, label.replace(/\W+/g, "-"));
    const opened = screenOf((await firstScreen(view, `the terminal view, open before ${label}`)).text);
    check(opened.answered && opened.account === A.name && !opened.notFollowed, `the terminal view, open before ${label}, ${opened.notFollowed ? 'says "Not updating by itself right now"' : `is not Nifty drawn for ${A.name}`}: ${told(view)}`);
    check(!inView(opened), `${label}: the terminal view shows it before anything was pressed: ${told(view)}`);
    const before = asked(A).length;
    await windowOf(first).bringToFront();
    await record(first);
    await make();
    const here = await until(`${label}, on the page`, async () => {
        const d = await drawn(first);
        return shown(d) && !d.pending ? d : undefined;
    });
    lookedAt(here, label);
    const a = await recorded(first);
    const pressAt = a.pressed;
    // The terminal view: every screen it wrote since the press is read; none was asked for by a key.
    const has = () => view.dumps.find((dump) => dump.at >= pressAt && ((s) => inView(s) && !s.sending)(screenOf(dump.text)));
    while (!has() && Date.now() <= pressAt + LIMIT && view.code === undefined) await pause(50);
    const got = has();
    const screens = view.dumps.length;
    // (The screen before it, which did not have it: the view came to show it between the two.)
    const earlier = got ? view.dumps[view.dumps.indexOf(got) - 1]?.at : undefined;
    view.child.kill();
    check(got && got.at - pressAt <= LIMIT, `${label}: THE OPEN TERMINAL VIEW DID NOT SHOW IT within ${LIMIT / 1000} s of the press${view.code === undefined ? "" : ` (clpsi ended, exit ${view.code})`}. THE PAGE: ${brief(here)}. THE VIEW's last screen of ${screens} (no key sent): ${told(view)}`);
    const s = screenOf(got.text);
    check(!s.notFollowed, `${label}: the terminal view says "Not updating by itself right now"`);
    const since = (fn) => a.log.find((d) => d.at >= pressAt && fn(d))?.at;
    const pendingAt = since((d) => d.pending), confirmedAt = since((d) => shown(d) && !d.pending);
    const prompts = asked(A).slice(before);
    check(prompts.length <= 1 && prompts.every((p) => p.endsWith("@vault")), `${label}: the passkey was asked for ${prompts.length} time(s): ${prompts.join(", ")}`);
    const when = (at) => (!Number.isFinite(at) ? "not seen" : at < pressAt ? `${pressAt - at} ms before the press` : `${at - pressAt} ms after the press`);
    const between = `in a screen written ${when(got.at)}, and not in the one before it, written ${when(earlier)}`;
    felt.push(`${label}: in the open terminal view ${between} (the page: "Pending" ${ms(pendingAt - pressAt)} after the press, confirmed ${ms(confirmedAt - pressAt)})`);
    return { here, s, said: `the open terminal view, no key sent, had it ${between} (${screens} screens written); the page: "Pending" ${ms(pendingAt - pressAt)} after the press, confirmed ${ms(confirmedAt - pressAt)}; the passkey was asked for ${prompts.length} time(s)${prompts.length ? ` (${prompts.join(", ")})` : ""}` };
};
const free = (id) => (d) => row(d, id)?.words === `#${id} by @${A.name}` && same(row(d, id).buttons, ["Give", "Burn"]);
const onOffer = (id) => (d) => row(d, id)?.words === `#${id} by @${A.name} offered to @${B.name}` && same(row(d, id).buttons, ["Take back"]);

// ------------------------------------------------------------------ 6: the terminal to the page, a new NFT
let one, two;
await step(`6. THE TERMINAL TO THE PAGE: n in the terminal view; the open page shows the new NFT under "Yours", nothing pressed in it, not loaded again`, async () => {
    const got = await fromTerminal("a new NFT, made in the terminal view", "until:Yours dump n until:Made. dump until:Yours__1 dump", (d) => d.owned.length > 0, "Made.");
    check(got.seen.owned.length === 1, `one n made ${got.seen.owned.length} rows on the page: ${brief(got.seen)}`);
    one = got.seen.owned[0].id;
    check(free(one)(got.seen), `the page's row of the new NFT says "${got.seen.owned[0].words}" and offers ${got.seen.owned[0].buttons.join(", ")}`);
    check(same(viewLists(got.last), pageLists(got.seen)), `the terminal view and the page do not list the same. THE VIEW: ${listed(viewLists(got.last))}. THE PAGE: ${listed(pageLists(got.seen))}`);
    await shot(first, "made-in-the-terminal");
    return `#${one}; ${got.said}; both list: ${listed(pageLists(got.seen))}`;
});

// ------------------------------------------------------------------ 7: the page to the terminal, a new NFT
await step(`7. THE PAGE TO THE TERMINAL: "New NFT" pressed on the page; a terminal view that is open, with no key sent, shows the second NFT`, async () => {
    check(one, "there is no first NFT (step 6)");
    const got = await fromPage("a new NFT, made on the page", `#${one}_`, () => press(first, by("mint"), "Nifty, Yours"), (d) => d.owned.length === 2, (s) => s.yours.length === 2);
    two = got.here.owned.find((r) => r.id !== String(one)).id;
    check(free(two)(got.here), `the page's row of the new NFT says "${row(got.here, two)?.words}" and offers ${row(got.here, two)?.buttons.join(", ")}`);
    check(same(viewLists(got.s), pageLists(got.here)), `the terminal view and the page do not list the same. THE VIEW: ${listed(viewLists(got.s))}. THE PAGE: ${listed(pageLists(got.here))}`);
    await shot(first, "made-on-the-page");
    return `#${two}; ${got.said}; both list: ${listed(pageLists(got.here))}`;
});

// ------------------------------------------------------------------ 8: the terminal to the page, a Give
await step(`8. THE TERMINAL TO THE PAGE: the first NFT given to ${B.name} in the terminal view (g, the account, Tab, a memo, Enter); the open page shows it "offered to @${B.name}" with Take back, nothing pressed in it`, async () => {
    check(one, "there is no first NFT (step 6)");
    // (The row pointed at when the view opens is the first: the arrow is moved to the row of the first NFT, which
    // the form then names.)
    const down = Math.max(0, (await drawn(first)).owned.findIndex((r) => r.id === String(one)));
    const typed = (text) => `text:${text.replaceAll(" ", "_")}`;
    const keys = `until:#${one}_ ${"Down ".repeat(down)}g until:Give_#${one} ${typed(B.name)} Tab ${typed(MEMO)} dump Enter until:Sent. dump until:waiting dump`;
    const got = await fromTerminal(`#${one} given to ${B.name} in the terminal view`, keys, onOffer(one), "Sent.");
    // (The form, as it was when Enter was pressed: the account and the memo, each in its own field.)
    const form = words(got.view.dumps[0].text.replace(/[\u2500-\u257f]/g, " "));
    check(form.includes(`Give #${one} To ${B.name} Memo ${MEMO} ${MEMO.length}/80`), `the view's form was not the account and the memo typed: "${form.slice(0, 600)}"`);
    check(held(got.last, one)?.offeredTo === B.name, `the terminal view does not show #${one} on offer to ${B.name}: ${told(got.view)}`);
    check(same(viewLists(got.last), pageLists(got.seen)), `the terminal view and the page do not list the same. THE VIEW: ${listed(viewLists(got.last))}. THE PAGE: ${listed(pageLists(got.seen))}`);
    await shot(first, "given-in-the-terminal");
    return `memo "${MEMO}"; ${got.said}; both list: ${listed(pageLists(got.seen))}`;
});

// ------------------------------------------------------------------ 9: the page to the terminal, a Take back
await step(`9. THE PAGE TO THE TERMINAL: Take back pressed on that row of the page; a terminal view that is open, with no key sent, shows it as ${A.name}'s alone again`, async () => {
    check(one && onOffer(one)(await drawn(first)), `#${one ?? "?"} is not on offer to ${B.name} on the page (step 8)`);
    const got = await fromPage(`the offer of #${one} taken back on the page`, `@${B.name}__waiting`, () => press(first, `${yours(one)} ${by("take-back")}`, `Nifty, the row of #${one}`), free(one), (s) => !!held(s, one) && held(s, one).offeredTo === "");
    check(same(viewLists(got.s), pageLists(got.here)), `the terminal view and the page do not list the same. THE VIEW: ${listed(viewLists(got.s))}. THE PAGE: ${listed(pageLists(got.here))}`);
    await shot(first, "taken-back-on-the-page");
    return `${got.said}; both list: ${listed(pageLists(got.here))}`;
});

await finish();
