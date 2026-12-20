// THE PREVIEW, IN A HEADLESS BROWSER: does what a person does on the pages
// built on made-up data (`./build.sh preview`), says "ok" or "FAIL" for each
// step, and keeps a picture of each state in $SHOTS.
//
//   SHOTS=<dir> PLAYWRIGHT=<dir holding node_modules/playwright-core> \
//   node tests/preview.mjs https://teams.localhost:<port>
//
// The address is served by tools/serve.py. `--resolve`-style mapping is done
// here (teams.localhost is 127.0.0.1); the certificate is the caller's own
// scratch one, so its authority is not checked.
import { createRequire } from "node:module";
import { mkdirSync } from "node:fs";
import { join } from "node:path";

const require = createRequire(join(process.env.PLAYWRIGHT ?? process.cwd(), "x.js"));
const { chromium, webkit } = require("playwright-core");
// ENGINE=webkit walks the same steps in WebKit (Safari's engine: must be supported, on a phone above all).
const ENGINE = process.env.ENGINE === "webkit" ? "webkit" : "chromium";
const base = process.argv[2];
const SHOTS = process.env.SHOTS ?? "tests/out";
mkdirSync(SHOTS, { recursive: true });

let failed = 0;
const check = (what, ok, seen) => {
    console.log(`${ok ? "ok  " : "FAIL"} ${what}${ok ? "" : `  (saw: ${JSON.stringify(seen)})`}`);
    if (!ok) failed++;
};
const browser = ENGINE === "webkit" ? await webkit.launch() : await chromium.launch({ args: ["--host-resolver-rules=MAP teams.localhost 127.0.0.1"] });
const open = async (scheme, width, height, query = "", clock = false) => {
    // (A screen as narrow as a phone's is a touch screen: its steps tap, and nothing there may need a pointer that hovers.)
    const phone = width <= 700 ? { hasTouch: true, isMobile: true } : {};
    const context = await browser.newContext({ ignoreHTTPSErrors: true, colorScheme: scheme, viewport: { width, height }, deviceScaleFactor: 2, ...phone });
    const page = await context.newPage();
    // (A clock the walk can move: the page's own Date and timers, from before its first script. A number: the
    // time it starts at.)
    if (clock) await page.clock.install(clock === true ? {} : { time: clock });
    const faults = [];
    page.on("pageerror", (e) => faults.push(String(e)));
    page.on("console", (m) => m.type() === "error" && faults.push(m.text()));
    await page.goto(`${base}/?appearance=${scheme}${query}`);
    await page.waitForSelector("#app:not([aria-busy])");
    return { page, faults, close: () => context.close() };
};
const shot = (page, name) => page.screenshot({ path: join(SHOTS, `${name}.png`) });
const texts = (page, selector) => page.locator(selector).allInnerTexts();
// The made-up team's own "now" (data/mock.js `NOW`): its newest lines are of that day.
const MADE_UP_NOW = Date.UTC(2026, 11, 14, 21, 40);
// The panes that are drawn now (a narrow screen draws one at a time).
const panes = (page) => page.evaluate(() => ["rail", "side", "main", "thread"].filter((c) => { const n = document.querySelector(`#app > .${c}`); return n && getComputedStyle(n).display !== "none"; }).join());
// Where the page is: the team's name, the conversation's heading, the row of the lists that is marked as the one
// shown. (As drawn now, with no waiting: a page that drew nothing is a step that fails, not a walk that stops.)
const place = (page) => page.evaluate(() => [document.querySelector(".side h1")?.innerText ?? null, document.querySelector(".main h2")?.innerText ?? null, [...document.querySelectorAll(".side [data-conversation].current")].map((row) => row.getAttribute("data-conversation")).join()]);
// The conversations that have a count in the lists.
const counted = (page) => page.locator(".side [data-conversation]:has(.badge)").evaluateAll((rows) => rows.map((row) => row.getAttribute("data-conversation")).join());
const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);
// What went wrong in the page so far: what it threw or logged as an error, and what it says in its notice (anything
// the page did not expect is said there, for a few seconds).
const wrong = async (page, faults) => [...faults, ...(await page.locator("#notice").allInnerTexts())];

// ---- wide, light: the team, a channel with history ----
{
    // (On the made-up team's own day: its newest lines are "Today" whatever day the walk is run.)
    const { page, faults, close } = await open("light", 1360, 860, "", MADE_UP_NOW);
    check("the first team is shown by name", (await page.locator(".side h1").innerText()) === "Fractally", await page.locator(".side h1").innerText());
    await page.click('[data-conversation="dev"]');
    await page.waitForSelector(".main h2:text('# dev')");
    const days = await texts(page, ".main .day span");
    check("a rule at each new day, the last one Today", days.length >= 3 && days.at(-1) === "Today", days);
    check("a mention of the person is marked", (await texts(page, ".main .mention.me")).includes("@Dan Larimer"), await texts(page, ".main .mention"));
    check("an edited message says so", (await page.locator(".main .edited").count()) === 1, await page.locator(".main .edited").count());
    check("a picture is drawn", (await page.locator(".main figure img").count()) === 1, 0);
    check("a link is a plain link", (await page.locator(".main .line a").getAttribute("href")) === "https://docs.fractally.example/apps/interaction", null);
    check("a reply also sent to the channel says what it replied to", (await texts(page, ".main .replied")).some((t) => t.startsWith("replied to a thread:")), await texts(page, ".main .replied"));
    check("a second line by the same person within minutes has no second name", (await page.locator(".main .line.compact").count()) >= 1, 0);
    await shot(page, "01-wide-light");

    // Send, and the line is there.
    await page.fill(".main textarea", "Shipping the preview today.");
    await page.keyboard.press("Enter");
    await page.waitForSelector(".main .line:last-of-type p:has-text('Shipping the preview today.')");
    check("a sent message is the last line", true);

    // React: once puts it, the chip counts the person; again takes it back.
    const target = page.locator(".main .line", { hasText: "Release notes are drafted" });
    await target.locator(".reaction", { hasText: "✅" }).click();
    await page.waitForFunction(() => [...document.querySelectorAll(".main .line")].find((l) => l.textContent.includes("Release notes are drafted")).querySelector(".reaction .count").textContent === "2");
    check("a reaction pressed counts one more and is marked as the person's", (await target.locator(".reaction.mine").count()) === 1, 0);
    await target.locator(".reaction.mine").click();
    await page.waitForFunction(() => [...document.querySelectorAll(".main .line")].find((l) => l.textContent.includes("Release notes are drafted")).querySelector(".reaction .count").textContent === "1");
    check("pressed again it is taken back", (await target.locator(".reaction.mine").count()) === 0, 1);

    // The mention list while typing.
    await page.fill(".main textarea", "");
    await page.type(".main textarea", "Thanks @mo");
    await page.waitForSelector(".main .mentions:not([hidden]) li");
    check("typing @mo offers Mona", (await texts(page, ".main .mentions li b")).join() === "Mona Reyes", await texts(page, ".main .mentions li b"));
    await shot(page, "07-mention-list");
    await page.keyboard.press("Enter");
    check("Enter takes the name offered", (await page.inputValue(".main textarea")) === "Thanks @mona ", await page.inputValue(".main textarea"));
    await page.keyboard.press("Enter");
    await page.waitForSelector(".main .line:last-of-type .mention:text('@Mona Reyes')");
    check("the sent mention is marked", true);

    // A thread: open, reply with "also send", and both places show it.
    await page.locator(".main .line", { hasText: "the invite page needs your look" }).locator(".thread-summary").click();
    await page.waitForSelector(".thread .day span:text('2 replies')");
    await shot(page, "04-thread-open");
    await page.fill(".thread textarea", "Done on my side.");
    await page.check(".thread #also");
    await page.keyboard.press("Enter");
    await page.waitForSelector(".thread .day span:text('3 replies')");
    check("a reply is in the thread", (await texts(page, ".thread .line p")).some((t) => t.includes("Done on my side.")), null);
    check("sent also to the channel, it is the channel's last line and says what it replied to", (await page.locator(".main .line:last-of-type .replied").count()) === 1 && (await page.locator(".main .line:last-of-type p").innerText()).includes("Done on my side."), await page.locator(".main .line:last-of-type").innerText());
    await page.fill(".thread textarea", "Only in the thread.");
    await page.keyboard.press("Enter");
    await page.waitForSelector(".thread .day span:text('4 replies')");
    check("a reply not sent to the channel is not in the channel", !(await texts(page, ".main .line p")).some((t) => t.includes("Only in the thread.")), null);
    await page.click(".thread .close");

    // Edit one's own message.
    const mine = page.locator(".main .line", { hasText: "Shipping the preview today." });
    await mine.hover();
    await mine.locator('button[aria-label="Edit"]').click();
    await page.fill(".card textarea", "Shipping the preview tonight.");
    await page.click(".card .primary");
    await page.waitForSelector(".main .line p:has-text('Shipping the preview tonight.')");
    check("an edited message of one's own shows the new words and (edited)", (await page.locator(".main .line", { hasText: "Shipping the preview tonight." }).locator(".edited").count()) === 1, 0);

    // A picture attached.
    await page.setInputFiles('.main input[type="file"]', { name: "plan.png", mimeType: "image/png", buffer: Buffer.from("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==", "base64") });
    await page.waitForSelector(".main .chip");
    await page.click(".main .send");
    await page.waitForSelector(".main .line:last-of-type figure img");
    check("an attached picture is sent with the message", (await page.locator(".main .line:last-of-type figcaption").innerText()) === "plan.png", null);

    // Create a channel.
    await page.click(".side .channels .add");
    await page.fill('.card input[name="channel"]', "design");
    await page.fill('.card input[name="about"]', "How things look");
    await shot(page, "06-create-channel");
    await page.click(".card .primary");
    await page.waitForSelector(".main h2:text('# design')");
    check("a new channel opens and is in the list", (await texts(page, ".side .channels .name")).includes("design"), await texts(page, ".side .channels .name"));
    await page.click(".side .channels .add");
    await page.fill('.card input[name="channel"]', "design");
    await page.click(".card .primary");
    await page.waitForSelector(".card .problem:not(:empty)");
    check("a second channel of the same name is refused in words", (await page.locator(".card .problem").innerText()) === "There is a channel named design already", await page.locator(".card .problem").innerText());
    await page.click(".card .quiet");

    // A name is put in its form as it is typed: nobody is asked to fix capitals or spaces.
    await page.click(".side .channels .add");
    const name = page.locator('.card input[name="channel"]');
    await name.pressSequentially("My New Channel!");
    check('typing "My New Channel!" shows my-new-channel in the field', (await name.inputValue()) === "my-new-channel", await name.inputValue());
    for (let i = 0; i < 7; i++) await name.press("ArrowLeft");
    await name.pressSequentially(" X");
    check("typed in the middle of a name, it goes where the caret is", (await name.inputValue()) === "my-new-xchannel", await name.inputValue());
    await name.press("Backspace");
    check("and a backspace there takes what was just typed", (await name.inputValue()) === "my-new-channel", await name.inputValue());
    await name.fill("");
    await page.evaluate(() => {
        const input = document.querySelector('.card input[name="channel"]');
        const pasted = new DataTransfer();
        pasted.setData("text/plain", "#Team_Lunch  Plans (Friday) and a great deal more than fits");
        input.focus();
        input.dispatchEvent(new ClipboardEvent("paste", { clipboardData: pasted, bubbles: true, cancelable: true }));
        // (A made paste event carries the words and does not put them in: the browser's own insert does.)
        document.execCommand("insertText", false, pasted.getData("text/plain"));
    });
    check("a pasted name is put in its form too, and stops at the longest a name can be", (await name.inputValue()) === "team-lunch-plans-friday-", await name.inputValue());
    await name.fill("");
    // An input method building a character: nothing is rewritten until it is done.
    const during = await page.evaluate(() => {
        const input = document.querySelector('.card input[name="channel"]');
        input.dispatchEvent(new CompositionEvent("compositionstart", { bubbles: true }));
        input.value = "Ｄｅｓ Ign";
        input.dispatchEvent(new InputEvent("input", { bubbles: true, isComposing: true }));
        const during = input.value;
        input.value = "Des Ign";
        input.dispatchEvent(new CompositionEvent("compositionend", { bubbles: true, data: "Des Ign" }));
        return during;
    });
    check("while a character is being composed the field is left alone, and it is put in form when that ends", during === "Ｄｅｓ Ign" && (await name.inputValue()) === "des-ign", [during, await name.inputValue()]);
    check("such a field does not capitalise or correct on a phone", (await name.getAttribute("autocapitalize")) === "none" && (await name.getAttribute("autocorrect")) === "off" && (await name.getAttribute("spellcheck")) === "false", null);
    await name.fill("");
    await name.pressSequentially("My New Channel!");
    await shot(page, "06b-channel-typed");
    check("nothing was said to be wrong while typing", (await page.locator(".card .problem").innerText()) === "", await page.locator(".card .problem").innerText());
    await page.click(".card .primary");
    await page.waitForSelector(".main h2:text('# my-new-channel')");
    check("the channel made is the name the field showed", (await texts(page, ".side .channels .name")).includes("my-new-channel"), await texts(page, ".side .channels .name"));

    // Members, saved, drafts, threads.
    await page.click('[data-conversation="general"]');
    await page.click(".main .members");
    await page.waitForSelector(".card .members li");
    check("a channel's members are listed with who is here", (await page.locator(".card .members li").count()) === 7 && (await texts(page, ".card .presence")).includes("Here now"), await texts(page, ".card .presence"));
    await shot(page, "08-channel-members");
    await page.click('.card button[aria-label="Close"]');
    await page.click(".side .nav li:nth-child(3) button");
    await page.waitForSelector(".main.list h2:text('Saved')");
    check("Saved lists the saved message", (await texts(page, ".entry .first")).some((t) => t.includes("Spec for how apps talk")), await texts(page, ".entry .first"));
    await page.click(".side .nav li:nth-child(1) button");
    await page.waitForSelector(".main.list h2:text('Threads')");
    check("Threads lists the thread the person wrote in", (await texts(page, ".entry .first")).some((t) => t.includes("the invite page needs your look")), await texts(page, ".entry .first"));
    await shot(page, "09-threads");
    await page.click(".side .nav li:nth-child(2) button");
    await page.waitForSelector(".main.list h2:text('Drafts & sent')");
    check("Drafts lists what was typed and not sent", (await texts(page, ".entry .first")).includes("The tab bar should"), await texts(page, ".entry .first"));

    // A direct message, with presence.
    await page.click('[data-conversation="@mona"]');
    await page.waitForSelector(".main h2:text('Mona Reyes')");
    check("a direct conversation says the person is here", (await page.locator(".main header small").innerText()) === "Here now" && (await page.locator(".main header .dot.here").count()) === 1, await page.locator(".main header small").innerText());
    check("someone away has no green dot in the list", (await page.locator('[data-conversation="@john"] .dot.away').count()) === 1, 0);

    // Create a team, and invite.
    await page.click(".rail .team.new");
    await page.fill('.card input[name="team"]', "Book Club");
    await shot(page, "05-create-team");
    await page.click(".card .primary");
    await page.waitForFunction(() => document.querySelector(".side h1").textContent === "Book Club");
    check("a new team opens in its first channel", (await page.locator(".main h2").innerText()) === "# general" && (await page.locator(".rail .team").count()) === 4, await page.locator(".main h2").innerText());
    // Join a team one was invited to.
    await page.click(".rail .team.new");
    await page.click("#have-invitation");
    await page.fill('.card input.person', "james");
    await page.click(".card .primary");
    await page.waitForSelector(".card .problem:not(:empty)");
    check("joining with no invitation from that person is refused in words", (await page.locator(".card .problem").innerText()) === "james has no new invitation for you", await page.locator(".card .problem").innerText());
    await page.fill('.card input.person', "aiko");
    await page.click(".card .primary");
    await page.waitForFunction(() => document.querySelector(".side h1").textContent === "Reading Group");
    check("joining opens the team one was invited to", (await texts(page, ".main .line p")).join() === "Glad you joined.", await texts(page, ".main .line p"));
    await page.click('.rail [data-team="t3"]');
    await page.waitForFunction(() => document.querySelector(".side h1").textContent === "Book Club");
    await page.click('.side header button[aria-label="Invite people"]');
    await page.locator('.card input.person').pressSequentially(" @Alice B!");
    check('typing " @Alice B!" as an account shows aliceb in the field', (await page.locator('.card input.person').inputValue()) === "aliceb", await page.locator('.card input.person').inputValue());
    await page.fill('.card input.person', "alice");
    await page.click(".card .primary");
    await page.waitForSelector("#notice");
    check("an invitation says what happened", (await page.locator("#notice").innerText()) === "alice was invited to Book Club", await page.locator("#notice").innerText());
    // The other team, from the strip of teams.
    await page.click('.rail [data-team="t2"]');
    await page.waitForFunction(() => document.querySelector(".side h1").textContent === "Garden Club");
    check("pressing another team shows that team and marks it", (await page.locator(".rail .team.current").getAttribute("data-team")) === "t2" && (await texts(page, ".side .channels .name")).join() === "general", await texts(page, ".side .channels .name"));
    await shot(page, "10-another-team");
    await page.click('.rail [data-team="t1"]');
    await page.waitForFunction(() => document.querySelector(".side h1").textContent === "Fractally");
    check("nothing failed in the page", faults.length === 0, faults);
    await close();
}
// ---- a count in the lists is gone as soon as the conversation is opened ----
{
    const { page, close } = await open("light", 1360, 860);
    check("a conversation with something new has a count", (await page.locator('[data-conversation="@mona"] .badge').count()) === 1, 0);
    await page.click('[data-conversation="@mona"]');
    await page.waitForSelector(".main h2:text('Mona Reyes')");
    check("opened, its count is gone at once", (await page.locator('[data-conversation="@mona"] .badge').count()) === 0, 1);
    await close();
}

// ---- opened at a conversation's own place, /?team=<id>&open=<conversation>: where a notice of the app's icon leads ----
{
    const { page, faults, close } = await open("light", 1360, 860, "&team=t1&open=@mona");
    check("opened at a conversation's address, that conversation is shown, in its team", same(await place(page), ["Fractally", "Mona Reyes", "@mona"]), await place(page));
    check("it is read and nothing else is: of the two conversations that waited, the other still has its count", (await counted(page)) === "general", await counted(page));
    check("and nothing went wrong in the page", same(await wrong(page, faults), []), await wrong(page, faults));
    await close();
}
{
    const { page, close } = await open("light", 1360, 860, "&team=t2&open=general");
    check("a conversation of another team of the person's opens in that team", same(await place(page), ["Garden Club", "# general", "general"]), await place(page));
    await close();
}
{
    const { page, close } = await open("light", 390, 844, "&team=t1&open=@mona");
    check("on a narrow screen the conversation the address names takes the whole screen (not the lists)", same([await panes(page), (await place(page))[1]], ["main", "Mona Reyes"]), [await panes(page), await place(page)]);
    check("and it is read there: of the two conversations that waited, the other still has its count", (await counted(page)) === "general", await counted(page));
    await close();
}
{
    // (The address the preview's pictures use: a conversation and no team.)
    const { page, close } = await open("light", 1360, 860, "&open=dev");
    check("a conversation and no team in the address: that conversation of the first team", same(await place(page), ["Fractally", "# dev", "dev"]), await place(page));
    await close();
}
// ---- an address that names nothing of the person's starts as no address does ----
for (const [what, query] of [["with no address", ""], ["at a team that is not the person's", "&team=zz&open=dev"], ["at a conversation the team does not have", "&team=t1&open=nothere"], ["at a team and no conversation", "&team=t1"]]) {
    {
        const { page, faults, close } = await open("light", 1360, 860, query);
        check(`${what}: the first team, in general`, same(await place(page), ["Fractally", "# general", "general"]), await place(page));
        check(`${what}: general is on screen and is read, and the conversation that waits still has its count`, (await counted(page)) === "@mona", await counted(page));
        check(`${what}: nothing went wrong in the page`, same(await wrong(page, faults), []), await wrong(page, faults));
        await page.setViewportSize({ width: 390, height: 844 });
        check(`${what}: made narrow, the window keeps the conversation that was on it`, (await panes(page)) === "main", await panes(page));
        await close();
    }
    {
        const { page, close } = await open("light", 390, 844, query);
        check(`${what}: a narrow screen starts on the lists`, (await panes(page)) === "rail,side", await panes(page));
        check(`${what}: and nothing is read behind the lists: both conversations that wait keep their count`, (await counted(page)) === "general,@mona", await counted(page));
        await close();
    }
}
// ---- on a narrow screen a conversation is read when it is the one drawn, not behind the lists ----
{
    const { page, close } = await open("light", 390, 844);
    // (What the app's icon would count, as the made-up layer counts it by the plugin's rule.)
    const icon = () => page.evaluate(() => window.TeamsData.badge().count);
    const count = async (conversation) => (await page.locator(`.side [data-conversation="${conversation}"] .badge`).allInnerTexts()).join();
    const until = (what, ...args) => page.waitForFunction(what, ...args, { timeout: 5000 }).then(() => true, () => false);
    // (The made-up team: a message that names the person waits in general, and one from Mona.)
    check("a mention waits in general and the lists of a narrow screen are in front: the conversation's count and the icon's count are both kept", same([await panes(page), await count("general"), await icon()], ["rail,side", "1", 2]), [await panes(page), await count("general"), await icon()]);
    // Another arrives there while the lists are in front.
    await page.evaluate(() => window.TeamsData.arrive("t1", "general", "mona", "@dan and bring the notes.", null, ["dan"]));
    const said = await until(() => document.querySelector('.side [data-conversation="general"] .badge')?.textContent === "2", null);
    check("what arrives in it behind the lists waits too: the conversation counts one more, the icon still counts it once", said && same([await panes(page), await count("general"), await icon()], ["rail,side", "2", 2]), [await panes(page), await count("general"), await icon()]);
    await page.tap('[data-conversation="general"]');
    const read = await until(() => !document.querySelector('.side [data-conversation="general"] .badge'), null);
    check("drawn, the conversation is read: its count is gone, and the icon's falls by that one", read && same([await panes(page), await counted(page), await icon()], ["main", "@mona", 1]), [await panes(page), await counted(page), await icon()]);
    await close();
}
{
    // Behind its own thread a conversation is not drawn either; back on it, it is read at once.
    const { page, close } = await open("light", 390, 844, "&team=t1&open=dev");
    const icon = () => page.evaluate(() => window.TeamsData.badge().count);
    const until = (what, ...args) => page.waitForFunction(what, ...args, { timeout: 5000 }).then(() => true, () => false);
    const inThread = () => until(() => document.querySelector("#app").getAttribute("data-pane") === "thread", null);
    await page.locator(".main .line", { hasText: "the invite page needs your look" }).locator(".thread-summary").tap();
    await inThread();
    await page.evaluate(() => window.TeamsData.arrive("t1", "dev", "mona", "@dan one more thing.", null, ["dan"]));
    const waits = await until(() => document.querySelector('.side [data-conversation="dev"] .badge')?.textContent === "1", null);
    check("a mention that arrives in a conversation while its thread is in front waits: its count and the icon's are kept", waits && same([await panes(page), await icon()], ["thread", 3]), [await panes(page), await counted(page), await icon()]);
    await page.tap(".thread .back");
    const read = await until(() => !document.querySelector('.side [data-conversation="dev"] .badge'), null);
    check("back on the conversation, it is read at once: its count is gone, and the icon's falls by that one", read && same([await panes(page), await icon()], ["main", 2]), [await panes(page), await counted(page), await icon()]);
    // (The same where the thread is closed from the keyboard.)
    await page.locator(".main .line", { hasText: "the invite page needs your look" }).locator(".thread-summary").tap();
    await inThread();
    await page.evaluate(() => window.TeamsData.arrive("t1", "dev", "mona", "@dan and another.", null, ["dan"]));
    const again = await until(() => !!document.querySelector('.side [data-conversation="dev"] .badge'), null);
    await page.keyboard.press("Escape");
    const closed = await until(() => !document.querySelector('.side [data-conversation="dev"] .badge'), null);
    check("the thread closed from the keyboard, the conversation is read at once too", again && closed && same([await panes(page), await icon()], ["main", 2]), [again, await panes(page), await counted(page), await icon()]);
    await close();
}
{
    // A narrow window made wide (a phone turned on its side) draws the conversation beside the lists.
    const { page, close } = await open("light", 390, 844);
    const icon = () => page.evaluate(() => window.TeamsData.badge().count);
    const before = [await panes(page), await counted(page), await icon()];
    await page.setViewportSize({ width: 1360, height: 860 });
    const read = await page.waitForFunction(() => !document.querySelector('.side [data-conversation="general"] .badge'), null, { timeout: 5000 }).then(() => true, () => false);
    check("a narrow screen made wide draws the conversation beside the lists, and it is read from then: its count is gone, and the icon's falls by that one", same(before, ["rail,side", "general,@mona", 2]) && read && same([await counted(page), await icon()], ["@mona", 1]), [before, await panes(page), await counted(page), await icon()]);
    await close();
}
{
    // A PAGE THAT COULD NOT START says so in place of the app: one sentence, drawn at any width, and it stays so
    // whatever is done to its window.
    // (The made-up layer always starts: here its start is the answer of a page that is not in Home.)
    const cannot = async (width, height) => {
        const phone = width <= 700 ? { hasTouch: true, isMobile: true } : {};
        const context = await browser.newContext({ ignoreHTTPSErrors: true, colorScheme: "light", viewport: { width, height }, deviceScaleFactor: 2, ...phone });
        const page = await context.newPage();
        const faults = [];
        page.on("pageerror", (e) => faults.push(String(e)));
        page.on("console", (m) => m.type() === "error" && faults.push(m.text()));
        await page.addInitScript(() => {
            let layer;
            Object.defineProperty(window, "TeamsData", { get: () => layer, set: (made) => (layer = Object.assign(made, { start: async () => ({ ask: false, sentence: "Teams opens inside Home." }) })) });
            // (Counts for the walk the changes of the window's width that were told to whoever listens for them.)
            window.__turned = 0;
            (window.__narrow = window.matchMedia("(max-width: 700px)")).addEventListener("change", () => window.__turned++);
        });
        await page.goto(`${base}/?appearance=light`);
        await page.waitForSelector("#app:not([aria-busy])");
        return { page, faults, close: () => context.close() };
    };
    // What a person sees of the sentence: its words as drawn, on how many lines, and whether all of it is inside the window.
    const sentence = (page) =>
        page.evaluate(() => {
            const p = document.querySelector("#cannot-start");
            const words = document.createRange();
            words.selectNodeContents(p);
            const lines = new Set([...words.getClientRects()].map((r) => Math.round(r.top))).size;
            const box = p.getBoundingClientRect();
            return [document.querySelector("#app").innerText.trim(), lines, box.width > 0 && box.left >= 0 && box.top >= 0 && box.right <= innerWidth && box.bottom <= innerHeight];
        });
    {
        const { page, close } = await cannot(390, 844);
        check("a page that cannot start says so on a narrow screen too: its sentence is drawn, on one line, inside the window", same(await sentence(page), ["Teams opens inside Home.", 1, true]), await sentence(page));
        await shot(page, "12-cannot-start-narrow");
        await close();
    }
    const { page, faults, close } = await cannot(1360, 860);
    check("on a wide window the sentence has the window's width: one line, not a column as wide as the strip of teams", same(await sentence(page), ["Teams opens inside Home.", 1, true]), await sentence(page));
    await shot(page, "12-cannot-start-wide");
    const said = () => page.evaluate(() => [document.querySelector("#app").innerText.trim(), document.querySelector("#app").children.length]);
    const before = await said();
    for (const [width, turned] of [[390, 1], [1360, 2]]) {
        await page.setViewportSize({ width, height: 860 });
        await page.waitForFunction((n) => window.__turned === n, turned, { timeout: 5000 }).catch(() => undefined);
        // (Whatever the page began at that change has run: the made-up layer answers at the next turn of the page's tasks.)
        for (let turn = 0; turn < 5; turn++) await page.evaluate(() => new Promise((done) => setTimeout(done, 0)));
    }
    check("a page that cannot start says so in place of the app, and made narrow and wide again it still says only that: nothing was read, nothing went wrong", same(before, ["Teams opens inside Home.", 1]) && same(await said(), before) && same(await wrong(page, faults), []), [before, await said(), await wrong(page, faults), await page.evaluate(() => window.__turned)]);
    await close();
}
{
    // (A wide window draws the conversation beside the lists: there it is read as it arrives.)
    const { page, close } = await open("light", 1360, 860);
    await page.evaluate(() => window.TeamsData.arrive("t1", "general", "mona", "@dan the call is moved to Thursday.", null, ["dan"]));
    const drawn = await page.waitForSelector(".main .line:has-text('the call is moved to Thursday.')", { timeout: 5000 }).then(() => true, () => false);
    check("on a wide window a mention that arrives in the conversation that is drawn is read: no count in the lists, and the icon's count is as before", drawn && same([await counted(page), await page.evaluate(() => window.TeamsData.badge().count)], ["@mona", 1]), [await counted(page), await page.evaluate(() => window.TeamsData.badge().count)]);
    await close();
}

// ---- wide, dark ----
{
    const { page, faults, close } = await open("dark", 1360, 860);
    await page.click('[data-conversation="dev"]');
    await page.waitForSelector(".main h2:text('# dev')");
    const bg = await page.evaluate(() => getComputedStyle(document.querySelector(".main")).backgroundColor);
    check("dark is drawn dark", bg === "rgb(23, 27, 26)", bg);
    await page.locator(".main .line", { hasText: "the invite page needs your look" }).locator(".thread-summary").click();
    await page.waitForSelector(".thread .day span");
    await shot(page, "02-wide-dark");
    check("nothing failed in the page", faults.length === 0, faults);
    await close();
}
{
    const { page, close } = await open("light", 1360, 860);
    const bg = await page.evaluate(() => getComputedStyle(document.querySelector(".main")).backgroundColor);
    check("light is drawn light", bg === "rgb(255, 255, 255)", bg);
    await close();
}

// ---- narrow: one pane at a time ----
{
    const { page, faults, close } = await open("light", 390, 844);
    const shown = () => page.evaluate(() => ["rail", "side", "main", "thread"].filter((c) => { const n = document.querySelector(`#app > .${c}`); return n && getComputedStyle(n).display !== "none"; }));
    check("narrow starts on the lists", (await shown()).join() === "rail,side", await shown());
    const small = await page.evaluate(() => [...document.querySelectorAll(".side li button, .tabs button")].filter((b) => b.getBoundingClientRect().height < 44).length);
    check("every row and tab is at least 44 high", small === 0, small);
    await shot(page, "03-narrow-lists");
    await page.tap('[data-conversation="dev"]');
    await page.waitForSelector(".main h2:text('# dev')");
    check("a conversation takes the whole screen", (await shown()).join() === "main", await shown());
    await shot(page, "03-narrow-conversation");
    const tapped = page.locator(".main .line", { hasText: "Release notes are drafted" });
    check("a message's buttons are out of the way until it is tapped", !(await tapped.locator(".actions").isVisible()), true);
    const below = () => page.locator(".main .line", { hasText: "the invite page needs your look" }).evaluate((n) => Math.round(n.getBoundingClientRect().top)).catch(() => null);
    const before = [await tapped.evaluate((n) => Math.round(n.getBoundingClientRect().bottom)), await below()];
    await tapped.locator("p").tap();
    check("showing them moves nothing on the page (a finger on its way to something else still lands on it)", JSON.stringify([await tapped.evaluate((n) => Math.round(n.getBoundingClientRect().bottom)), await below()]) === JSON.stringify(before), [before, await tapped.evaluate((n) => Math.round(n.getBoundingClientRect().bottom)), await below()]);
    check("tapped, its buttons are shown, each at least 44 across", (await tapped.locator(".actions").isVisible()) && (await tapped.locator(".actions button").evaluateAll((all) => all.every((b) => b.getBoundingClientRect().width >= 44 && b.getBoundingClientRect().height >= 44))), null);
    await shot(page, "03-narrow-message-buttons");
    // Everything a finger presses in a conversation is big enough for one, and nothing is off the screen.
    const fits = () => page.evaluate(() => ({ wide: document.documentElement.scrollWidth, screen: innerWidth, box: Math.round(document.querySelector(".main .composer").getBoundingClientRect().bottom), tall: innerHeight }));
    const smallOnes = (selector) => page.evaluate((selector) => [...document.querySelectorAll(selector)].filter((b) => b.getBoundingClientRect().width > 0 && (b.getBoundingClientRect().width < 44 || b.getBoundingClientRect().height < 44)).map((b) => `${b.getAttribute("aria-label") || b.textContent.trim().slice(0, 20)} ${Math.round(b.getBoundingClientRect().width)}x${Math.round(b.getBoundingClientRect().height)}`), selector);
    check("the conversation is no wider than the screen and its box is on it", (await fits()).wide <= 390 && (await fits()).box <= 844, await fits());
    check("Back, the people button, and the box's buttons are each at least 44 across", (await smallOnes(".main > header button, .main .tools button")).length === 0, await smallOnes(".main > header button, .main .tools button"));
    check("pictures are chosen from the phone's own pictures: the field takes pictures only", (await page.getAttribute('.main input[type="file"]', "accept")) === "image/png,image/jpeg,image/webp", null);
    await tapped.locator('button[aria-label="Add a reaction"]').first().tap();
    await page.waitForSelector(".emoji-picker");
    const picker = await page.evaluate(() => { const b = document.querySelector(".emoji-picker").getBoundingClientRect(); return { left: Math.round(b.left), right: Math.round(b.right), top: Math.round(b.top), bottom: Math.round(b.bottom) }; });
    check("the emoji list is wholly on the screen, each emoji at least 44 across", picker.left >= 0 && picker.right <= 390 && picker.top >= 0 && picker.bottom <= 844 && (await smallOnes(".emoji-picker button")).length === 0, [picker, await smallOnes(".emoji-picker button")]);
    await shot(page, "03-narrow-emoji");
    await page.locator(".emoji-picker button").first().tap();
    await page.waitForSelector(".emoji-picker", { state: "detached" });
    check("a tapped emoji is put on the message", await tapped.locator(".reaction.mine").first().waitFor({ timeout: 5000 }).then(() => true, () => false), null);
    await page.tap(".main .members");
    await page.waitForSelector(".card");
    const card = await page.evaluate(() => { const b = document.querySelector(".card").getBoundingClientRect(); return { left: Math.round(b.left), right: Math.round(b.right), top: Math.round(b.top), bottom: Math.round(b.bottom) }; });
    check("the channel's details are wholly on the screen, with a Close a finger can press", card.left >= 0 && card.right <= 390 && card.top >= 0 && card.bottom <= 844 && (await smallOnes('.card button[aria-label="Close"]')).length === 0, [card, await smallOnes('.card button[aria-label="Close"]')]);
    await page.waitForFunction(() => !["", "…"].includes(document.querySelector(".card .history .says").textContent));
    check("the details say only what there is to say: no \"null\", no \"undefined\"", !/\b(null|undefined|NaN)\b/.test(await page.innerText(".card")), await page.innerText(".card"));
    await shot(page, "03-narrow-details");
    await page.tap('.card button[aria-label="Close"]');
    await page.waitForSelector(".card", { state: "detached" });
    // A phone's keyboard: Return is a new line, the arrow sends.
    await page.tap(".main textarea");
    await page.type(".main textarea", "One line");
    await page.keyboard.press("Enter");
    await page.type(".main textarea", "and a second");
    check("on a phone's keyboard, Return makes a new line and sends nothing", (await page.inputValue(".main textarea")) === "One line\nand a second" && !(await texts(page, ".main .line p")).some((t) => t.includes("One line")), await page.inputValue(".main textarea"));
    await page.tap(".main .send");
    await page.waitForSelector(".main .line:has-text('and a second')");
    check("the arrow sends both lines as one message", (await page.inputValue(".main textarea")) === "", await page.inputValue(".main textarea"));
    await page.fill(".main textarea", "");
    await page.type(".main textarea", "@ja");
    await page.waitForSelector(".main .mentions:not([hidden]) li");
    await shot(page, "03-narrow-mention-list");
    await page.fill(".main textarea", "");
    await page.locator(".main .line", { hasText: "the invite page needs your look" }).locator(".thread-summary").tap();
    await page.waitForSelector(".thread .day span");
    check("a thread takes the whole screen", (await shown()).join() === "thread", await shown());
    await shot(page, "03-narrow-thread");
    await page.tap(".thread .back");
    check("Back returns to the conversation", (await shown()).join() === "main", await shown());
    await page.tap(".main .back");
    check("Back again returns to the lists", (await shown()).join() === "rail,side", await shown());
    check("nothing failed in the page", faults.length === 0, faults);
    await close();
}
{
    const { page, close } = await open("dark", 390, 844);
    await page.click('[data-conversation="dev"]');
    await page.waitForSelector(".main h2:text('# dev')");
    await shot(page, "03-narrow-dark");
    await close();
}

// ---- a refusal says a plain sentence; the machinery's words are under Details ----
{
    const { page, close } = await open("light", 1280, 860);
    await page.evaluate(() => {
        window.TeamsData.createTeam = () => Promise.reject(Object.assign(new Error("Teams cannot reach your keys in this browser yet."), { detail: "this browser keeps your vault apart from this page: your key in this app cannot be used here" }));
        window.TeamsPage.createTeam();
    });
    await page.fill('.card input[name="team"]', "Probe");
    await page.click(".card .primary");
    await page.waitForSelector(".card .problem details");
    const shown = await page.evaluate(() => ({ says: document.querySelector(".card .problem").firstChild.textContent, open: document.querySelector(".card .problem details").open, visible: document.querySelector(".card .problem details p").checkVisibility({ contentVisibilityAuto: true, visibilityProperty: true }) && document.querySelector(".card .problem").innerText.includes("vault") }));
    check("a refusal about keys says one plain sentence, and the machinery's words are not shown", shown.says === "Teams cannot reach your keys in this browser yet." && !shown.open && !shown.visible, shown);
    await page.click(".card .problem summary");
    check("they are there under Details", (await page.locator(".card .problem details p").innerText()).includes("keeps your vault apart"), null);
    await shot(page, "11-refusal-details");
    await close();
}

// ---- on a phone's home screen ----
{
    const { page, close } = await open("light", 390, 844);
    const seen = await page.evaluate(async () => {
        const touch = document.querySelector('link[rel="apple-touch-icon"]');
        const icon = touch ? await fetch(touch.href) : null;
        const manifest = await (await fetch(document.querySelector('link[rel="manifest"]').href)).json();
        const sizes = [];
        for (const one of manifest.icons.filter((i) => i.type === "image/png")) {
            const answer = await fetch(one.src);
            const picture = answer.ok ? await createImageBitmap(await answer.blob()) : null;
            sizes.push(picture ? `${picture.width}x${picture.height}` : `no ${one.src}`);
        }
        const drawn = icon && icon.ok ? await createImageBitmap(await icon.blob()) : null;
        return { touch: drawn ? `${drawn.width}x${drawn.height} ${icon.headers.get("content-type")}` : "none", sizes, display: manifest.display, fit: document.querySelector('meta[name="viewport"]').content.includes("viewport-fit=cover") };
    });
    check("the page names a 180 PNG for an iPhone's home screen, and its manifest a 192 and a 512 PNG that are those sizes", seen.touch === "180x180 image/png" && seen.sizes.join() === "192x192,512x512" && seen.display === "standalone" && seen.fit, seen);
    await close();
}

// ---- what arrives never takes away what the person is typing ----
{
    const { page, faults, close } = await open("light", 1280, 860);
    await page.click('[data-conversation="dev"]');
    await page.waitForSelector(".main h2:text('# dev')");
    const arrive = (text, parent) => page.evaluate(([text, parent]) => window.TeamsData.arrive("t1", "dev", "mona", text, parent), [text, parent ?? null]);
    const box = (where) => page.evaluate((where) => {
        const field = document.querySelector(`${where} textarea`);
        return { words: field.value, caret: field.selectionStart, focused: document.activeElement === field, same: field.__walk === true };
    }, where);
    const mark = (where) => page.evaluate((where) => void (document.querySelector(`${where} textarea`).__walk = true), where);
    const field = page.locator(".main textarea");
    await field.click();
    await field.pressSequentially("Half a sentence");
    for (let i = 0; i < 8; i++) await field.press("ArrowLeft");
    await mark(".main");
    await page.evaluate(() => void (document.querySelector(".main .lines .line").__walk = true));
    await arrive("Arrived while you were typing.");
    await page.waitForSelector(".main .line:has-text('Arrived while you were typing.')");
    let now = await box(".main");
    check("a message that arrives leaves the box being typed in as it is: its words, its caret, its focus, the same box", now.words === "Half a sentence" && now.caret === 7 && now.focused && now.same, now);
    check("and the lines that were there are the same lines (words selected in one, a picture already loaded, stay)", await page.evaluate(() => document.querySelector(".main .lines .line").__walk === true), null);
    await field.pressSequentially("X");
    check("and what is typed next goes where the caret was", (await box(".main")).words === "Half a Xsentence", await box(".main"));
    await page.evaluate(() => window.TeamsPage && document.dispatchEvent(new Event("visibilitychange")));
    // A just-opened conversation: what was left unsent there is read a moment after its box is shown.
    await page.evaluate(() => {
        const draft = window.TeamsData.draft;
        window.TeamsData.draft = (...where) => new Promise((done) => (window.__late = () => ((window.TeamsData.draft = draft), done("What was left unsent"))));
    });
    await page.click('[data-conversation="general"]');
    await page.waitForSelector(".main h2:text('# general')");
    await page.locator(".main textarea").pressSequentially("Typed in the first moment");
    await page.evaluate(() => window.__late());
    await page.waitForTimeout(100);
    check("what is typed in a conversation's first moment is not replaced by what was left unsent there, read late", (await box(".main")).words === "Typed in the first moment", await box(".main"));
    await page.locator(".main textarea").fill("");
    await page.click('[data-conversation="dev"]');
    await page.waitForSelector(".main h2:text('# dev')");
    // The list of names under an @, and a picture waiting to be sent.
    await field.fill("");
    await field.pressSequentially("@ja");
    await page.waitForSelector(".main .mentions:not([hidden]) li");
    await page.setInputFiles('.main input[type="file"]', { name: "dot.png", mimeType: "image/png", buffer: Buffer.from("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==", "base64") });
    await page.waitForSelector(".main .chip");
    await arrive("And another.");
    await page.waitForSelector(".main .line:has-text('And another.')");
    check("the list of names that was open stays open, and the picture waiting to be sent stays", (await page.locator(".main .mentions:not([hidden]) li").count()) > 0 && (await page.locator(".main .chip").count()) === 1 && (await box(".main")).words === "@ja", [await page.locator(".main .mentions").getAttribute("hidden"), await page.locator(".main .chip").count(), await box(".main")]);
    await field.fill("");
    // The emoji list.
    await page.click('.main .composer button[aria-label="Add an emoji"]');
    await page.waitForSelector(".emoji-picker");
    await arrive("A third.");
    await page.waitForSelector(".main .line:has-text('A third.')");
    check("an emoji list that was open stays open", (await page.locator(".emoji-picker").count()) === 1, null);
    await page.keyboard.press("Escape");
    await page.waitForSelector(".emoji-picker", { state: "detached" });
    // How far the person scrolled.
    const scroll = () => page.evaluate(() => { const l = document.querySelector(".main .lines"); return { top: l.scrollTop, bottom: l.scrollHeight - l.scrollTop - l.clientHeight }; });
    check("at the newest line, the page follows what arrives", (await scroll()).bottom < 4, await scroll());
    await page.evaluate(() => (document.querySelector(".main .lines").scrollTop = 40));
    await arrive("While you were reading further up.");
    await page.waitForSelector(".main .line:has-text('While you were reading further up.')");
    check("scrolled up to read, the person stays where they were", (await scroll()).top === 40, await scroll());
    // The box of a thread.
    await page.locator(".main .line", { hasText: "Arrived while you were typing." }).hover();
    await page.locator(".main .line", { hasText: "Arrived while you were typing." }).locator('button[aria-label="Reply in a thread"]').click();
    await page.waitForSelector(".thread textarea");
    const root = await page.locator(".main .line", { hasText: "Arrived while you were typing." }).getAttribute("data-line");
    const reply = page.locator(".thread textarea");
    await page.check(".thread #also");
    await reply.click();
    await reply.pressSequentially("Half an answer");
    for (let i = 0; i < 6; i++) await reply.press("ArrowLeft");
    await mark(".thread");
    await arrive("An answer that arrives.", root);
    await page.waitForSelector(".thread .line:has-text('An answer that arrives.')");
    now = await box(".thread");
    check("an answer that arrives in the thread leaves its box as it is, and the choice to also send to the channel", now.words === "Half an answer" && now.caret === 8 && now.focused && now.same && (await page.isChecked(".thread #also")), [now, await page.isChecked(".thread #also")]);
    check("nothing failed in the page", faults.length === 0, faults);
    await close();
}

// ---- how long a conversation keeps its messages: the page's clock is moved, the page is not given a shorter limit ----
{
    const { page, faults, close } = await open("light", 1280, 860, "", true);
    const openDetails = async () => {
        await page.click(".main .members");
        await page.waitForSelector(".card .history .says:not(:text('…'))");
    };
    const leaveAndComeBack = async (conversation) => {
        await page.click('[data-conversation="general"]');
        await page.waitForSelector(".main h2:text('# general')");
        await page.click(`[data-conversation="${conversation}"]`);
        await page.waitForSelector(`.main h2:text('# ${conversation}')`);
    };
    const words = () => texts(page, ".main .lines > .line p");
    await page.click('[data-conversation="dev"]');
    await page.waitForSelector(".main h2:text('# dev')");
    await page.fill(".main textarea", "Mine, before the limit.");
    await page.press(".main textarea", "Enter");
    await page.waitForSelector(".main .line:has-text('Mine, before the limit.')");
    const before = await words();
    await openDetails();
    check("a channel's details say how long its messages are kept, and somebody who may change it can", (await page.locator(".card .history .says").innerText()) === "Messages are kept forever." && (await page.locator('.card select[name="keep"] option').allInnerTexts()).join() === "Forever,1 year,90 days,30 days,7 days,1 day", await page.locator(".card .history").innerText());
    check("the details say what the person's own messages there take", /^Your messages here use about \d+ (bytes|KB) of your storage/.test(await page.locator(".card .storage").innerText()), await page.locator(".card .storage").innerText());
    await shot(page, "09-history-details");
    await page.selectOption('.card select[name="keep"]', "7");
    await page.waitForSelector(".card .warning");
    check("a shorter time is asked once more, in words that say it cannot be undone", (await page.locator(".card .warning").innerText()) === "Messages older than 7 days will be removed for everyone. This cannot be undone.", await page.locator(".card .warning").innerText());
    await shot(page, "09b-history-confirm");
    await page.click(".card .history .quiet");
    check("Cancel changes nothing", (await page.locator(".card .history .says").innerText()) === "Messages are kept forever." && (await page.locator('.card select[name="keep"]').inputValue()) === "0", await page.locator(".card .history").innerText());
    await page.selectOption('.card select[name="keep"]', "7");
    await page.click("#remove-older");
    await page.waitForSelector("#notice");
    check("confirmed, it says what holds now", (await page.locator("#notice").innerText()) === "Messages older than 7 days are removed", await page.locator("#notice").innerText());
    await page.waitForSelector(".main .event");
    check("the change is a line in the channel, and nothing three days old is gone", /set history to 7 days$/.test(await page.locator(".main .event").innerText()) && (await words()).join("|") === before.join("|"), [await texts(page, ".main .event"), await words()]);
    await shot(page, "09c-history-set");

    // Eight days later.
    await page.clock.fastForward(8 * 24 * 60 * 60 * 1000);
    await leaveAndComeBack("dev");
    check("eight days later nothing older than seven days is shown, whoever wrote it", (await words()).length === 0 && (await page.locator(".main .event").count()) === 0, [await words(), await texts(page, ".main .event")]);
    await page.fill(".main textarea", "After the limit.");
    await page.press(".main textarea", "Enter");
    await page.waitForSelector(".main .line:has-text('After the limit.')");
    await openDetails();
    const free = page.locator("#free-space");
    check("the details offer to free the space of the person's own messages past the limit", /^Free up space: \d+ messages? past the limit$/.test(await free.innerText().catch(() => "")), await page.locator(".card .history").innerText());
    await shot(page, "09d-history-free");
    await free.click();
    await page.waitForSelector("#notice:has-text('Freed about')");
    await openDetails();
    check("once freed there is nothing more to free", (await page.locator("#free-space").count()) === 0 && (await page.locator(".card .history .says").innerText()) === "Messages older than 7 days are removed.", await page.locator(".card .history").innerText());

    // Longer again: not asked twice, and nothing comes back.
    await page.selectOption('.card select[name="keep"]', "0");
    await page.waitForSelector("#notice:has-text('kept forever')");
    await leaveAndComeBack("dev");
    check("a longer time is set without another question and brings nothing back", (await words()).join("|") === "After the limit." && /set history to forever$/.test((await texts(page, ".main .event")).join()), [await words(), await texts(page, ".main .event")]);

    // Somebody else's channel: said, not changed.
    await page.click('.rail [data-team="t2"]');
    await page.waitForFunction(() => document.querySelector(".side h1").textContent === "Garden Club");
    await page.click('[data-conversation="general"]');
    await openDetails();
    check("where the person may not change it, the details say who can and offer no control", (await page.locator('.card select[name="keep"]').count()) === 0 && /can change this\.$/.test(await page.locator(".card .history small").innerText()), await page.locator(".card .history").innerText());
    await page.click('.card button[aria-label="Close"]');

    // Chosen when a channel is made.
    await page.click('.rail [data-team="t1"]');
    await page.waitForFunction(() => document.querySelector(".side h1").textContent === "Fractally");
    await page.click(".side .channels .add");
    await page.fill('.card input[name="channel"]', "short-lived");
    check("making a channel, History is there and closed", (await page.locator(".card details.more").count()) === 1 && !(await page.locator('.card details.more select[name="keep"]').isVisible()), null);
    await page.click(".card details.more summary");
    await page.selectOption('.card details.more select[name="keep"]', "1");
    await page.click(".card .primary");
    await page.waitForSelector(".main h2:text('# short-lived')");
    await openDetails();
    check("a channel made with a limit has it", (await page.locator(".card .history .says").innerText()) === "Messages older than 1 day are removed.", await page.locator(".card .history").innerText());
    check("nothing failed in the page", faults.length === 0, faults);
    await close();
}

await browser.close();
console.log(failed ? `${failed} step(s) FAILED` : "every step ok");
process.exit(failed ? 1 : 0);
