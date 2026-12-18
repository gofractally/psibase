// quote.mjs: FORUM'S POSTS AS THE PLUGIN DRAWS THEM, AND "QUOTE", walked by two new people on a chain made for testing.
//
//   1. two people sign up by the host's invitation, each in a browser of their own;
//   2. the first starts a community and a topic whose first post has Markdown in it, and things a post must never
//      become: an element with a handler, a script, a link that runs something. The post is drawn with its bold, its
//      link (http/https, opened apart, rel="noopener noreferrer nofollow"), its code and its list; what was typed as
//      HTML is read as the characters it was typed in, nothing of it ran, and no picture, script or frame is in it;
//   3. the second joins and answers post 1 with its own "Reply" (as before): post 2, marked as an answer to post 1;
//   4. the second SELECTS WORDS in post 1: "Quote" is drawn by the selection, in the window, at least 44 high (wide:
//      above where the selection begins; a phone's window: under where it ends, clear of the phone's own menu);
//   5. "Quote" puts the quote into the reply's field, which is brought into the window, and the reply answers post 1;
//   6. the reply is posted: post 3 shows the quote as a block, "@<author> said:", whose link is post 1's address in
//      Home, and the person's own words under it;
//   7. the quote's link goes to the quoted post, in the page;
//   8. a quote typed by hand that names SOMEBODY ELSE as the author of post 1 is drawn with post 1's real author.
//
// HOW WORDS ARE SELECTED. In Chromium on the wide window the pointer is dragged across them, as a person does. In
// Playwright's WebKit, and at a phone's size, a drag by the pointer does not select as a person's finger or mouse
// does there, so the walk sets the selection through the page's own Selection API to exactly what such a drag leaves
// (the same two ends), and says so in its line. A PHONE'S OWN MENU for a selection is not drawn by either engine
// here: that the button is clear of it is by where it is placed (under the selection), not seen.
//
// One engine and ONE SIZE a run (VIEW); with no VIEW, both sizes one after the other. Presses are made where the
// thing is drawn, once it has come to rest: one that cannot be brought into the window, that something is drawn
// over, or (narrow) that is smaller than 44 by 44 where a finger needs it, is a RED. WebKit is Playwright's WebKit
// with a software passkey (Vault e2e/soft-passkey.mjs): NOT Safari.
//
//   PSIBASE_HOST=<host> PSIBASE_CA=<the CA's directory> [WALK_BROWSER=webkit] [VIEW=1280x800] [SHOTS=<dir>]
//   [PLAYWRIGHT_CORE=<a directory that holds node_modules/playwright-core>] [CHROME=<Chromium's executable>]
//       node quote.mjs <https-port>
import { execFileSync, spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import { createRequire } from "node:module";
import { fileURLToPath } from "node:url";
import { softPasskeys } from "../../Vault/e2e/soft-passkey.mjs";
import { firstContact } from "../../Supervisor/ui/e2e/first-contact.mjs";

const port = process.argv[2];
const lacking = ["PSIBASE_HOST", "PSIBASE_CA"].filter((name) => !process.env[name]);
if (!/^\d+$/.test(port ?? "") || lacking.length) {
    console.error(`not started: ${lacking.length ? `not set: ${lacking.join(", ")}` : "the first argument is the chain's https port"} (see the top of this file)`);
    process.exit(2);
}
if (!process.env.VIEW) {
    let bad = 0;
    for (const VIEW of ["1280x800", "390x844"]) bad += spawnSync(process.execPath, [fileURLToPath(import.meta.url), port], { stdio: "inherit", env: { ...process.env, VIEW } }).status === 0 ? 0 : 1;
    process.exit(bad ? 1 : 0);
}
const pw = createRequire(process.env.PLAYWRIGHT_CORE ? path.join(process.env.PLAYWRIGHT_CORE, "/") : path.join(process.cwd(), "/"))("playwright-core");
const ENGINE = process.env.WALK_BROWSER === "webkit" ? "webkit" : "chromium";
const [W, Hh] = process.env.VIEW.split("x").map(Number);
const VIEW = `${W}x${Hh}`;
const NARROW = W <= 700;
const host = process.env.PSIBASE_HOST;
const ca = process.env.PSIBASE_CA;
const root = `${host}:${port}`;
const T = 60000;
const shots = process.env.SHOTS;
if (shots) fs.mkdirSync(shots, { recursive: true });
const origin = (app) => `https://${app}.${root}`;
const HOME = origin("home");
const words = (text) => (text ?? "").replace(/\s+/g, " ").trim();
const letters = (n) => Array.from({ length: n }, () => String.fromCharCode(97 + Math.floor(Math.random() * 26))).join("");
const RUN = letters(5);
// (Free names: four characters or more, with a digit.)
const [A, B] = ["a", "b"].map((l) => `${l}${RUN}${Math.floor(Math.random() * 90) + 10}`);
const SLUG = `quote-${RUN}`;
const tag = `[${ENGINE} ${VIEW}]`;

let failed = 0, passed = 0;
const reds = [];
const check = (ok, what) => {
    if (!ok) throw new Error(what);
};
const red = (what) => {
    reds.push(what);
    console.log(`     RED  ${what}`);
};
const people = [];
let browser;
const forumFrame = (P) => P.page.frames().find((f) => f.parentFrame() === P.page.mainFrame() && f.url().startsWith(origin("forum")));
const finish = async () => {
    console.log(`${tag} ${passed} ok, ${failed} FAIL, ${reds.length} RED; prompts of the passkey: ${people.map((P) => `${P.name}: ${P.soft?.asked.map((a) => `${a.op}@${a.rpId.split(".")[0]}${a.ok ? "" : "(refused)"}`).join(",")}`).join("; ")}`);
    await browser?.close().catch(() => {});
    process.exit(failed || reds.length ? 1 : 0);
};
let shotN = 0;
const shot = async (P, name) => {
    if (shots) await P.page.screenshot({ path: `${shots}/quote-${ENGINE}-${VIEW}-${String(++shotN).padStart(2, "0")}-${name}.png` }).catch(() => {});
};
/** A step: a FAIL ends the walk (what follows stands on it). */
const step = async (label, fn) => {
    try {
        const said = await fn();
        passed += 1;
        console.log(`ok   ${tag} ${label}${said ? ` — ${said}` : ""}`);
    } catch (e) {
        failed += 1;
        console.log(`FAIL ${tag} ${label} — ${String(e?.message ?? e).slice(0, 14000)}`);
        for (const P of people) {
            if (shots) await P.page.screenshot({ path: `${shots}/quote-fail-${ENGINE}-${VIEW}-${failed}-${P.name}.png` }).catch(() => {});
            console.log(`     at ${P.name}: ${P.page.url().slice(0, 160)}: "${words(await P.page.locator("body").innerText().catch(() => "")).slice(0, 200)}" | Forum: "${words((await forumFrame(P)?.locator("body").innerText().catch(() => "")) ?? "").slice(0, 700)}"${P.said.length ? ` | errors: ${P.said.slice(-4).join(" ¦ ")}` : ""}`);
        }
        await finish();
    }
};

// ------------------------------------------------------------------ the browser: one context a person
if (ENGINE === "webkit") browser = await pw.webkit.launch({ headless: true });
else {
    const exe = process.env.CHROME ?? path.join(process.env.HOME, "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64", "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing");
    // (The node's own certificate is pinned: the leaf the CA signed.)
    const key = execFileSync("openssl", ["x509", "-in", path.join(ca, `${host}.pem`), "-pubkey", "-noout"]);
    const der = execFileSync("openssl", ["pkey", "-pubin", "-outform", "der"], { input: key });
    browser = await pw.chromium.launch({ executablePath: exe, headless: true, args: [`--ignore-certificate-errors-spki-list=${createHash("sha256").update(der).digest("base64")}`, "--disable-features=LocalNetworkAccessChecks"] });
}
const person = async (name) => {
    const P = { name, opened: undefined, outside: [] };
    P.context = await browser.newContext({ viewport: { width: W, height: Hh }, ...(ENGINE === "webkit" ? { ignoreHTTPSErrors: true } : {}) });
    await firstContact(P.context, ENGINE);
    P.soft = await softPasskeys(P.context, { prf: true });
    P.context.on("page", (p) => {
        if (P.page && p !== P.page) P.opened = p;
    });
    // (Every address asked that is not of the network's own hosts.)
    P.context.on("request", (r) => {
        try {
            const u = new URL(r.url());
            if (/^https?:$/.test(u.protocol) && u.host !== root && !u.host.endsWith(`.${root}`)) P.outside.push(r.url().slice(0, 120));
        } catch {
            // (Not an address of a host.)
        }
    });
    P.said = [];
    P.context.on("console", (m) => {
        if (m.type() === "error") P.said.push(m.text().slice(0, 200));
    });
    P.context.on("weberror", (e) => P.said.push(String(e.error()).slice(0, 200)));
    P.page = await P.context.newPage();
    people.push(P);
    return P;
};
const hostOf = (p) => {
    try {
        return new URL(p.url()).host;
    } catch {
        return "";
    }
};

// ------------------------------------------------------------------ looking, then pressing where it is drawn
const inWindow = (box, vp) => !!box && box.y >= 0 && box.y + box.height <= vp.height && box.x >= 0 && box.x + box.width <= vp.width;
/** Where `loc` is drawn once it has stopped moving (a sheet slides in; a page scrolls to its place). */
const atRest = async (page, loc) => {
    let box = await loc.boundingBox();
    for (const end = Date.now() + 3000; Date.now() < end; ) {
        await page.evaluate(() => new Promise((drawn) => requestAnimationFrame(() => requestAnimationFrame(drawn))));
        const next = await loc.boundingBox();
        const still = !!box && !!next && box.x === next.x && box.y === next.y && box.width === next.width && box.height === next.height;
        box = next;
        if (still) break;
    }
    return box;
};
/**
 * A press at the middle of the thing, where it is drawn at rest. A thing further down a page that scrolls is scrolled
 * to first, as a person does; `fixed`: it must be in the window as the screen comes up. `finger`: a control a finger
 * presses on a phone, which is 44 by 44 at the least (a link inside a line of words is not held to that).
 */
const press = async (P, selector, what, { fixed = false, finger = false, page = P.page } = {}) => {
    const loc = typeof selector === "string" ? page.locator(selector).first() : selector;
    await loc.waitFor({ state: "visible", timeout: T });
    const label = words(await loc.innerText().catch(() => "")) || "(no words)";
    const vp = page.viewportSize();
    let box = await atRest(page, loc);
    if (!inWindow(box, vp)) {
        if (fixed) red(`NOT IN THE WINDOW without scrolling: ${what}: "${label}" — ${VIEW}: at y ${Math.round(box?.y ?? -1)} to ${Math.round((box?.y ?? 0) + (box?.height ?? 0))} of ${vp.height}`);
        await loc.scrollIntoViewIfNeeded().catch(() => {});
        box = await atRest(page, loc);
    }
    check(inWindow(box, vp), `${what}: "${label}" cannot be brought into the window (${JSON.stringify(box)})`);
    if (NARROW && finger && (box.width < 43.5 || box.height < 43.5)) red(`SMALLER THAN 44x44 at ${VIEW}: ${what}: "${label}" is ${Math.round(box.width)}x${Math.round(box.height)}`);
    const covered = !(await loc.evaluate((el) => {
        const r = el.getBoundingClientRect();
        const at = document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2);
        return !!at && (el === at || el.contains(at) || at.contains(el));
    }).catch(() => true));
    if (covered) red(`SOMETHING ELSE IS DRAWN OVER IT: ${what}: "${label}"`);
    // A THING IN AN APP'S FRAME: Home may be drawing something of its own over the frame there: its question for
    // another app (the sheet, its dimmed part, or the question's own page), during which the app's frame takes no
    // press at all (Home main.ts `underAsking`). A person sees it and answers it first; so does the walk, and says
    // so. What is at the point must be THE FRAME THE THING IS IN, and no other frame.
    if (page === P.page && (await loc.evaluate(() => window !== window.top).catch(() => false))) {
        const frame = await (await (await loc.elementHandle()).ownerFrame()).frameElement();
        const over = () => page.evaluate(({ x, y, frame }) => {
            const at = document.elementFromPoint(x, y);
            if (at === frame && !frame.hasAttribute("inert")) return "";
            return !at ? "nothing" : `${at.tagName.toLowerCase()}${at.id ? `#${at.id}` : ""}${at.className ? `.${String(at.className).split(" ")[0]}` : ""}${at.tagName === "IFRAME" ? `(${(at.getAttribute("src") ?? "").split("/")[2]?.split(".")[0]})` : ""}`;
        }, { x: box.x + box.width / 2, y: box.y + box.height / 2, frame });
        const first = await over();
        if (first) {
            console.log(`     (Home draws ${first} over ${what}: "${label}": answered or waited for before the press)`);
            for (const end = Date.now() + 15000; (await over()) && Date.now() < end; await page.waitForTimeout(150)) await allowProfiles(P);
            if (await over()) red(`HOME DRAWS ${await over()} OVER IT: ${what}: "${label}"`);
            box = await atRest(page, loc);
            P.atPress = `Home drew ${first} over it and what was over it had gone at the press`;
        }
    }
    await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2);
    return label;
};
const until = async (P, what, done, each = async () => {}, ms = 90000) => {
    for (const end = Date.now() + ms; ; await P.page.waitForTimeout(200)) {
        const got = await done();
        if (got) return got;
        check(Date.now() < end, typeof what === "function" ? await what() : what);
        await each();
    }
};
/** Home's question for Profiles (names and pictures), when it is up and at rest: "Allow". */
const allowProfiles = async (P) => {
    const ask = P.page.frames().find((f) => f.url().startsWith(origin("profiles")) && f.url().includes("approve"));
    if (!ask || !(await ask.locator("#allow").isVisible().catch(() => false)) || !(await P.page.locator("#ask:not([hidden]):not(.hold)").isVisible().catch(() => false))) return;
    await press(P, ask.locator("#allow").first(), "Home's question, Profile's page").catch(() => {});
};
/** The App Store's page of Forum, where Home shows it to a person who has not added the app: "Add". */
const addWhereAsked = async (P) => {
    const store = P.page.frames().find((f) => f.parentFrame() === P.page.mainFrame() && f.url().startsWith(origin("appstore")));
    const add = store?.locator('[data-testid="add-app"]').first();
    if (!add || !(await add.isVisible().catch(() => false)) || (await add.isDisabled().catch(() => true))) return;
    await press(P, add, "the App Store's page of Forum").catch(() => {});
};
/** Forum's frame in Home with `selector` shown, Home's questions answered on the way. */
const inForum = async (P, selector, what, ms = 90000) => {
    let f;
    await until(P, what, async () => {
        f = forumFrame(P);
        return !!f && (await f.locator(selector).first().isVisible().catch(() => false)) && !(await P.page.locator("#ask:not([hidden])").isVisible().catch(() => false));
    }, async () => (await addWhereAsked(P), await allowProfiles(P)), ms);
    return f;
};

// ------------------------------------------------------------------ 1: two new people
const signUp = async (P) => {
    await P.page.goto(`${HOME}/`);
    await press(P, P.page.getByText("Sign up / Sign in", { exact: true }).first(), "Home, signed out", { fixed: true });
    await P.page.waitForURL((u) => u.host === `supervisor.${root}`, { timeout: T });
    await press(P, "#view-welcome:not([hidden]) #start-providers button >> nth=0", "the sign-in page, New here?", { fixed: true });
    await P.page.waitForURL((u) => u.host === `x-signup.${root}`, { timeout: T });
    await press(P, "#providers button >> nth=0", "the sign-up service's page", { fixed: true });
    await P.page.waitForURL((u) => u.host === `invite.${root}` && u.pathname.startsWith("/i/"), { timeout: T });
    await P.page.locator("form #handle:not([disabled])").waitFor({ state: "visible", timeout: T });
    const field = await P.page.locator("form #handle").first().boundingBox();
    await P.page.mouse.click(field.x + field.width / 2, field.y + field.height / 2);
    await P.page.keyboard.type(P.name, { delay: 15 });
    await P.page.waitForFunction((want) => document.getElementById("handle-says")?.textContent?.includes(`${want} is free`), P.name, { timeout: T });
    await press(P, 'form button[type="submit"]', "the invite's page", { fixed: true });
    let home, acted = "";
    await until(P, `${P.name} did not end in Home`, async () => {
        for (const p of P.context.pages()) if (!p.isClosed() && hostOf(p) === `home.${root}` && (await p.evaluate(() => window.__home?.account).catch(() => undefined)) === P.name) return (home = p), true;
        return false;
    }, async () => {
        const v = P.opened && !P.opened.isClosed() ? P.opened : undefined;
        if (!v || hostOf(v) !== `vault.${root}`) return;
        if (await v.locator("#act:not([hidden])").isVisible().catch(() => false)) {
            const now = `${words(await v.locator("#title").innerText().catch(() => ""))}/${words(await v.locator("#act").innerText().catch(() => ""))}`;
            if (now !== acted) {
                acted = now;
                await press(P, "#act", "the vault's window", { page: v }).catch(() => {});
            }
        } else if (await v.locator("#fb-keep:not([hidden]) #fb-kept").isVisible().catch(() => false)) await press(P, "#fb-kept", "the vault's window: the passkey is kept", { page: v }).catch(() => {});
    }, 150000);
    const invite = P.page;
    P.page = home;
    if (invite !== home) await invite.close().catch(() => {});
    P.opened = undefined;
    await P.page.bringToFront().catch(() => {});
};
const [a, b] = [await person(A), await person(B)];
for (const P of people) await step(`1. ${P.name} signs up by the host's invitation and is in Home`, () => signUp(P));

// ------------------------------------------------------------------ Forum
let TOPIC_ID = 0;
const TOPIC = () => `${HOME}/@forum/c/${SLUG}/t/${TOPIC_ID}`;
const postLink = (n) => `${TOPIC()}/${n}`;
const postsShown = async (f) => f.locator('[data-testid="post"]').evaluateAll((all) => all.map((p) => Number(p.dataset.number)));
/** The text of post `n` as it is drawn (its own, not that of a post shown inside it). */
const body = (f, n) => f.locator(`#p${n} .md[data-quotable="${n}"]`).last();
const composer = (f) => f.locator('[data-testid="composer"]');
const area = (f) => f.locator('textarea[aria-label="Your reply"]');
/** The reply as it stands is posted, and is post `number`. */
const post = async (P, number) => {
    const f = forumFrame(P);
    const button = composer(f).locator('button:has-text("Reply")').last();
    // (Scrolled to the middle of the window, clear of the bar a phone's window has at its foot. A note that something
    // was posted is drawn for a few seconds in this corner; a person waits for it to go.)
    await button.evaluate((el) => el.scrollIntoView({ block: "center" }));
    await until(P, "what is drawn over the reply's button did not go", () => button.evaluate((el) => {
        const r = el.getBoundingClientRect();
        const at = document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2);
        return !!at && (el === at || el.contains(at));
    }), async () => {}, 30000);
    await press(P, button, "Forum, the reply: Reply");
    // (The pointer is taken off the button: the note that it was posted stays for as long as the pointer is on it.)
    await P.page.mouse.move(P.page.viewportSize().width / 2, 120);
    await until(P, async () => `${P.name}'s reply did not become post ${number}: shown ${JSON.stringify(await postsShown(forumFrame(P)).catch(() => []))}; the reply's box: "${words((await composer(forumFrame(P)).innerText().catch(() => "")) ?? "").slice(0, 300)}"`, async () => (await postsShown(forumFrame(P)).catch(() => [])).includes(number), () => allowProfiles(P), 120000);
};

const FIRST = [
    "The first post, by the one who started the topic.",
    "",
    "It has **bold words**, a [link](https://example.com/a) and `code`.",
    "",
    '<img src=x onerror="window.__ran = 1"> <script>window.__ran = 2</script>',
    "",
    "[not a link](javascript:window.__ran=3)",
    "",
    "- one",
    "- two",
].join("\n");

await step(`2. ${A} starts the community ${SLUG} and a topic; its first post is drawn with its Markdown, and what was typed as HTML is characters`, async () => {
    await a.page.goto(`${HOME}/@forum/new`);
    let f = await inForum(a, "#c-name", "Forum's Start a community did not come up");
    await f.fill("#c-name", `Quote ${RUN}`);
    await f.fill("#c-slug", SLUG);
    await press(a, f.locator('button:has-text("Create community")').first(), "Forum, Start a community");
    await until(a, "the community was not made", async () => (forumFrame(a)?.url() ?? "").includes(`/c/${SLUG}`), () => allowProfiles(a));
    f = await inForum(a, 'button:has-text("New topic")', "the community's page did not come up");
    await press(a, f.locator('button:has-text("New topic")').first(), "Forum, the community: New topic");
    await f.locator("#t-title").waitFor({ state: "visible", timeout: T });
    await f.fill("#t-title", "How a quote is shown");
    await f.fill('textarea[aria-label="The first post"]', FIRST);
    await press(a, f.locator('[data-testid="new-topic"] button:has-text("Post topic")').first(), "Forum, New topic: Post topic");
    await f.locator('[data-testid="topic-row"] a').first().waitFor({ state: "visible", timeout: 120000 });
    const href = await f.locator('[data-testid="topic-row"] a').first().getAttribute("href");
    TOPIC_ID = Number(/\/t\/(\d+)/.exec(href ?? "")?.[1]);
    check(TOPIC_ID > 0, `the topic's row links to ${href}`);
    await a.page.goto(TOPIC());
    f = await inForum(a, "#p1 .md", "the topic did not come up");
    if (process.env.JOIN_ONLY) return "the topic is up (JOIN_ONLY: how it is drawn is not looked at)";
    const drawn = await body(f, 1).evaluate((md) => ({
        text: md.innerText,
        strong: [...md.querySelectorAll("strong")].map((e) => e.textContent),
        code: [...md.querySelectorAll("code")].map((e) => e.textContent),
        items: [...md.querySelectorAll("ul > li")].map((e) => e.textContent.trim()),
        links: [...md.querySelectorAll("a")].map((e) => ({ says: e.textContent, href: e.getAttribute("href"), rel: e.getAttribute("rel"), target: e.getAttribute("target") })),
        elements: [...new Set([...md.querySelectorAll("*")].map((e) => e.tagName.toLowerCase()))].sort(),
        handlers: [...md.querySelectorAll("*")].flatMap((e) => [...e.attributes].map((at) => at.name)).filter((name) => name.startsWith("on") || name === "style" || name === "src"),
        ran: window.__ran ?? null,
    }));
    await shot(a, "first-post");
    check(drawn.strong.join() === "bold words" && drawn.code.join() === "code" && drawn.items.join() === "one,two", `the Markdown is drawn as ${JSON.stringify({ strong: drawn.strong, code: drawn.code, items: drawn.items })}`);
    check(drawn.links.length === 1 && drawn.links[0].says === "link" && drawn.links[0].href === "https://example.com/a" && drawn.links[0].rel === "noopener noreferrer nofollow" && drawn.links[0].target === "_blank", `the links: ${JSON.stringify(drawn.links)}`);
    check(drawn.elements.every((name) => ["p", "br", "strong", "em", "code", "pre", "a", "blockquote", "ul", "ol", "li", "h3", "h4", "h5", "h6", "span"].includes(name)), `elements in the post's text: ${drawn.elements.join()}`);
    check(drawn.handlers.length === 0, `attributes that run or fetch something: ${drawn.handlers.join()}`);
    check(drawn.text.includes('<img src=x onerror="window.__ran = 1"> <script>window.__ran = 2</script>'), `what was typed as HTML is not there as it was typed: "${words(drawn.text)}"`);
    check(drawn.text.includes("not a link") && !drawn.text.includes("javascript:"), `the link that runs something: "${words(drawn.text)}"`);
    check(drawn.ran === null, `something of the post ran: window.__ran = ${drawn.ran}`);
    check(a.outside.length === 0, `asked outside the network's own hosts: ${a.outside.join(" ")}`);
    return `post 1: bold, a link (${drawn.links[0].rel}, ${drawn.links[0].target}), code, a list of ${drawn.items.length}; elements ${drawn.elements.join(" ")}; the typed HTML reads as typed; nothing ran`;
});

await step(`3. ${B} joins and answers post 1 with its own "Reply": post 2, marked as an answer to @${A}`, async () => {
    await b.page.goto(TOPIC());
    let f = await inForum(b, '[data-testid="post"]', `${B}: the topic did not come up`);
    // (The topic's foot: "Join this community to reply." and its button.)
    const join = f.locator('div:has(> span:text-is("Join this community to reply.")) button:has-text("Join community")');
    await until(b, `${B}: neither Join nor the reply's box`, async () => (await join.isVisible().catch(() => false)) || (await area(f).isVisible().catch(() => false)), () => allowProfiles(b));
    let pressed = "";
    // ---- WHAT HAPPENS AT THE PRESS OF "Join community" (looked at only; nothing of it is pressed) ----
    const listen = () => {
        const short = (v) => {
            try {
                return JSON.stringify(v, (_k, x) => (typeof x === "string" && x.length > 60 ? `${x.slice(0, 60)}…` : x instanceof Uint8Array || x instanceof ArrayBuffer ? "(bytes)" : x))?.slice(0, 260);
            } catch {
                return String(v).slice(0, 80);
            }
        };
        const d = (window.__d = { t0: Date.now(), log: [] });
        const say = (what) => d.log.push(`+${Date.now() - d.t0} ${what}`);
        window.addEventListener("click", (e) => say(`click on ${e.target?.tagName?.toLowerCase()}${e.target?.id ? `#${e.target.id}` : ""} "${(e.target?.textContent ?? "").trim().slice(0, 20)}"`), true);
        window.addEventListener("pointerdown", (e) => say(`pointerdown on ${e.target?.tagName?.toLowerCase()}${e.target?.id ? `#${e.target.id}` : ""}`), true);
        window.addEventListener("message", (e) => say(`message from ${e.origin.split(".")[0].replace("https://", "")}: ${short(e.data)}`));
        window.addEventListener("error", (e) => say(`error ${e.message}`));
        window.addEventListener("unhandledrejection", (e) => say(`rejection ${String(e.reason).slice(0, 120)}`));
        const sent = MessagePort.prototype.postMessage;
        MessagePort.prototype.postMessage = function (data, ...rest) {
            say(`port.postMessage ${short(data)}`);
            return sent.call(this, data, ...rest);
        };
    };
    const stage = () => b.page.evaluate(() => ({
        ask: (() => { const a = document.getElementById("ask"); return a ? `${a.hidden ? "hidden" : "shown"} class="${a.className}"` : "none"; })(),
        stage: [...(document.getElementById("stage")?.children ?? [])].map((c) => `${c.tagName.toLowerCase()}${c.id ? `#${c.id}` : ""}${c.hasAttribute("inert") ? "[inert]" : ""}${c.hidden ? "[hidden]" : ""}${c.dataset?.waiting ? "[waiting]" : ""}${c.tagName === "IFRAME" ? `(${(c.getAttribute("src") ?? "").split("/")[2]?.split(".")[0]})` : ""}`).join(" "),
        focus: `${document.activeElement?.tagName?.toLowerCase()}${document.activeElement?.id ? `#${document.activeElement.id}` : ""}`,
    }));
    const pushes = [];
    const onRequest = (r) => {
        if (/push_transaction|\/common\/rootdomain|graphql|\/pql/.test(r.url()) && r.method() === "POST") pushes.push(`${Date.now()} POST ${new URL(r.url()).host.split(".")[0]}${new URL(r.url()).pathname}`);
    };
    let diag = async () => "";
    if (!(await area(f).isVisible().catch(() => false))) {
        const before = await atRest(b.page, join);
        for (const frame of b.page.frames()) await frame.evaluate(listen).catch(() => {});
        b.page.on("frameattached", (frame) => void frame.evaluate(listen).catch(() => {}));
        b.page.on("framenavigated", (frame) => void frame.evaluate(() => window.__d || 0).then((had) => (had ? 0 : frame.evaluate(listen))).catch(() => {}));
        b.context.on("request", onRequest);
        const [stageBefore, enabled, t0] = [await stage(), await join.isEnabled(), Date.now()];
        diag = async () => `DIAG stage before the press: ${JSON.stringify(stageBefore)}; button enabled ${enabled}; Forum frame: ${JSON.stringify(await forumFrame(b)?.evaluate(() => window.__d?.log).catch((e) => String(e).slice(0, 80)))}; Home (the last 14): ${JSON.stringify(await b.page.evaluate(() => window.__d?.log.filter((l) => !l.includes('"synced"')).slice(-14)).catch((e) => String(e).slice(0, 80)))}; ${b.atPress ?? "Home drew nothing over it at the press"}; presses heard in each frame: ${JSON.stringify(await Promise.all(b.page.frames().map(async (frame) => `${frame.url().split("/")[2]?.split(".")[0]}: ${JSON.stringify(await frame.evaluate(() => window.__d?.log.filter((l) => / (click|pointerdown) /.test(l))).catch(() => "gone"))}`)))}; requests: ${JSON.stringify(pushes.map((x) => x.replace(/^\d+/, (t) => `+${Number(t) - t0}`)))}; stage now: ${JSON.stringify(await stage().catch(() => null))}; console: ${JSON.stringify(b.said.slice(-6))}`;
        await press(b, join, "Forum, the topic's foot: Join community");
        const after = await join.boundingBox().catch(() => null);
        pressed = `; "Join community" was at y ${Math.round(before?.y ?? -1)} before the press and ${after ? `at y ${Math.round(after.y)}, saying "${words(await join.innerText().catch(() => ""))}"` : "gone"} right after`;
    }
    // (What Forum says meanwhile in its notes is kept, to say it if the reply's box does not come.)
    const notes = new Set();
    const noting = setInterval(() => void forumFrame(b)?.locator("[data-sonner-toast]").allInnerTexts().then((all) => all.forEach((t) => notes.add(words(t)))).catch(() => {}), 150);
    try {
        f = await inForum(b, 'textarea[aria-label="Your reply"]', async () => `${B}: no reply box after Join${pressed}; Forum's notes meanwhile: ${JSON.stringify([...notes])}; ${(await diag()).slice(0, 12000)}`, process.env.JOIN_ONLY ? 25000 : 90000);
        console.log(`     joined: ${(await diag()).slice(0, 2500)}`);
    } finally {
        clearInterval(noting);
        b.context.off("request", onRequest);
    }
    if (process.env.JOIN_ONLY) return "joined (JOIN_ONLY: the walk ends here)";
    await press(b, f.locator("#p1").getByRole("button", { name: "Reply", exact: true }), "Forum, post 1: Reply");
    await composer(f).filter({ hasText: "Replying to post 1" }).waitFor({ state: "visible", timeout: T });
    await press(b, area(f), "Forum, the reply's text");
    await b.page.keyboard.type("A plain answer to the first post.", { delay: 5 });
    await post(b, 2);
    const mark = words(await f.locator('#p2 [data-testid="reply-mark"]').innerText());
    check(mark === `@${A}`, `post 2's mark says "${mark}"`);
    check(words(await body(f, 2).innerText()) === "A plain answer to the first post.", `post 2 reads "${words(await body(f, 2).innerText())}"`);
    return `post 2 is marked "${mark}"`;
});

if (process.env.JOIN_ONLY) await finish();
// ------------------------------------------------------------------ 4-6: Quote
const CHOSEN = "bold words";
/** Where the chosen words are drawn in post 1, in the window (the frame's place in Home added). */
const chosenBox = async (f) => {
    const inFrame = await body(f, 1).evaluate((md) => {
        const strong = md.querySelector("strong");
        const range = document.createRange();
        range.selectNodeContents(strong);
        const r = range.getBoundingClientRect();
        return { x: r.left, y: r.top, width: r.width, height: r.height };
    });
    const frame = await (await f.frameElement()).boundingBox();
    return { x: frame.x + inFrame.x, y: frame.y + inFrame.y, width: inFrame.width, height: inFrame.height };
};
const DRAG = ENGINE === "chromium" && !NARROW;
await step(`4. ${B} selects "${CHOSEN}" in post 1 (${DRAG ? "the pointer dragged across the words" : "set through the page's Selection API to what a drag across the words leaves"}): "Quote" is by the selection, ${NARROW ? "under it" : "above it"}, and 44 high`, async () => {
    const f = forumFrame(b);
    await body(f, 1).locator("strong").scrollIntoViewIfNeeded();
    check(!(await f.locator('[data-testid="quote-button"]').isVisible().catch(() => false)), '"Quote" is drawn with nothing selected');
    if (DRAG) {
        const box = await chosenBox(f);
        await b.page.mouse.move(box.x + 1, box.y + box.height / 2);
        await b.page.mouse.down();
        await b.page.mouse.move(box.x + box.width / 2, box.y + box.height / 2, { steps: 6 });
        await b.page.mouse.move(box.x + box.width - 0.5, box.y + box.height / 2, { steps: 6 });
        check(!(await f.locator('[data-testid="quote-button"]').isVisible().catch(() => false)), '"Quote" is drawn while the pointer is still down (the selection is still being made)');
        await b.page.mouse.up();
    } else {
        await body(f, 1).evaluate((md) => {
            const text = md.querySelector("strong").firstChild;
            document.getSelection().setBaseAndExtent(text, 0, text, text.length);
        });
    }
    const selected = await until(b, "the words are not selected", async () => words(await f.evaluate(() => document.getSelection().toString())) === CHOSEN, async () => {}, 10000).catch(async () => check(false, `selected: "${await f.evaluate(() => document.getSelection().toString())}"`));
    void selected;
    const button = f.locator('[data-testid="quote-button"]');
    await button.waitFor({ state: "visible", timeout: 10000 });
    const [at, sel, vp] = [await atRest(b.page, button), await chosenBox(f), b.page.viewportSize()];
    await shot(b, "quote-button");
    check(words(await button.innerText()) === "Quote", `the button says "${words(await button.innerText())}"`);
    if (!inWindow(at, vp)) red(`NOT IN THE WINDOW: "Quote" at ${JSON.stringify(at)}`);
    if (at.height < 43.5 || at.width < 43.5) red(`SMALLER THAN 44x44: "Quote" is ${Math.round(at.width)}x${Math.round(at.height)}`);
    if (NARROW) check(at.y >= sel.y + sel.height - 1, `at a phone's size "Quote" is not under the selection (the button at y ${Math.round(at.y)}, the selection ends at ${Math.round(sel.y + sel.height)})`);
    else check(at.y + at.height <= sel.y + 1, `"Quote" is not above the selection (the button ends at y ${Math.round(at.y + at.height)}, the selection begins at ${Math.round(sel.y)})`);
    check(Math.abs(at.y - (NARROW ? sel.y + sel.height : sel.y - at.height)) < 40, `"Quote" is far from the selection: the button at y ${Math.round(at.y)}, the selection at ${Math.round(sel.y)}`);
    return `"Quote" ${Math.round(at.width)}x${Math.round(at.height)} at y ${Math.round(at.y)}; the selection at y ${Math.round(sel.y)} to ${Math.round(sel.y + sel.height)}`;
});

await step('5. "Quote": the reply\'s field holds the quote of post 1, is in the window, and the reply answers post 1', async () => {
    const f = forumFrame(b);
    await press(b, f.locator('[data-testid="quote-button"]'), "Forum, by the selection", { finger: true });
    const want = `> [@${A} said:](${postLink(1)})\n> ${CHOSEN}\n\n`;
    await until(b, async () => `the reply's field holds ${JSON.stringify(await area(f).inputValue())}, not ${JSON.stringify(want)}`, async () => (await area(f).inputValue()) === want, async () => {}, 10000);
    await f.locator('[data-testid="quote-button"]').waitFor({ state: "hidden", timeout: 10000 });
    const box = await atRest(b.page, area(f));
    if (!inWindow(box, b.page.viewportSize())) red(`after "Quote" the reply's field is not in the window: ${JSON.stringify(box)}`);
    check(await area(f).evaluate((el) => document.activeElement === el && el.selectionStart === el.value.length), "the reply's field does not have the caret after the quote");
    const says = words(await composer(f).innerText());
    check(says.includes(`Replying to post 1 by @${A}`), `the reply's box says "${says.slice(0, 120)}"`);
    await shot(b, "quoted-in-reply");
    return `the field holds ${JSON.stringify(want)}`;
});

await step(`6. the reply is posted: post 3 shows the quote as a block, "@${A} said:", linking post 1 in Home, with ${B}'s words under it`, async () => {
    const f = forumFrame(b);
    await b.page.keyboard.type("My answer, under the quote.", { delay: 5 });
    await post(b, 3);
    await body(f, 3).locator("blockquote.quote").waitFor({ state: "visible", timeout: T });
    await body(f, 3).scrollIntoViewIfNeeded();
    const drawn = await body(f, 3).evaluate((md) => {
        const quote = md.querySelector("blockquote.quote");
        const by = quote?.querySelector(".quote-by");
        const link = by?.querySelector("a");
        return {
            blocks: md.querySelectorAll("blockquote").length,
            by: (by?.textContent ?? "").replace(/\s+/g, " ").trim(),
            account: by?.querySelector("[data-account]")?.dataset.account ?? null,
            href: link?.getAttribute("href") ?? null,
            rel: link?.getAttribute("rel") ?? null,
            quoted: [...(quote?.children ?? [])].filter((e) => e !== by).map((e) => e.textContent.replace(/\s+/g, " ").trim()).join(" | "),
            after: [...md.children].filter((e) => e !== quote).map((e) => e.textContent.replace(/\s+/g, " ").trim()).join(" | "),
            linkBox: link ? (({ width, height }) => ({ width, height }))(link.getBoundingClientRect()) : null,
            marks: md.textContent.includes("](") || md.textContent.includes("> "),
        };
    });
    await shot(b, "quote-drawn");
    check(drawn.blocks === 1 && drawn.by === `@${A} said:` && drawn.account === A, `the quote is headed "${drawn.by}" (account ${drawn.account}); ${drawn.blocks} block(s)`);
    check(drawn.href === postLink(1), `the quote links ${drawn.href}, not ${postLink(1)}`);
    check(drawn.rel === "noopener noreferrer nofollow", `the quote's link has rel="${drawn.rel}"`);
    check(drawn.quoted === CHOSEN, `the quoted words are "${drawn.quoted}"`);
    check(drawn.after === "My answer, under the quote.", `under the quote: "${drawn.after}"`);
    check(!drawn.marks, "the quote's own marks are drawn as text");
    if (NARROW && drawn.linkBox.height < 43.5) red(`SMALLER THAN 44 HIGH at ${VIEW}: the quote's way back is ${Math.round(drawn.linkBox.width)}x${Math.round(drawn.linkBox.height)}`);
    const mark = words(await f.locator('#p3 [data-testid="reply-mark"]').innerText());
    check(mark === `@${A}`, `post 3's mark says "${mark}"`);
    const over = await f.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
    if (over > 0) red(`${VIEW}: Forum is wider than its window by ${over} px`);
    // The same post, as the first person reads it in their own browser.
    await a.page.goto(TOPIC());
    const fa = await inForum(a, "#p3 blockquote.quote", `${A} does not see the quote in post 3`);
    const theirs = words(await fa.locator("#p3 blockquote.quote .quote-by").innerText());
    check(theirs === `@${A} said:`, `${A} reads the quote as "${theirs}"`);
    return `"${drawn.by}" → ${drawn.href}; quoted "${drawn.quoted}"; then "${drawn.after}"; marked "${mark}"`;
});

await step("7. the quote's link goes to the quoted post, in the page", async () => {
    const f = forumFrame(b);
    const tabs = b.context.pages().length;
    await press(b, body(f, 3).locator("blockquote.quote .quote-by a"), "Forum, post 3: the quote's link");
    await until(b, async () => `after the quote's link: Forum at ${new URL(forumFrame(b)?.url() ?? "https://x/").pathname}, Home at ${new URL(b.page.url()).pathname}; ${b.context.pages().length} tab(s)`, async () => new URL(forumFrame(b)?.url() ?? "https://x/").pathname === `/c/${SLUG}/t/${TOPIC_ID}/1` && new URL(b.page.url()).pathname === `/@forum/c/${SLUG}/t/${TOPIC_ID}/1`, async () => {}, 20000);
    check(b.context.pages().length === tabs, `the link opened another tab (${b.context.pages().map((p) => p.url()).join(" , ")})`);
    const box = await atRest(b.page, forumFrame(b).locator("#p1"));
    check(box && box.y < b.page.viewportSize().height && box.y + box.height > 0, `post 1 is not in the window (${JSON.stringify(box)})`);
    return `Home at ${new URL(b.page.url()).pathname}; post 1 in the window`;
});

await step(`8. a quote typed by hand that says @${B} wrote post 1 is drawn with post 1's real author, @${A}`, async () => {
    const f = forumFrame(b);
    await area(f).scrollIntoViewIfNeeded();
    await area(f).fill(`> [@${B} said:](${postLink(1)})\n> words that were never in post 1\n\nSee?`);
    await post(b, 4);
    await body(f, 4).locator("blockquote.quote").waitFor({ state: "visible", timeout: T });
    await body(f, 4).scrollIntoViewIfNeeded();
    const by = await body(f, 4).locator(".quote-by").evaluate((el) => ({ says: el.textContent.replace(/\s+/g, " ").trim(), account: el.querySelector("[data-account]")?.dataset.account ?? null }));
    await shot(b, "forged-quote");
    check(by.says === `@${A} said:` && by.account === A, `the forged quote is headed "${by.says}" (account ${by.account})`);
    check(b.outside.length === 0, `asked outside the network's own hosts: ${b.outside.join(" ")}`);
    return `headed "${by.says}"`;
});

await finish();
