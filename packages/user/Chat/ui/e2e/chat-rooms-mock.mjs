// Walks PUBLIC ROOMS in Chat's page ON MADE-UP DATA (mock-dist/index.html, built by `yarn mock`), headless, as a
// person would. The rooms are the mock's own (src/mock/rooms-mock.ts): no node, no plugin and no format is behind
// them, and what this shows is the page's LOOK AND FLOW, nothing of how a room will work.
//
//   node e2e/chat-rooms-mock.mjs <chromium|webkit> [the page's file] [a folder for pictures | none] [persons: all | 1-4, with commas]
//
// ONE ENGINE A RUN: four persons, each in a browser of their own: 1280x900 light (a readable account name),
// 1280x900 dark (a hashed one), 390x844 dark (readable), 390x844 light (hashed). The page is loaded from file://
// (no server, no port); anything else it asks for, of anywhere, is a fault.
//
// WHAT IT SHOWS, each by what the page draws after it: the rooms in the list; Find rooms and a room opened from
// it; a room read before joining, Join, and the field to write in; a message sent, a reply, one's own deleted; a
// member's menu; who keeps the room, said beside their messages; the pinned message found; earlier messages in
// their three looks (arriving, none to be had now, the room's beginning), with the askings COUNTED (and none
// where it is the page that scrolled the thread, not the person); an owner who pins, unpins, removes and deletes,
// and the room's sheet with everything an owner changes; somebody who keeps order and is NOT offered what they may
// not do; leaving; a room where only its keepers write; a room the person was removed from; somebody the owner
// made an administrator, who is offered what their rights hold and NOT the administrators, nor to remove another
// keeper; a new room and its sheet; and the list's search.
// WHAT OTHERS DO (earlier messages arrive, or none can be had) is said to the made-up rooms from here
// (`window.chatMock.rooms`, with `net=manual`: nothing arrives by itself): the person presses nothing for it.
// WHAT THE PAGE SAID TO THE ROOMS is counted there (`said`), and the walk checks the counts.
//
// THE RULES OF A PRESS are the walks' library's (packages/system/MultiAuth/ui/e2e/press.mjs): a thing is pressed
// where it is drawn, in the window, at rest, with nothing over it; a press that is not is a RED, and a RED fails the
// walk. What is further down a screen is scrolled to first, with the wheel, as a person does.
// A check that fails is counted and the walk GOES ON; each check starts with its mark ([A1]…), which is how the
// record of planted faults names it.
// PLAYWRIGHT_CORE: a folder that holds node_modules/playwright-core (nothing is installed or downloaded).
//
// WHAT THIS CANNOT SHOW: anything of a real room (who holds earlier messages, how they come, what a node or a
// plugin does); the device's clipboard (stood in for here: the walk reads what the page handed it); a picture
// being chosen (a file dialog); a real finger; real Safari (Playwright's WebKit is not Safari).
import { existsSync, mkdirSync } from "node:fs";
import { createRequire } from "node:module";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

import { atRest, inView, press, reds, words } from "../../../../system/MultiAuth/ui/e2e/press.mjs";
import { hashedName, kindOf, numberText, readableName } from "../../../Tokens/ui/e2e/names.mjs";

const here = path.dirname(fileURLToPath(import.meta.url));
const [engine, file = path.join(here, "..", "mock-dist", "index.html"), shotsArg = "none", only = "all"] = process.argv.slice(2);
if (engine !== "chromium" && engine !== "webkit") {
    console.error("usage: node e2e/chat-rooms-mock.mjs <chromium|webkit> [the page's file] [a folder for pictures | none] [persons: all | 1-4, with commas]");
    process.exit(2);
}
if (!existsSync(file)) {
    console.error(`no ${file}: run  yarn mock  first`);
    process.exit(2);
}
const shots = shotsArg === "none" ? null : path.resolve(shotsArg);
if (shots) mkdirSync(shots, { recursive: true });
const pw = createRequire(process.env.PLAYWRIGHT_CORE ? path.join(process.env.PLAYWRIGHT_CORE, "/") : path.join(process.cwd(), "/"))("playwright-core");
const address = pathToFileURL(path.resolve(file)).href;
/** How long a thing the page is to draw is waited for. */
const T = 8000;

let bad = 0;
let where = "";
const check = (ok, what) => {
    if (!ok) bad++;
    console.log(`${ok ? "ok  " : "FAIL"} ${where}: ${what}`);
    return ok;
};
const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);
const exactly = (text) => new RegExp(`^${text.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}$`);

// ---- the sample, as the walk expects it: written here on its own (src/mock/rooms-mock.ts makes it) ----
const LIST = ["World Travel", "Bob Marsh", "Sourdough Circle", "Balcony Growers", "Garden club", "City News", "Carol", "Night Owls"];
const PUBLIC = ["balcony", "chess", "citynews", "nightowls", "slowreaders", "sourdough", "streetphoto", "travel"];
const QUENTIN = "And play long games. Blitz teaches habits, not chess.";
const FERRY = "Has anyone taken the ferry from Split to Ancona?";
const RULES = "Read first: visa rules change often. Say where you are from and where you are going when you ask.";
const SELLING = "Selling seeds, best prices, write me!";
const WATCHES = "CHEAP WATCHES!!! Write me for the list.";
/** Somebody in the sample whose account name is hashed and who goes by no name: drawn by the account's number. */
const NAMELESS = numberText("bartholomew-north-77");

const LOG = '[data-testid="room-log"]';
const MAIN = '[data-testid="pane-main"]';
const SIDE = '[data-testid="pane-list"]';
const roomRow = (handle) => `[data-testid="room-row"][data-room="${handle}"]`;

const walk = async (browser, size, scheme, name, kind) => {
    const narrow = size.width <= 700;
    const p = { tag: `${engine} ${size.width}x${size.height} ${scheme} ${kind}`, presses: 0 };
    where = p.tag;
    const redsBefore = reds.length;
    const context = await browser.newContext({ viewport: size, colorScheme: "light", deviceScaleFactor: 2 });
    // THE DEVICE'S CLIPBOARD, stood in for: what the page hands it is kept where the walk reads it.
    await context.addInitScript(() => {
        window.copied = [];
        Object.defineProperty(navigator, "clipboard", { configurable: true, value: { writeText: async (text) => void window.copied.push(text) } });
    });
    const page = await context.newPage();
    page.setDefaultTimeout(T);
    const own = `${address}?as=${name}&scheme=${scheme}&net=manual`;
    const errors = [];
    let prompts = 0;
    page.on("pageerror", (error) => errors.push(String(error)));
    page.on("console", (message) => message.type() === "error" && errors.push(message.text()));
    // (The page is one file: anything else asked for, of anywhere, is a fault.)
    page.on("request", (request) => {
        if (request.url().split("#")[0] !== own && !request.url().startsWith("data:")) errors.push(`a request went out: ${request.url()}`);
    });
    page.on("dialog", (dialog) => (prompts++, void dialog.dismiss().catch(() => {})));

    const frames = (n = 2) => page.evaluate((n) => new Promise((done) => { const next = (left) => (left ? requestAnimationFrame(() => next(left - 1)) : done()); next(n); }), n); // prettier-ignore
    /** Waited for by what the page shows; said as a check. */
    const until = async (what, fn, arg) => {
        try {
            await page.waitForFunction(fn, arg, { timeout: T });
            return check(true, what);
        } catch {
            return check(false, what);
        }
    };
    /** Waited for, and no check: a step of the way (one that does not come ends this person's walk). */
    const come = (what, fn, arg) =>
        page.waitForFunction(fn, arg, { timeout: T }).catch(() => {
            throw new Error(`${what}: not drawn`);
        });
    /** A thing that is only looked at: drawn, with a size, in the window (the library's `inView`). */
    const seen = async (loc, what) => {
        try {
            await inView(page, typeof loc === "string" ? page.locator(loc).first() : loc, what);
            return check(true, `${what}: in the window`);
        } catch (error) {
            return check(false, String(error?.message ?? error));
        }
    };
    const inWindow = async (loc) => {
        const box = await loc.boundingBox().catch(() => null);
        return !!box && box.y >= 0 && box.y + box.height <= size.height + 0.5 && box.x >= 0 && box.x + box.width <= size.width + 0.5;
    };
    const one = (target) => (typeof target === "string" ? page.locator(target).first() : target);
    /** THE PERSON SCROLLS (the wheel, over `pane`) until a thing is in the window, clear of the pane's edges. */
    const reach = async (target, what, pane = MAIN, head = 0) => {
        const loc = one(target);
        await loc.waitFor({ state: "attached", timeout: T }).catch((error) => {
            throw new Error(`${what} is not drawn once: it cannot be scrolled to (${String(error?.message ?? error).split("\n")[0]})`);
        });
        const area = await page.locator(pane).first().boundingBox();
        await page.mouse.move(area.x + area.width / 2, area.y + area.height / 2);
        const top = area.y + head - 0.5;
        const bottom = Math.min(size.height, area.y + area.height) + 0.5;
        for (let i = 0; i < 160; i++) {
            const box = await loc.boundingBox();
            if (!box) throw new Error(`${what} is not drawn: it cannot be scrolled to`);
            if (box.y >= top && box.y + box.height <= bottom) return;
            await page.mouse.wheel(0, box.y < top ? -Math.min(400, top - box.y + 30) : Math.min(400, box.y + box.height - bottom + 30));
            await frames();
        }
        throw new Error(`${what} could not be scrolled into the window`);
    };
    /** A press by the library's rules, on a thing that is drawn (one that is not within `T` ends this person's walk). */
    const pressOn = async (target, what) => {
        const loc = one(target);
        await loc.waitFor({ state: "visible", timeout: T }).catch(() => {
            throw new Error(`${what} is not drawn: it cannot be pressed`);
        });
        return press(p, page, page, loc, what);
    };
    /** Scrolled to in its pane, then pressed. */
    const pressAt = async (target, what, pane = MAIN) => {
        await reach(target, what, pane);
        return pressOn(target, what);
    };
    const typeIn = async (target, text, what) => {
        await pressOn(target, what);
        await page.keyboard.type(text, { delay: 10 });
    };
    /** Words of how a room works underneath, which no screen of a room says. */
    const plumbing = [];
    /** A screen as it stands: looked over for such words, and kept as a picture where pictures are kept. */
    const picture = async (shot) => {
        const found = await page.evaluate(() => document.body.innerText.match(/\b(peers?|webrtc|swarm|chain|sealed|node)\b/gi) ?? []);
        if (found.length) plumbing.push(`${shot}: ${found.join(", ")}`);
        if (shots) await page.screenshot({ path: path.join(shots, `${engine}-${size.width}-${scheme}-${shot}.png`) });
    };
    /** What others do in a room, and what the page said to the rooms: the made-up rooms' own (src/mock/rooms-mock.ts `outside`). */
    const rooms = (what, ...args) => page.evaluate(([what, args]) => window.chatMock.rooms[what](...args), [what, args]);
    const said = (intent) => rooms("said", intent);
    const drawn = (selector) => page.evaluate((selector) => !!document.querySelector(selector)?.getClientRects().length, selector);
    const textOf = async (selector) => words(await page.locator(selector).first().innerText().catch(() => ""));
    /** How many buttons in the pane say "this is what to do here". */
    const primaries = () => page.evaluate((main) => [...document.querySelectorAll(`${main} .btn.primary`)].filter((b) => b.getClientRects().length).length, MAIN);
    /** The rows of the list, conversations and rooms, in their order. */
    const listed = () =>
        page.evaluate(() =>
            [...document.querySelectorAll('[data-testid="conv-row"], [data-testid="room-row"]')].map((row) => ({
                room: row.dataset.room ?? "",
                title: (row.querySelector(".title-words") ?? row.querySelector(".row-title")).textContent.trim(),
                last: row.querySelector(".row-last")?.textContent.trim() ?? "",
                unread: row.querySelector('[data-testid="unread"]')?.textContent ?? "",
                glyph: row.querySelector('[data-testid="room-glyph"]')?.getAttribute("aria-label") ?? "",
                muted: !!row.querySelector(".muted-mark"),
            })),
        );
    // ---- a room's thread ----
    const message = (text) => page.locator('[data-testid="room-message"]').filter({ has: page.locator(".text", { hasText: exactly(text) }) });
    /** One message as it is drawn; null: it is not. */
    const line = (text) =>
        page.evaluate((text) => {
            const li = [...document.querySelectorAll('[data-testid="room-message"]')].find((li) => li.querySelector(".text")?.textContent === text);
            if (!li) return null;
            const log = document.querySelector('[data-testid="room-log"]').getBoundingClientRect();
            const at = li.querySelector(".bubble").getBoundingClientRect();
            return {
                from: li.querySelector('[data-testid="room-from"] .writer')?.textContent ?? "",
                account: li.querySelector('[data-testid="room-from"] [data-account]')?.dataset.account ?? "",
                tag: li.querySelector('[data-testid="tag"]')?.textContent ?? "",
                quote: li.querySelector('[data-testid="reply-quote"]')?.textContent.replace(/\s+/g, " ").trim() ?? "",
                right: log.right - at.right < at.left - log.left,
            };
        }, text);
    const lastLine = () => page.evaluate(() => [...document.querySelectorAll('[data-testid="room-message"] .text')].at(-1)?.textContent ?? "");
    const lines = () => page.locator('[data-testid="room-message"]').count();
    const notes = () => page.evaluate(() => [...document.querySelectorAll('[data-testid="room-note"]')].map((note) => note.textContent.replace(/\s+/g, " ").replace(/ \d\d:\d\d$/, "").trim()));
    /** The menu of one message, opened: what it offers, in its order. */
    const menuOf = async (text, what) => {
        await reach(message(text), what, LOG);
        await pressOn(message(text).locator('[data-testid="message-more"]'), `"…" on ${what}`);
        await come(`the menu on ${what}`, () => !!document.querySelector('[data-testid="message-menu"]')?.getClientRects().length);
        return page.evaluate(() => [...document.querySelectorAll('[data-testid="message-menu"] [role="menuitem"]')].map((item) => item.textContent.trim()));
    };
    const menuShut = async (text, what) => {
        await pressOn(message(text).locator('[data-testid="message-more"]'), `"…" on ${what}, again`);
        await come("the menu is shut", () => !document.querySelector('[data-testid="message-menu"]'));
    };
    const pick = (id) => pressOn(`[data-testid="message-menu"] [data-testid="${id}"]`, `the menu's "${id.replace("menu-", "")}"`);
    // ---- the ways between screens ----
    /** To the list, from wherever a room or its sheet is open (a phone: by the ways back; a wide frame has the list beside). */
    const toList = async () => {
        if (!narrow || (await drawn(SIDE))) return;
        if (await drawn('[data-testid="room-info"]')) {
            await pressAt('[data-testid="sheet-back"]', "the way back from the sheet");
            await come("the room", () => !!document.querySelector('[data-testid="room"]'));
        }
        if (await drawn('[data-testid="back"]')) await pressOn('[data-testid="back"]', "the way back to the list");
        else await pressOn('[data-testid="tabs"] a >> nth=0', `"Chats" in the bar`);
        await come("the list", () => !!document.querySelector('[data-testid="pane-list"]'));
    };
    const open = async (handle, what) => {
        await toList();
        await pressAt(roomRow(handle), `${what}'s row`, SIDE);
        await come(`the room ${handle}`, (handle) => !!document.querySelector(`[data-testid="room"][data-room="${handle}"][data-standing]`) && document.querySelectorAll('[data-testid="room-message"]').length > 0, handle);
    };
    const toSheet = async (handle) => {
        await pressOn('[data-testid="room-head"]', "the room's head");
        await come("the room's sheet", (handle) => !!document.querySelector(`[data-testid="room-info"][data-room="${handle}"] [data-testid="room-info-title"]`), handle);
    };
    const fromSheet = async (handle) => {
        await pressAt('[data-testid="sheet-back"]', "the way back to the room");
        await come(`the room ${handle}`, (handle) => !!document.querySelector(`[data-testid="room"][data-room="${handle}"][data-standing]`), handle);
    };
    const switched = (selector) => page.locator(selector).first().getAttribute("aria-checked");
    const marksOf = (selector) => page.evaluate((selector) => [...(document.querySelector(selector)?.querySelectorAll('[data-testid="member-mark"]') ?? [])].map((mark) => mark.textContent), selector);

    try {
        await page.goto(own);

        // ---- A. THE LIST
        await until("[A1] the list is drawn with the five rooms the person is in or was removed from among the three conversations", () => document.querySelectorAll('[data-testid="room-row"]').length === 5 && document.querySelectorAll('[data-testid="conv-row"]').length === 3);
        let list = await listed();
        check(same(list.map((r) => r.title), LIST), `[A2] rooms and conversations in one list, the latest first: ${list.map((r) => r.title).join(", ")}`);
        const travelRow = list.find((r) => r.room === "travel");
        check(travelRow?.last === "Tomas Rossi: Welcome to everyone who joined this week." && travelRow?.unread === "3", `[A3] a room's row says its newest message with who wrote it, and what is not read: "${travelRow?.last}" (${travelRow?.unread})`);
        check(same(list.filter((r) => r.room).map((r) => r.glyph), ["Public room", "Public room", "Public room", "Announcement room", "Public room"]), `[A4] a room's picture carries the glyph of a public room, and of a room where only its keepers write another: ${list.map((r) => r.glyph || "-").join(", ")}`);
        const news = list.find((r) => r.room === "citynews");
        check(news?.muted === true && list.filter((r) => r.muted).length === 1, "[A5] the muted room, and no other row, carries the muted mark");
        check(list.find((r) => r.room === "nightowls")?.last === "You were removed", `[A6] the room the person was removed from says so in its row: "${list.find((r) => r.room === "nightowls")?.last}"`);
        const light = await page.evaluate(() => {
            let at = document.querySelector('[data-testid="pane-list"]');
            while (at && ["rgba(0, 0, 0, 0)", "transparent"].includes(getComputedStyle(at).backgroundColor)) at = at.parentElement;
            const canvas = document.createElement("canvas");
            canvas.width = canvas.height = 1;
            const ink = canvas.getContext("2d");
            ink.fillStyle = at ? getComputedStyle(at).backgroundColor : "#fff";
            ink.fillRect(0, 0, 1, 1);
            const [r, g, b] = ink.getImageData(0, 0, 1, 1).data;
            return (r + g + b) / 3;
        });
        check(scheme === "dark" ? light < 90 : light > 165, `[A7] the page is ${scheme}: its ground's brightness is ${Math.round(light)} of 255`);
        if (!narrow) check((await textOf('[data-testid="nothing"]')) === "Choose a conversation, or start a new one.", `[A8] beside a list that has public rooms, the empty pane says nothing of how messages are kept: "${await textOf('[data-testid="nothing"]')}"`);
        await picture("1-list");

        // ---- B. FIND ROOMS
        await pressOn('[data-testid="nav-rooms"]', "Find rooms");
        await until("[B1] Find rooms lists the public rooms there are, joined or not", (want) => JSON.stringify([...document.querySelectorAll('[data-testid="find-rooms"] [data-testid="found-room"]')].map((r) => r.dataset.room).sort()) === JSON.stringify(want), PUBLIC);
        const chess = await page.evaluate(() => {
            const row = document.querySelector('[data-testid="found-room"][data-room="chess"]');
            return row && [row.querySelector(".person-name").textContent, row.querySelector(".handle").textContent, row.querySelector(".room-about").textContent, row.querySelector('[data-testid="found-counts"]').textContent, !!row.querySelector('[data-testid="room-face"]')];
        });
        check(same(chess, ["Chess Beginners", "@chess", "Openings, puzzles and friendly games. No engines in the answers.", "3,310 members, 58 here now", true]), `[B2] a room found says its picture, name, handle, what it is for, how many are in it and how many are here now: ${JSON.stringify(chess)}`);
        if (narrow) check((await drawn('[data-testid="sheet-back"]')) && !(await drawn(SIDE)), "[B3] a phone: Find rooms alone, with its way back");
        await picture("2-find");
        await typeIn('[data-testid="rooms-search"]', "chess", "the search of rooms");
        await until("[B4] typed in the search: the one room it finds", () => { const rows = document.querySelectorAll('[data-testid="find-rooms"] [data-testid="found-room"]'); return rows.length === 1 && rows[0].dataset.room === "chess"; }); // prettier-ignore
        await pressOn('[data-testid="found-room"][data-room="chess"]', "the room found");

        // ---- C. A ROOM, NOT JOINED
        await until("[C1] the room is opened without joining: its messages can be read", (last) => document.querySelector('[data-testid="room"][data-room="chess"]')?.dataset.standing === "out" && [...document.querySelectorAll('[data-testid="room-message"] .text')].at(-1)?.textContent === last, QUENTIN);
        await seen('[data-testid="room-join"]', `[C0] "Join", where the field to write in would be`);
        check((await primaries()) === 1 && (await textOf(`${MAIN} .btn.primary`)) === "Join", `[C2] one thing here says it is what to do: "Join"`);
        check(!(await drawn('[data-testid="room-composer"]')), "[C3] there is no field to write in before joining");
        check((await textOf('[data-testid="room-title"]')) === "Chess Beginners" && (await textOf('[data-testid="room-counts"]')) === "3,310 members, 58 here now", `[C4] the room's head says its name, how many are in it and how many are here now: "${await textOf('[data-testid="room-counts"]')}"`);
        check((await textOf('[data-testid="pin-text"]')) === "New here? Say your rating, or say that you have none. Both are welcome.", "[C5] the pinned message is said under the head");
        check((await line(QUENTIN))?.from === "Quentin O.", `[C6] a message says who wrote it, by the name they go by: "${(await line(QUENTIN))?.from}"`);
        check(same(await menuOf(QUENTIN, "somebody's message"), ["Copy"]), "[C7] before joining, a message's menu offers Copy and nothing else");
        await menuShut(QUENTIN, "somebody's message");
        if (narrow) check(!(await drawn(SIDE)) && !(await drawn('[data-testid="tabs"]')) && (await drawn('[data-testid="back"]')), "[C8] a phone: the room alone, without the list and the bar, with its way back");
        await picture("3-not-joined");

        // ---- D. JOIN
        await pressOn('[data-testid="room-join"]', `"Join"`);
        await until("[D1] joined: the field to write in is where Join was, and the head counts one more in the room and here", () => document.querySelector('[data-testid="room"]')?.dataset.standing === "in" && !document.querySelector('[data-testid="room-join"]') && !!document.querySelector('[data-testid="room-text"]') && document.querySelector('[data-testid="room-counts"]').textContent === "3,311 members, 59 here now");
        await seen('[data-testid="room-text"]', "[D2] the field to write in");
        if (!narrow) {
            list = await listed();
            check(list[1]?.room === "chess", `[D4] the room is in the list now, where its newest message puts it: ${list.map((r) => r.title).join(", ")}`);
        }

        // ---- E. A MESSAGE SENT, A REPLY, ONE'S OWN DELETED
        await typeIn('[data-testid="room-text"]', "Hello from the walk.", "the field to write in");
        await pressOn('[data-testid="room-send"]', "Send");
        await until("[E1] sent: it is the thread's last message, there once, and the field is empty again", () => {
            const texts = [...document.querySelectorAll('[data-testid="room-message"] .text')].map((t) => t.textContent);
            return texts.at(-1) === "Hello from the walk." && texts.filter((t) => t === "Hello from the walk.").length === 1 && document.querySelector('[data-testid="room-text"]').value === "";
        });
        check((await line("Hello from the walk."))?.right === true && (await line(QUENTIN))?.right === false, "[E2] the person's own message is drawn on the right, another's on the left");
        check(same(await menuOf(QUENTIN, "somebody's message"), ["Reply", "Copy"]), "[E4] a member's menu on somebody's message: Reply and Copy, nothing else");
        await pick("menu-reply");
        await until("[E5] Reply: what is answered is said above the field, with who wrote it", (text) => document.querySelector('[data-testid="reply-bar"] .reply-text')?.textContent.replace(/\s+/g, " ").trim() === `Quentin O. ${text}`, QUENTIN);
        await typeIn('[data-testid="room-text"]', "Agreed.", "the field to write in");
        await pressOn('[data-testid="room-send"]', "Send");
        await until("[E6] the reply is the last message, there once, and nothing is being answered any more", () => {
            const texts = [...document.querySelectorAll('[data-testid="room-message"] .text')].map((t) => t.textContent);
            return texts.at(-1) === "Agreed." && texts.filter((t) => t === "Agreed.").length === 1 && !document.querySelector('[data-testid="reply-bar"]');
        });
        check((await line("Agreed."))?.quote === `Quentin O. ${QUENTIN}`, `[E7] it carries what it answers, with who wrote that: "${(await line("Agreed."))?.quote}"`);
        check(same(await menuOf("Hello from the walk.", "the person's own message"), ["Reply", "Copy", "Delete"]), "[E8] the menu on one's own message offers Delete too, and nothing a keeper has");
        await pick("menu-delete");
        check((await drawn('[data-testid="menu-delete-sure"]')) && (await textOf('[data-testid="menu-delete-sure"]')) === "Delete for everyone" && !!(await line("Hello from the walk.")) && (await said("erase")) === 0, "[E9] one press deletes nothing: it asks once more, in the same place");
        await pick("menu-delete-sure");
        await until("[E10] pressed again: the message is gone", () => ![...document.querySelectorAll('[data-testid="room-message"] .text')].some((t) => t.textContent === "Hello from the walk."));
        await picture("4-joined");

        // ---- F. A MEMBER IN A LARGE ROOM
        await open("travel", "World Travel");
        check((await textOf('[data-testid="room-counts"]')) === "12,480 members, 312 here now", `[F1] a large room's counts are written as numbers are: "${await textOf('[data-testid="room-counts"]')}"`);
        const tags = [];
        for (const text of [RULES, "Welcome to everyone who joined this week.", "Hotel links go in the Friday thread, please.", "Lisbon in February: too rainy?"]) tags.push((await line(text))?.tag);
        check(same(tags, ["owner", "admin", "moderator", ""]), `[F2] beside a keeper's name is what they are in the room, and beside a member's nothing: ${tags.map((t) => t || "-").join(", ")}`);
        const far = await line("Went last year. A few wet days, empty trams, cheap rooms.");
        check(far?.from === "" && far?.account === NAMELESS, `[F3] somebody who goes by no name is said by their account, as its number reads: ${far?.account}`);
        check((await line("Photos from the Dolomites are in the album now."))?.from === "Alexandra", "[F4] and somebody whose account name is hashed, by the name they go by");
        check((await line("Twice. Overnight, and the cabins sell out in summer."))?.quote === `You ${FERRY}`, `[F5] a reply to the person's own message says "You": "${(await line("Twice. Overnight, and the cabins sell out in summer."))?.quote}"`);
        check(same(await menuOf("Welcome to everyone who joined this week.", "an administrator's message"), ["Reply", "Copy"]), "[F6] a member is offered nothing a keeper has, on a keeper's message either");
        await menuShut("Welcome to everyone who joined this week.", "an administrator's message");
        await menuOf(FERRY, "the person's own message");
        await pick("menu-delete");
        await pick("menu-delete-sure");
        await until("[F7] a reply to a message that was deleted says that it was", () => [...document.querySelectorAll('[data-testid="room-message"]')].find((li) => li.querySelector(".text").textContent === "Twice. Overnight, and the cabins sell out in summer.")?.querySelector('[data-testid="reply-quote"]')?.textContent.trim() === "Deleted message");
        // (Where the pinned message were in the window already, the press would show nothing: this person's walk ends.)
        if (await inWindow(message(RULES))) throw new Error("the pinned message is in the window before its bar is pressed");
        await pressOn('[data-testid="pin-bar"]', "the pinned message's bar");
        const pinnedIn = await page
            .waitForFunction(
                (text) => {
                    const at = [...document.querySelectorAll('[data-testid="room-message"]')].find((li) => li.querySelector(".text")?.textContent === text)?.getBoundingClientRect();
                    return !!at && at.top >= 0 && at.bottom <= window.innerHeight;
                },
                RULES,
                { timeout: T },
            )
            .then(
                () => true,
                () => false,
            );
        check(pinnedIn, `[F8] pressing the pinned bar goes to the message: it was not in the window before, and is ${pinnedIn ? "" : "not "}after`);
        await picture("5-room");

        // ---- G. EARLIER MESSAGES: ARRIVING
        const asked0 = await said("earlier");
        check(asked0 === 0, `[G1] nothing asked for earlier messages while the person only read (${asked0})`);
        let held = await lines();
        await reach('[data-testid="earlier-top"]', "the top of the thread", LOG);
        await until("[G2] scrolled up to the first message held: earlier ones are asked for, and a quiet mark at the top says they are coming", () => document.querySelector('[data-testid="earlier-top"]')?.dataset.earlier === "arriving" && !!document.querySelector('[data-testid="earlier-arriving"]')?.getClientRects().length);
        check((await said("earlier")) === 1, `[G4] asked once (${await said("earlier")})`);
        // (Those asked have none to give and say so: the thread is as it was, with the same first message.)
        await rooms("earlierArrive", "travel", 0, true);
        await come("the way to ask", () => !!document.querySelector('[data-testid="earlier-ask"]'));
        for (let i = 0; i < 4; i++) {
            await page.mouse.wheel(0, 300);
            await frames();
            await page.mouse.wheel(0, -500);
            await frames();
        }
        check((await said("earlier")) === 1, `[G5] scrolling on at the same first message asks nothing again (${await said("earlier")})`);
        await pressOn('[data-testid="earlier-ask"]', `"Earlier messages"`);
        check((await said("earlier")) === 2, `[G6] the person's press asks, once (${await said("earlier")})`);
        await come("the mark that they are coming", () => !!document.querySelector('[data-testid="earlier-arriving"]'));
        const place = () =>
            page.evaluate(() => {
                const log = document.querySelector('[data-testid="room-log"]').getBoundingClientRect();
                const first = [...document.querySelectorAll('[data-testid="room-message"]')].find((li) => li.getBoundingClientRect().top >= log.top);
                return { id: first.dataset.mid, y: first.getBoundingClientRect().top };
            });
        const before = await place();
        await rooms("earlierArrive", "travel", 12);
        await until("[G7] twelve earlier messages arrive: they are drawn above the ones held, and more are still coming", (n) => document.querySelectorAll('[data-testid="room-message"]').length === n && document.querySelector('[data-testid="earlier-top"]').dataset.earlier === "arriving", held + 12);
        const after = await page.evaluate((id) => document.querySelector(`[data-testid="room-message"][data-mid="${id}"]`)?.getBoundingClientRect().top ?? null, before.id);
        check(after !== null && Math.abs(after - before.y) <= 2, `[G8] what was being read stays where it was: its top was at ${Math.round(before.y)}, and is at ${after === null ? "nowhere" : Math.round(after)}`);
        await picture("6-arriving");
        await rooms("earlierArrive", "travel", 12, true);
        held += 24;
        await come("the earlier messages", (n) => document.querySelectorAll('[data-testid="room-message"]').length === n, held);

        // ---- G. EARLIER MESSAGES: NONE TO BE HAD NOW
        await reach('[data-testid="earlier-top"]', "the top of the thread", LOG);
        await until("[G9] scrolled up to the new first message: earlier ones are asked for again", () => document.querySelector('[data-testid="earlier-top"]')?.dataset.earlier === "arriving");
        check((await said("earlier")) === 3, `[G9b] once (${await said("earlier")})`);
        await rooms("unreachable", "travel");
        await until("[G10] none can be had now: a small mark at the top says from when the messages held are, with one control to ask again", () => document.querySelector('[data-testid="earlier-top"]')?.dataset.earlier === "none" && /^Since \d{1,2} [A-Z][a-z]+ \d{4}$/.test(document.querySelector('[data-testid="held-from"]')?.textContent ?? "") && !!document.querySelector('[data-testid="earlier-again"]'));
        await seen('[data-testid="earlier-none"]', "[G11] the mark");
        check((await lines()) === held, "[G12] the messages held are as they were");
        await frames(30);
        check((await said("earlier")) === 3 && (await drawn('[data-testid="earlier-none"]')), `[G12b] and nothing asks again by itself (${await said("earlier")})`);
        await picture("7-none");

        // ---- H. THE OWNER: PIN, UNPIN, REMOVE, DELETE
        await open("balcony", "Balcony Growers");
        check(same(await menuOf(SELLING, "a member's message"), ["Reply", "Copy", "Pin", "Delete", "Remove from room"]), "[H1] the owner's menu on a member's message: Reply, Copy, Pin, Delete, Remove from room");
        await pick("menu-pin");
        await until("[H2] Pin: the bar under the head says this message now, and the thread says who pinned", (text) => document.querySelector('[data-testid="pin-text"]')?.textContent === text && [...document.querySelectorAll('[data-testid="room-note"]')].at(-1)?.textContent.replace(/\s+/g, " ").startsWith("You pinned a message"), SELLING);
        check(same(await menuOf(SELLING, "the pinned message"), ["Reply", "Copy", "Unpin", "Delete", "Remove from room"]), "[H4] the pinned message's menu offers Unpin where Pin was");
        await pick("menu-pin");
        await until("[H5] Unpin: no bar under the head", () => !document.querySelector('[data-testid="pin-bar"]'));
        await menuOf(SELLING, "a member's message");
        await pick("menu-remove");
        check((await textOf('[data-testid="menu-remove-sure"]')) === "Remove Maria Chen" && (await said("remove")) === 0, `[H7] one press removes nobody: it asks once more, and says whom: "${await textOf('[data-testid="menu-remove-sure"]')}"`);
        await pick("menu-remove-sure");
        await until("[H8] removed: the thread says so, and the head counts one fewer in the room and here", () => [...document.querySelectorAll('[data-testid="room-note"]')].at(-1)?.textContent.replace(/\s+/g, " ").startsWith("You removed Maria Chen") && document.querySelector('[data-testid="room-counts"]').textContent === "1,203 members, 36 here now");
        await menuOf(SELLING, "the removed person's message");
        await pick("menu-delete");
        await pick("menu-delete-sure");
        await until("[H10] an owner deletes somebody else's message: it is gone", (text) => ![...document.querySelectorAll('[data-testid="room-message"] .text')].some((t) => t.textContent === text), SELLING);
        check(same(await menuOf("Soap water in the evening, rinse in the morning.", "an administrator's message"), ["Reply", "Copy", "Pin", "Delete", "Remove from room"]), "[H11] the owner may remove an administrator too");
        await menuShut("Soap water in the evening, rinse in the morning.", "an administrator's message");
        await picture("8-owner");

        // ---- I. THE ROOM'S SHEET, AS ITS OWNER
        await toSheet("balcony");
        const top = await page.evaluate(() => ["room-info-title", "handle-copy", "room-info-about", "room-info-counts"].map((id) => document.querySelector(`[data-testid="${id}"]`)?.textContent.trim() ?? ""));
        check(same(top, ["Balcony Growers", "@balcony", "Tomatoes on the fourth floor and other small harvests.", "1,203 members, 36 here now"]), `[I1] the sheet says the room's name, handle, what it is for and how many are in it: ${JSON.stringify(top)}`);
        if (narrow) check(!(await drawn(SIDE)) && !(await drawn('[data-testid="tabs"]')) && (await drawn('[data-testid="sheet-back"]')), "[I2] a phone: the sheet alone, with its way back");
        await pressOn('[data-testid="handle-copy"]', "the handle");
        await until("[I3] the handle is the control that copies the room's address: the device's clipboard has it, and the control says so", () => window.copied.length === 1 && window.copied[0].endsWith("#/r/balcony") && !!document.querySelector('[data-testid="handle-copied"]'));
        await pressOn('[data-testid="room-mute"]', "the Mute switch");
        await until("[I4] Mute: the switch is on", () => document.querySelector('[data-testid="room-mute"]').getAttribute("aria-checked") === "true");
        if (!narrow) check((await listed()).find((r) => r.room === "balcony")?.muted === true, "[I6] and the room's row in the list carries the muted mark");
        await pressOn('[data-testid="room-posting"]', `"Send messages" under "Members can"`);
        await until("[I7] members no longer send messages: the switch is off, and the room's picture carries the glyph of a room where only its keepers write", () => document.querySelector('[data-testid="room-posting"]').getAttribute("aria-checked") === "false" && document.querySelector('[data-testid="room-info"] [data-testid="room-glyph"]').getAttribute("aria-label") === "Announcement room");
        const admins = await page.evaluate(() => [...document.querySelectorAll('[data-testid="room-admin"]')].map((row) => [row.dataset.member, [...row.querySelectorAll('[data-testid="member-mark"]')].map((m) => m.textContent).join("+"), !!row.querySelector('[data-testid="admin-open"]')]));
        check(admins.length === 3 && same(admins.map((a) => a.slice(1)), [["You+owner", false], ["admin", true], ["moderator", true]]) && same(admins.slice(1).map((a) => a[0]), ["greta40", "samir41"]), `[I9] the administrators: the owner first, who cannot be changed, then each with what they are: ${JSON.stringify(admins)}`);
        const samir = '[data-testid="admin-rights"][data-member="samir41"]';
        await pressAt('[data-testid="room-admin"][data-member="samir41"] [data-testid="admin-open"]', "the moderator's row");
        await come("what the moderator may do", (samir) => document.querySelectorAll(`${samir} [data-testid="right"]`).length === 5, samir);
        const rights = () => page.evaluate((samir) => [...document.querySelectorAll(`${samir} [data-testid="right"]`)].map((s) => `${s.dataset.right}:${s.getAttribute("aria-checked") === "true" ? "on" : "off"}`), samir);
        check(same(await rights(), ["delete:on", "remove:off", "pin:on", "info:off", "admins:off"]), `[I10] what one administrator may do, a switch for each right: ${(await rights()).join(" ")}`);
        await pressAt(`${samir} [data-right="info"]`, `"Change room info"`);
        await until("[I11] a right switched on: the switch is on, and who was a moderator is an admin", (samir) => document.querySelector(`${samir} [data-right="info"]`)?.getAttribute("aria-checked") === "true" && [...document.querySelectorAll('[data-testid="room-admin"][data-member="samir41"] [data-testid="member-mark"]')].map((m) => m.textContent).join() === "admin", samir);
        check(same(await rights(), ["delete:on", "remove:off", "pin:on", "info:on", "admins:off"]), `[I12] and the other rights are as they were: ${(await rights()).join(" ")}`);
        await pressAt('[data-testid="admin-add"]', `"Add administrator"`);
        await come("the members to pick from", () => document.querySelectorAll('[data-testid="admin-pick"]').length > 0);
        const picks = () => page.evaluate(() => [...document.querySelectorAll('[data-testid="admin-pick"]')].map((b) => b.dataset.member));
        check(!(await picks()).some((account) => ["greta40", "samir41"].includes(account)) && (await picks()).length > 10, "[I13] who can be made an administrator: the members, without those who keep the room already");
        await reach('[data-testid="admin-search"]', "the search of members");
        await typeIn('[data-testid="admin-search"]', "vera", "the search of members");
        await until("[I14] typed in the search: the members it finds", () => { const found = [...document.querySelectorAll('[data-testid="admin-pick"]')].map((b) => b.dataset.member); return found.length === 2 && found.every((account) => account.startsWith("vera")); }); // prettier-ignore
        await pressAt('[data-testid="admin-pick"][data-member="vera42"]', "a member");
        await until("[I15] picked: she is an administrator who keeps order (a moderator), her rights open and three of them on, and the search is shut", () => {
            const row = document.querySelector('[data-testid="room-admin"][data-member="vera42"]');
            const on = [...document.querySelectorAll('[data-testid="admin-rights"][data-member="vera42"] [data-testid="right"]')].filter((s) => s.getAttribute("aria-checked") === "true").map((s) => s.dataset.right);
            return row?.querySelector('[data-testid="member-mark"]')?.textContent === "moderator" && on.join() === "delete,remove,pin" && !document.querySelector('[data-testid="admin-adding"]');
        });
        await pressAt('[data-testid="admin-rights"][data-member="vera42"] [data-testid="admin-unmake"]', `"Remove as administrator"`);
        await until("[I17] no administrator any more: her row is gone from the administrators", () => !document.querySelector('[data-testid="room-admin"][data-member="vera42"]') && document.querySelectorAll('[data-testid="room-admin"]').length === 3);
        await picture("9-sheet-owner");
        await until("[I19] the removed people, the one just removed first", () => [...document.querySelectorAll('[data-testid="room-removed-people"] [data-testid="removed-person"]')].map((row) => row.dataset.member).join() === "maria46,mateo18,hana19");
        await pressAt('[data-testid="removed-person"][data-member="maria46"] [data-testid="let-back"]', `"Let back in"`);
        await until("[I20] let back in: no longer among the removed", () => { const rows = [...document.querySelectorAll('[data-testid="removed-person"]')].map((row) => row.dataset.member); return rows.join() === "mateo18,hana19"; }); // prettier-ignore
        await reach('[data-testid="members-search"]', "the search of members");
        await typeIn('[data-testid="members-search"]', "greta", "the search of members");
        await until("[I22] the members, searched: those it finds, a keeper first", () => [...document.querySelectorAll('[data-testid="room-member"]')].map((row) => row.dataset.member).join() === "greta40,greta76");
        const offered = await page.evaluate(() => [...document.querySelectorAll('[data-testid="room-member"]')].map((row) => !!row.querySelector('[data-testid="member-remove"]')));
        check(same(offered, [true, true]) && same(await marksOf('[data-testid="room-member"][data-member="greta40"]'), ["admin"]), "[I23] the owner is offered Remove at a member's row and at an administrator's, and a keeper's row says what they are");
        await pressAt('[data-testid="room-member"][data-member="greta76"] [data-testid="member-remove"]', `"Remove" at a member's row`);
        check((await drawn('[data-testid="member-remove-sure"]')) && (await said("remove")) === 1, "[I24] one press removes nobody: it asks once more");
        await pressOn('[data-testid="member-remove-sure"]', `"Remove", again`);
        await until("[I25] removed: gone from the members, and first among the removed", () => [...document.querySelectorAll('[data-testid="room-member"]')].map((row) => row.dataset.member).join() === "greta40" && document.querySelector('[data-testid="removed-person"]')?.dataset.member === "greta76");
        await reach('[data-testid="room-leave"]', `"Leave room"`);
        check((await page.locator('[data-testid="room-leave"]').isDisabled()) && (await textOf('[data-testid="room-leave-why"]')) === "You own this room", `[I27] the owner cannot leave: "Leave room" is drawn disabled, and why is said beside it: "${await textOf('[data-testid="room-leave-why"]')}"`);
        await pressAt('[data-testid="room-edit"]', `"Edit"`);
        await come("the room being changed", () => !!document.querySelector('[data-testid="room-editing"]'));
        const drafts = await page.evaluate(() => [document.querySelector('[data-testid="room-edit-title"]').value, document.querySelector('[data-testid="room-edit-about"]').value]);
        check(same(drafts, ["Balcony Growers", "Tomatoes on the fourth floor and other small harvests."]) && (await primaries()) === 1 && (await textOf(`${MAIN} .btn.primary`)) === "Save", `[I29] Edit: the title and what the room is for in their fields, and "Save" the one thing that says it is what to do`);
        await pressOn('[data-testid="room-edit-title"]', "the title");
        await page.keyboard.press("ControlOrMeta+A");
        await page.keyboard.press("Backspace");
        await until("[I30] without a title it cannot be saved: Save is drawn disabled, and why is said beside it", () => document.querySelector('[data-testid="room-edit-title"]').value === "" && document.querySelector('[data-testid="room-edit-save"]').disabled && document.querySelector('[data-testid="room-edit-why"]')?.textContent === "Add a title");
        await page.keyboard.type("Balcony Club", { delay: 10 });
        await pressAt('[data-testid="room-edit-save"]', `"Save"`);
        await until("[I31] saved: the sheet says the new title, and is no longer being changed", () => document.querySelector('[data-testid="room-info-title"]')?.textContent === "Balcony Club" && !document.querySelector('[data-testid="room-editing"]'));
        if (!narrow) check((await listed()).find((r) => r.room === "balcony")?.title === "Balcony Club", "[I33] and the room's row in the list says it too");
        await fromSheet("balcony");
        await seen('[data-testid="room-text"]', "[I34] in a room where only its keepers write, its owner has the field to write in");
        check((await textOf('[data-testid="room-title"]')) === "Balcony Club", "[I35] the room's head says the new title");

        // ---- J. SOMEBODY WHO KEEPS ORDER: DELETES AND PINS, AND MAY NOT REMOVE
        await open("sourdough", "Sourdough Circle");
        check(same(await menuOf(WATCHES, "a member's message"), ["Reply", "Copy", "Pin", "Delete"]), "[J1] a moderator who may delete and pin is offered Pin and Delete, and is NOT offered Remove from room");
        await pick("menu-delete");
        await pick("menu-delete-sure");
        await until("[J2] and deletes somebody else's message: it is gone", (text) => ![...document.querySelectorAll('[data-testid="room-message"] .text')].some((t) => t.textContent === text), WATCHES);
        await toSheet("sourdough");
        await reach('[data-testid="room-leave"]', `"Leave room"`);
        check(!(await drawn('[data-testid="room-edit"]')), "[J3] on the sheet, somebody who may not change the room is not offered Edit");
        check(!(await drawn('[data-testid="room-posting"]')), "[J4] nor what members can do");
        check(!(await drawn('[data-testid="room-admins"]')) && !(await drawn('[data-testid="admin-add"]')), "[J5] nor the administrators and their rights");
        check((await page.locator('[data-testid="room-member"]').count()) > 5 && (await page.locator('[data-testid="member-remove"]').count()) === 0, "[J6] nor Remove at any member's row");
        check(same(await marksOf(`[data-testid="room-member"][data-member="${numberText(name)}"]`), ["You", "moderator"]), `[J7] the person's own row among the members says "You" and what they are: ${(await marksOf(`[data-testid="room-member"][data-member="${numberText(name)}"]`)).join(", ")}`);
        await picture("10-sheet-moderator");
        await pressOn('[data-testid="room-leave"]', `"Leave room"`);
        await until("[J8] one press leaves nothing: it asks once more, by the room's name", () => document.querySelector('[data-testid="room-leave-ask"]')?.textContent.includes("Leave “Sourdough Circle”?") && !!document.querySelector('[data-testid="room-leave-stay"]'));
        check((await said("leave")) === 0, `[J9] and the rooms were told nothing yet (${await said("leave")})`);
        await pressAt('[data-testid="room-leave-sure"]', `"Leave room", again`);
        await until("[J10] left: back at the list, and the room is in it no longer", () => !!document.querySelector('[data-testid="pane-list"]') && !document.querySelector('[data-testid="room-info"]') && !document.querySelector('[data-testid="room-row"][data-room="sourdough"]') && document.querySelectorAll('[data-testid="room-row"]').length === 5);

        // ---- K. A ROOM WHERE ONLY ITS KEEPERS WRITE
        await open("citynews", "City News");
        await seen('[data-testid="room-announce"]', "[K1] where the field to write in would be");
        check((await textOf('[data-testid="room-announce"]')) === "Only admins can post here" && !(await drawn('[data-testid="room-composer"]')) && !(await drawn('[data-testid="room-join"]')) && (await primaries()) === 0, `[K2] a member reads "Only admins can post here" there: no field, no Join, and nothing that says it is what to do`);
        check(same(await menuOf("The market hall opens on Sundays from March.", "a message"), ["Copy"]), "[K3] and is not offered Reply where they cannot write");
        await menuShut("The market hall opens on Sundays from March.", "a message");
        await picture("11-announcement");

        // ---- G. EARLIER MESSAGES: THE PAGE'S OWN SCROLLING ASKS NOTHING
        // (A thread that fits the window grows past it as messages arrive, and the page keeps its end in view: the
        // thread is then scrolled a little way from its top, where a scroll up would ask, and not by the person.)
        const askedBefore = await said("earlier");
        await rooms("hold", "citynews", 1, "more");
        await come("the one message held, and the way to ask above it", () => document.querySelectorAll('[data-testid="room-message"]').length === 1 && !!document.querySelector('[data-testid="earlier-ask"]'));
        let scrolledTo = 0;
        for (let i = 1; i <= 60 && scrolledTo === 0; i++) {
            await rooms("arrives", "citynews", "yuki30", `Notice ${i}.`);
            await come("the message that arrived", (text) => [...document.querySelectorAll('[data-testid="room-message"] .text')].at(-1)?.textContent === text, `Notice ${i}.`);
            await frames(3);
            scrolledTo = await page.evaluate(() => document.querySelector('[data-testid="room-log"]').scrollTop);
        }
        const askedByItself = (await said("earlier")) - askedBefore;
        // (Where nothing was asked and the page did not scroll the thread either, nothing was shown: this person's walk ends.)
        if (askedByItself === 0 && !(scrolledTo > 0 && scrolledTo < 80)) throw new Error(`the page did not scroll the thread to a little way from its top (${scrolledTo}): nothing can be shown of it`);
        check(askedByItself === 0, `[G20] a thread that grows past the window, its end kept in view by the page, asks for nothing: the page's own scrolling is not the person's (${askedByItself} asked, the thread ${Math.round(scrolledTo)} from its top)`);

        // ---- L. A ROOM THE PERSON WAS REMOVED FROM
        await open("nightowls", "Night Owls");
        await seen('[data-testid="room-removed"]', "[L1] where the field to write in would be");
        check((await textOf('[data-testid="room-removed"] strong')) === "You were removed from this room" && (await textOf('[data-testid="removed-why"]')) === "Links that had nothing to do with the room.", `[L2] it says that the person was removed, and why: "${await textOf('[data-testid="removed-why"]')}"`);
        check(!(await drawn('[data-testid="room-join"]')) && !(await drawn('[data-testid="room-composer"]')) && (await primaries()) === 0, "[L3] and there is no Join and no field to write in");
        await picture("12-removed");
        await toSheet("nightowls");
        check(!(await drawn('[data-testid="room-mute"]')) && !(await drawn('[data-testid="room-leave"]')) && !(await drawn('[data-testid="room-members"]')), "[L4] the sheet of a room one was removed from has no Mute, no Leave and no members");
        await pressAt('[data-testid="room-forget"]', `"Remove from my chats"`);
        await until("[L5] taken out of the list", () => !!document.querySelector('[data-testid="pane-list"]') && !document.querySelector('[data-testid="room-row"][data-room="nightowls"]') && document.querySelectorAll('[data-testid="room-row"]').length === 4);

        // ---- G. EARLIER MESSAGES, BACK IN THE ROOM WHERE NONE COULD BE HAD: NOTHING ASKS BY ITSELF
        await open("travel", "World Travel");
        await reach('[data-testid="earlier-top"]', "the top of the thread", LOG);
        for (let i = 0; i < 4; i++) {
            await page.mouse.wheel(0, 300);
            await frames();
            await page.mouse.wheel(0, -500);
            await frames();
        }
        await frames(30);
        check((await said("earlier")) === 3 && (await drawn('[data-testid="earlier-none"]')), `[G13] the room opened again and scrolled to its top: the mark is as it was, and nothing was asked without a press (${await said("earlier")})`);
        await pressOn('[data-testid="earlier-again"]', "the control to ask again");
        await until("[G14] pressed: the mark says they are coming", () => document.querySelector('[data-testid="earlier-top"]')?.dataset.earlier === "arriving");
        await frames(30);
        check((await said("earlier")) === 4, `[G15] the press asked once, and nothing asked after it (${await said("earlier")})`);
        await rooms("unreachable", "travel");
        await come("the mark that none can be had", () => !!document.querySelector('[data-testid="earlier-none"]'));
        await pressOn('[data-testid="earlier-again"]', "the control to ask again");
        await come("the mark that they are coming", () => !!document.querySelector('[data-testid="earlier-arriving"]'));
        await rooms("earlierArrive", "travel", 100, true);
        await come("every earlier message", (n) => document.querySelectorAll('[data-testid="room-message"]').length === n, held + 36);
        await reach('[data-testid="earlier-top"]', "the top of the thread", LOG);
        await until("[G17] at the room's first message the top says when the room was made, and nothing more can be asked for", () => /^Room created · \d{1,2} [A-Z][a-z]+ \d{4}$/.test(document.querySelector('[data-testid="room-created"]')?.textContent ?? "") && !document.querySelector('[data-testid="earlier-ask"]') && !document.querySelector('[data-testid="earlier-again"]'));
        await seen('[data-testid="room-created"]', "[G18] the line");
        check((await said("earlier")) === 5, `[G19] five askings in all: two by scrolling up to a new first message, three by a press (${await said("earlier")})`);
        await picture("13-beginning");

        // ---- P. AN ADMINISTRATOR WHO IS NOT THE OWNER (the owner makes the person one meanwhile: said from outside)
        await rooms("rights", "travel", ["delete", "remove", "pin", "info"]);
        await frames();
        check(same(await menuOf("Lisbon in February: too rainy?", "a member's message"), ["Reply", "Copy", "Pin", "Delete", "Remove from room"]), "[P1] an administrator who may delete, remove and pin is offered Pin, Delete and Remove from room on a member's message");
        await menuShut("Lisbon in February: too rainy?", "a member's message");
        check(same(await menuOf("Hotel links go in the Friday thread, please.", "a moderator's message"), ["Reply", "Copy", "Pin", "Delete"]), "[P2] and is NOT offered Remove from room on another keeper's message: only the owner removes one");
        await menuShut("Hotel links go in the Friday thread, please.", "a moderator's message");
        check(same(await menuOf(RULES, "the owner's message"), ["Reply", "Copy", "Unpin", "Delete"]), "[P3] nor on the owner's (which is the pinned one: Unpin is where Pin would be)");
        await menuShut(RULES, "the owner's message");
        await toSheet("travel");
        await come("the members", () => document.querySelectorAll('[data-testid="room-member"]').length > 10);
        check((await drawn('[data-testid="room-edit"]')) && (await drawn('[data-testid="room-posting"]')), "[P4] on the sheet, an administrator who may change the room is offered Edit and what members can do");
        check(!(await drawn('[data-testid="room-admins"]')) && !(await drawn('[data-testid="admin-add"]')), "[P5] and, without the right to add administrators, not the administrators and their rights");
        const rowsThere = await page.evaluate(() => [...document.querySelectorAll('[data-testid="room-member"]')].map((row) => [[...row.querySelectorAll('[data-testid="member-mark"]')].map((m) => m.textContent).join("+"), !!row.querySelector('[data-testid="member-remove"]')]));
        const keepersThere = rowsThere.filter((row) => row[0]);
        const membersThere = rowsThere.filter((row) => !row[0]);
        check(same(keepersThere, [["owner", false], ["admin", false], ["You+admin", false], ["moderator", false], ["moderator", false]]) && membersThere.length > 10 && membersThere.every((row) => row[1]), `[P6] Remove is offered at every member's row and at no keeper's (the owner's, another administrator's, a moderator's, the person's own): ${JSON.stringify(keepersThere)}`);
        await picture("16-sheet-administrator");
        await fromSheet("travel");

        // ---- M. A NEW ROOM
        await toList();
        await pressOn('[data-testid="nav-new-room"]', "New room");
        await come("the New room sheet", () => !!document.querySelector('[data-testid="new-room"]'));
        const create = '[data-testid="new-room-create"]';
        const boxes = await page.evaluate(() => [...document.querySelectorAll('[data-testid="new-room"] .field-box')].map((box) => { const r = box.getBoundingClientRect(); return [Math.round(r.left), Math.round(r.width)]; })); // prettier-ignore
        check(boxes.length === 3 && boxes.every((box) => same(box, boxes[0])), `[M1] three fields, every box as wide as the others and on one line down: ${JSON.stringify(boxes)}`);
        check((await textOf('[data-testid="new-room-why"]')) === "Add a title", `[M2] nothing typed: what is in the way of Create is said beside it: "${await textOf('[data-testid="new-room-why"]')}"`);
        await typeIn('[data-testid="new-room-title"]', "Walkers", "the title");
        await until("[M3] a title and no handle: it says the handle now", () => document.querySelector('[data-testid="new-room-why"]')?.textContent === "Add a handle");
        await typeIn('[data-testid="new-room-handle"]', "Ch", "the handle");
        await until("[M4] the handle is made lower case as it is typed, and one too short says so in its own box", () => document.querySelector('[data-testid="new-room-handle"]').value === "ch" && document.querySelector('[data-testid="handle-is"]')?.textContent.trim() === "At least 4 characters");
        check((await page.locator(create).isDisabled()) && !(await drawn('[data-testid="new-room-why"]')), "[M5] Create stays disabled, and nothing is said twice: the reason is the handle's own");
        await page.keyboard.type("ess", { delay: 10 });
        await until("[M6] a handle that is taken says so in its box", () => document.querySelector('[data-testid="new-room-handle"]').value === "chess" && document.querySelector('[data-testid="handle-is"]')?.textContent.trim() === "Taken");
        await seen('[data-testid="handle-is"]', "[M7] the reason");
        const why = await page.evaluate(() => document.getElementById(document.querySelector('[data-testid="new-room-create"]').getAttribute("aria-describedby") ?? "")?.textContent.trim() ?? "");
        check((await page.locator(create).isDisabled()) && why === "Taken", `[M8] and Create is drawn disabled, with that as its reason: "${why}"`);
        await picture("14-new-room-taken");
        await page.keyboard.type(" Club", { delay: 10 });
        await until("[M9] typed on: a space is a dash, the handle is free and says so, and Create can be pressed", () => document.querySelector('[data-testid="new-room-handle"]').value === "chess-club" && document.querySelector('[data-testid="handle-is"]')?.textContent.trim() === "Available" && !document.querySelector('[data-testid="new-room-create"]').disabled);
        check((await primaries()) === 1 && (await textOf(`${MAIN} .btn.primary`)) === "Create", `[M10] one thing here says it is what to do: "Create"`);
        await typeIn('[data-testid="new-room-about"]', "Slow walks on Sundays.", "the description");
        await pressAt(create, `"Create"`);
        await until("[M11] created: the room is open, the person in it, with the field to write in and the line that says when the room was made", () => {
            const room = document.querySelector('[data-testid="room"][data-room="chess-club"]');
            return room?.dataset.standing === "in" && document.querySelector('[data-testid="room-title"]').textContent === "Walkers" && document.querySelector('[data-testid="room-counts"]').textContent === "1 member, 1 here now" && !!document.querySelector('[data-testid="room-text"]') && !!document.querySelector('[data-testid="room-created"]');
        });
        await toSheet("chess-club");
        await come("the new room's one member", () => document.querySelectorAll('[data-testid="room-member"]').length === 1);
        const made = await page.evaluate(() => ["room-info-title", "handle-copy", "room-info-about"].map((id) => document.querySelector(`[data-testid="${id}"]`)?.textContent.trim() ?? ""));
        check(same(made, ["Walkers", "@chess-club", "Slow walks on Sundays."]) && same(await marksOf('[data-testid="room-member"]'), ["You", "owner"]), `[M12] its sheet says the title, the handle and the description as they were typed, and the person as its owner: ${JSON.stringify(made)}`);
        await fromSheet("chess-club");
        await toList();
        await until("[M13] the new room is in the list, by its title", () => document.querySelector('[data-testid="room-row"][data-room="chess-club"] .title-words')?.textContent === "Walkers");

        // ---- N. THE LIST'S SEARCH
        await typeIn('[data-testid="list-search"]', "bob", "the list's search");
        await until("[N1] the search finds a person among the conversations, as before, and no room", () => [...document.querySelectorAll('[data-testid="conv-row"], [data-testid="room-row"]')].map((row) => row.querySelector(".row-title").textContent.trim()).join() === "Bob Marsh" && !document.querySelector('[data-testid="list-rooms-found"]'));
        for (let i = 0; i < 3; i++) await page.keyboard.press("Backspace");
        await page.keyboard.type("street", { delay: 10 });
        await until("[N2] and public rooms by name, not joined ones too, under a heading of their own", () => {
            const found = document.querySelector('[data-testid="list-rooms-found"]');
            return found?.querySelector("h2")?.textContent === "Public rooms" && [...found.querySelectorAll('[data-testid="found-room"]')].map((r) => r.dataset.room).join() === "streetphoto" && document.querySelectorAll('[data-testid="conv-row"], [data-testid="room-row"]').length === 0;
        });
        for (let i = 0; i < 6; i++) await page.keyboard.press("Backspace");
        await page.keyboard.type("trav", { delay: 10 });
        await until("[N3] a room the person is in is found as its row, and not a second time under the heading", () => [...document.querySelectorAll('[data-testid="room-row"]')].map((row) => row.dataset.room).join() === "travel" && document.querySelectorAll('[data-testid="conv-row"]').length === 0 && !document.querySelector('[data-testid="list-rooms-found"]'));
        await picture("15-search");

        // ---- THE WHOLE OF IT
        const TOLD = { join: 1, send: 2, erase: 4, pin: 2, remove: 2, mute: 1, posting: 1, admin: 3, letBack: 1, edit: 1, leave: 1, forget: 1, create: 1, earlier: 5 };
        const told = {};
        for (const intent of Object.keys(TOLD)) told[intent] = await said(intent);
        check(same(told, TOLD), `[Z0] what the rooms were told in all, each press once and nothing besides: ${JSON.stringify(told)}`);
        check(prompts === 0, `[Z1] no prompt of the browser's (${prompts})`);
        check(reds.length === redsBefore, "[Z2] every press was on a thing in the window, with nothing over it");
        check(errors.length === 0, `[Z3] no error in the page, and nothing asked of anywhere ${errors.join(" | ")}`);
        check(plumbing.length === 0, `[Z4] no screen of the walk said a word of what is underneath (peer, WebRTC, swarm, chain, sealed, node) ${plumbing.join(" | ")}`);
        console.log(`     ${p.tag}: ${p.presses} presses`);
    } catch (error) {
        await picture("where-it-stopped").catch(() => {});
        if (errors.length) console.log(`     ${p.tag}: the page said: ${errors.join(" | ")}`);
        throw error;
    } finally {
        await context.close();
    }
};

const persons = [
    [{ width: 1280, height: 900 }, "light", readableName("w"), "readable"],
    [{ width: 1280, height: 900 }, "dark", hashedName("w"), "hashed"],
    [{ width: 390, height: 844 }, "dark", readableName("w"), "readable"],
    [{ width: 390, height: 844 }, "light", hashedName("w"), "hashed"],
].filter((_, n) => only === "all" || only.split(",").includes(String(n + 1)));

let browser;
const tooLong = setTimeout(async () => {
    console.log("\nFAIL the walk took more than twelve minutes: stopped");
    await browser?.close().catch(() => {});
    process.exit(1);
}, 720_000);
for (const signal of ["SIGINT", "SIGTERM", "SIGHUP"]) process.on(signal, async () => (await browser?.close().catch(() => {}), process.exit(130)));

const from = Date.now();
try {
    browser = await pw[engine].launch();
    console.log(`== ${engine} ${browser.version()}  ${address}`);
    for (const [size, scheme, name, kind] of persons) {
        console.log(`== ${size.width}x${size.height}, ${scheme}, ${kindOf(name)}`);
        try {
            await walk(browser, size, scheme, name, kind);
        } catch (error) {
            check(false, `the walk could not go on: ${String(error?.stack ?? error).split("\n").slice(0, 3).join(" | ")}`);
        }
    }
} finally {
    clearTimeout(tooLong);
    await browser?.close().catch(() => {});
}
console.log(`\n${bad ? `${bad} FAILED` : "all ok"} (${((Date.now() - from) / 1000).toFixed(1)} s)`);
process.exit(bad ? 1 : 0);
