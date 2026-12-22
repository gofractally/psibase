// welcome-shots.mjs: PICTURES OF THE MOCK OF THE APP'S FIRST PAGE (mock-dist/welcome-mock.html, built by
// `yarn mock:welcome`), opened from disk in a headless browser: no node, no network. Each state at a desk's width,
// dark, and at a phone's, light:
//   none, none with an "i" open (and with all four), the making form (empty, with a name, with two owners, with a
//   name the person has, with a name they cannot pay and one they can, a short one they can, and one they cannot at
//   1 psi; with the guide of the "?" at the price open), "A separate account" (the second way, from the link under
//   the form), an account made, two of the person's own, own and shared with things waiting (and with the strip's "i"
//   open), one being made (and two), one refused, unread, loading, "How it works" (and with a card's "i" open), the
//   long text behind it
// and for each it says the smallest control it found (a RED under 44 px), whether anything is wider than the
// window, and how many primary actions there are (a RED over one).
//
// IT PRESSES WHAT A PERSON WOULD, AND ONLY WHAT IS IN THE WINDOW WHEN IT IS PRESSED (a RED where it is not): New
// account, the name typed key by key (the price changes with it; a capital typed in its middle stays where it was
// typed), Create account, and then the list at once with
// the row being made, a second New account while the first is on its way, the row made; Add owner and an owner
// removed again; the "?" at the price (by a press, and from the keyboard); the link under the form to "A separate
// account", its Continue and the way back; Edit and Remove of a refused one; a row, Accept, Refresh, every "i" of
// the welcome, "How it works", a card's "i", the link to the long text, and the ways back.
// (Two controls stand under the list: there the walk first scrolls down to them, as a person reading down does.)
// It waits for what the page shows and on no clock.
//
// AT EACH PICTURE IT ALSO SAYS WHETHER EVERY TEXT FIELD IN SIGHT IS NOBODY'S SIGN-IN to the engine that drew it
// (`loud`, below): what the library has such a field say, no `name`, none of a password manager's words. THE LIST A
// PASSWORD MANAGER DRAWS IS NOT SOMETHING A HEADLESS ENGINE HAS (Playwright's WebKit is not Safari, and has no
// password manager): what is held is what a manager reads.
//
// AND AT EACH PICTURE: that nothing drawn, the mock's own strip and notes too, is said in the words the people
// who build this use among themselves (src/plain-words.ts, the one list).
//
// AT "HOW IT WORKS" IT HOLDS, as this engine drew it in this scheme: that each case is shown as its row (and the
// account apart as none: a box of its own, its outline broken), that a
// case's row looks as the list's own row does (part by part: sizes, letters, colours), that each card's drawing,
// band and words stand out from their ground (the contrast it measured), and that nothing there is running text.
//
//   PLAYWRIGHT_CORE=<a directory that holds node_modules/playwright-core> SHOTS=<folder for the pictures>
//       [ENGINE=chromium|webkit] [MOCK=<the built page, where it is not mock-dist's>] node e2e/welcome-shots.mjs
// It ends "all held" or "<n> failed".
import fs from "node:fs";
import path from "node:path";
import { createRequire } from "node:module";
import { fileURLToPath, pathToFileURL } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const mock = process.env.MOCK ?? path.join(here, "../mock-dist/welcome-mock.html");
const shots = process.env.SHOTS;
if (!shots || !fs.existsSync(mock)) {
    console.error(`not started: ${shots ? "the mock is not built (yarn mock:welcome)" : "SHOTS is not set"} (see the top of this file)`);
    process.exit(2);
}
const pw = createRequire(process.env.PLAYWRIGHT_CORE ? path.join(process.env.PLAYWRIGHT_CORE, "/") : path.join(process.cwd(), "/"))("playwright-core");
const engine = process.env.ENGINE === "webkit" ? "webkit" : "chromium";
fs.mkdirSync(shots, { recursive: true });
// The words a person does not have (how the people who build this talk among themselves): the one list.
const { notAPersonsWord, wordsDrawn } = await import("../src/plain-words.ts");
// What a field that is nobody's sign-in says, and the words a password manager reads: the library's own source.
const { QUIET_ATTRIBUTES, WORDS_A_MANAGER_READS } = await import("../../../../../user/CommonApi/common/packages/common-lib/src/quiet-field.ts");

let failed = 0;
const browser = await pw[engine].launch({ headless: true });
for (const [width, height, scheme] of [[1280, 800, "dark"], [390, 844, "light"]]) {
    const context = await browser.newContext({ viewport: { width, height }, colorScheme: scheme, deviceScaleFactor: 2 });
    // (From disk and nowhere else: anything the page asked of a network would be a fault of the mock.)
    const asked = [];
    await context.route(/^https?:/, (route) => (asked.push(route.request().url()), route.abort()));
    const page = await context.newPage();
    const errors = [];
    page.on("pageerror", (e) => errors.push(String(e)));
    const held = (ok, what) => {
        if (!ok) failed++;
        console.log(ok ? "ok  " : "FAIL", `${width} ${scheme}: ${what}`);
    };
    // EVERY TEXT FIELD IN SIGHT IS NOBODY'S SIGN-IN, as this engine has it: what the library has such a field say (its
    // attributes), no `name`, none of a manager's words in its id, its placeholder or what labels it, and the rule
    // that keeps Safari's own two buttons out of it among the page's styles.
    const loud = () =>
        page.evaluate(
            ({ attributes, words }) => {
                const reads = new RegExp(words, "i");
                const faults = [];
                const fields = [...document.querySelectorAll("#page input, #page textarea")].filter((field) => !["checkbox", "radio", "file", "hidden"].includes(field.getAttribute("type") ?? "text"));
                for (const field of fields) {
                    const what = field.id || field.tagName;
                    for (const [name, value] of Object.entries(attributes)) if (field.getAttribute(name) !== value) faults.push(`${what}: ${name} is ${field.getAttribute(name)}`);
                    if (field.hasAttribute("name")) faults.push(`${what}: has a name`);
                    if (field.type !== "text") faults.push(`${what}: is of type ${field.type}`);
                    const said = { id: field.id, placeholder: field.placeholder, "aria-label": field.getAttribute("aria-label") ?? "", title: field.title, label: [...(field.labels ?? [])].map((label) => label.textContent).join(" ") };
                    for (const [where, text] of Object.entries(said)) if (reads.test(text)) faults.push(`${what}: its ${where} says "${text}"`);
                    if (!said["aria-label"].trim()) faults.push(`${what}: nothing is said to a screen reader`);
                    if (!field.placeholder) faults.push(`${what}: no example`);
                }
                const rules = [...document.styleSheets].flatMap((sheet) => [...sheet.cssRules]).map((rule) => rule.selectorText ?? "");
                for (const button of ["credentials-auto-fill-button", "contacts-auto-fill-button"]) if (fields.length && !rules.some((selector) => selector.includes(`input[data-form-type="other"]::-webkit-${button}`))) faults.push(`no style rule keeps Safari's ${button} out of a field`);
                return { faults, fields: fields.length };
            },
            { attributes: QUIET_ATTRIBUTES, words: WORDS_A_MANAGER_READS.source },
        );
    /** A picture, and what is held at each. It answers how many text fields were in sight. */
    const shot = async (name) => {
        const file = path.join(shots, `welcome-${name}-${width}-${scheme}${engine === "webkit" ? "-webkit" : ""}.png`);
        await page.screenshot({ path: file, fullPage: true });
        // Every control of the page in sight is 44 by 44 at the least (a field: its box), and nothing is wider than the window.
        const small = await page.evaluate(() =>
            [...document.querySelectorAll("#page button, #page a, #page input, #page summary")]
                .map((c) => ({ id: c.id || c.className || c.tagName, box: (c.tagName === "INPUT" ? (c.closest(".name-field") ?? c) : c).getBoundingClientRect() }))
                .filter((c) => c.box.width && (c.box.width < 43.5 || c.box.height < 43.5 || c.box.right > window.innerWidth + 0.5))
                .map((c) => `${c.id} ${Math.round(c.box.width)}x${Math.round(c.box.height)}`),
        );
        const wide = await page.evaluate(() => document.documentElement.scrollWidth > window.innerWidth);
        const primary = await page.locator("#page .primary").count();
        const read = await loud();
        // Nothing drawn, the mock's own strip and notes too and what an "i" would open, is said in words a person does not
        // have (piece by piece: `wordsDrawn`, the same reading as the unit tests').
        const jargon = notAPersonsWord(await page.evaluate(wordsDrawn, await page.locator("body").elementHandle()));
        const ok = !small.length && !wide && primary <= 1 && !read.faults.length && !jargon;
        if (!ok) failed++;
        console.log(ok ? "ok  " : "FAIL", path.basename(file), small.length ? `too small or out of the window: ${small.join(", ")}` : "", wide ? "wider than the window" : "", primary > 1 ? `${primary} primary actions` : "", read.faults.length ? `a field a password manager would read as a sign-in's: ${read.faults.join("; ")}` : "", jargon ? `a word a person does not have: "${jargon}"` : "");
        return read.fields;
    };
    const open = async (show, rest = "") => {
        // (A fragment alone does not load the page anew: a blank page first.)
        await page.goto("about:blank");
        await page.goto(`${pathToFileURL(mock).href}?show=${show}${rest}`);
    };
    /** Whether all of it is in the window as it stands: what a person can see without scrolling. */
    const inView = (selector) =>
        page.locator(selector).evaluate((node) => {
            const box = node.getBoundingClientRect();
            // (To half a pixel, as the sizes are held: an engine scrolls a thing to the window's edge in parts of a pixel.)
            return box.width > 0 && box.height > 0 && box.top >= -0.5 && box.left >= -0.5 && box.bottom <= window.innerHeight + 0.5 && box.right <= window.innerWidth + 0.5;
        });
    /** A press of what a person sees: a RED where it is not in the window when it is pressed. */
    const press = async (selector, what) => {
        if (!(await inView(selector))) held(false, `${what} is in the window when it is pressed`);
        await page.locator(selector).click();
    };
    /** The same, for what stands under the list: a person reading down scrolls to it. */
    const pressBelow = async (selector, what) => {
        await page.locator(selector).scrollIntoViewIfNeeded();
        await press(selector, what);
    };
    /** How a row's parts look as this engine drew them: their sizes, letters and colours (not where the row stands). */
    const lookOf = (selector) =>
        page.locator(selector).evaluate((row) => {
            const look = (part, ...names) => {
                const drawn = row.querySelector(part);
                const style = getComputedStyle(drawn);
                const box = drawn.getBoundingClientRect();
                return [`${Math.round(box.height)} high`, ...names.map((name) => style[name])].join(" ");
            };
            const list = getComputedStyle(row.closest("ul"));
            return {
                picture: look(".avatar", "width", "backgroundColor", "color", "fontSize", "fontWeight", "borderRadius"),
                name: look(".account-name", "fontSize", "fontWeight", "color"),
                runs: look(".chip.count", "fontSize", "fontWeight", "color", "backgroundColor", "borderTopColor", "borderRadius"),
                waits: look(".wait", "fontSize", "fontWeight", "color", "backgroundColor", "borderRadius"),
                box: [list.backgroundColor, list.borderTopColor, list.borderRadius, list.paddingLeft].join(" "),
            };
        });
    /** Typed key by key into the name, as a person types: what the price says after each key. */
    const typeName = async (typed) => {
        await press("#handle", "the name");
        const figures = [];
        for (const key of typed) {
            await page.keyboard.type(key);
            figures.push(await page.locator("#price-figure").textContent());
        }
        return figures;
    };
    const hash = () => page.evaluate(() => window.location.hash);
    const rows = () => page.locator("#accounts [data-account]").evaluateAll((all) => all.map((row) => `${row.dataset.account} ${row.dataset.state}`));
    const runs = (account) => page.locator(`#accounts [data-account="${account}"] [data-runs]`).textContent();
    const owners = () => page.locator("#owners [data-owner]").evaluateAll((all) => all.map((one) => one.dataset.owner));
    const bars = () => page.locator('#accounts [role="progressbar"]').evaluateAll((all) => all.map((bar) => bar.getAttribute("aria-label")));

    // NONE YET: the welcome is the page. An "i" opens its two sentences, and closes them.
    await open("none");
    await page.waitForSelector('#page[data-at="none"] #welcome.welcome');
    held((await page.locator("#list, #invites").count()) === 0, "with no account yet, no list is drawn");
    held((await page.locator("#welcome h1").textContent()) === "More accounts", "the welcome starts from more accounts, not from shared ones");
    await shot("none");
    await press("#info-own", 'the "i" of the first point');
    await page.waitForSelector("#more-own");
    held((await page.locator(".more").count()) === 1, 'one "i" opens its own sentences and no other');
    await shot("none-info");
    await press("#info-own", 'the "i" of the first point');
    held((await page.locator(".more").count()) === 0, 'the "i" closes them again');

    // NEW ACCOUNT, THE PLAIN CASE: a name and nothing more. The price changes with each key.
    await press("#new", "New account");
    await page.waitForSelector("#new-account #handle");
    held(
        (await owners()).join() === "alice1" && (await page.locator('#owners [data-owner="alice1"] button').count()) === 0 && (await page.locator('#owners [data-owner="alice1"]').innerText()).includes("You"),
        "the Owners are there from the start, and the one row is the maker: You, with no remove",
    );
    held((await page.locator("#needed, #add-owner").count()) === 0 && (await page.locator("#owners #more-owners").innerText()).trim() === "Add owner", "the way to add another is in that group and says Add owner; nothing of approvals");
    held(await page.locator("#create").isDisabled(), "Create account is off with no name");
    held(!/\d of \d|approv/i.test(await page.locator("#new-account").innerText()), "nothing of the plain case reads as several people's");
    held((await shot("form")) === 1, "the plain case has one text field, and it is nobody's sign-in");
    const figures = await typeName("Rent Fund 9");
    held((await page.locator("#handle").inputValue()) === "rent-fund-9", `what is typed is made a name as it is typed: ${await page.locator("#handle").inputValue()}`);
    held(new Set(figures).size > 4 && figures[0] !== figures.at(-1), `the price changes as the name is typed: ${figures.join(" | ")}`);
    held(/^[\d,]+(\.\d+)?$/.test(figures[0]) && figures[0].includes(","), `a large figure has its thousands commas: ${figures[0]}`);
    held((await page.locator("#price .cost").innerText()).endsWith("psi") && (await page.locator("#price img.coin").count()) === 1, "the token is its coin and its name");
    held(await page.locator("#create").isEnabled(), "Create account is on with a name that fits and can be paid");
    // The person goes back two characters and types a capital there: it is taken small where they typed it, and the
    // next key lands after it (the caret is not sent to the end). Then they take both out again.
    await page.keyboard.press("ArrowLeft");
    await page.keyboard.press("ArrowLeft");
    await page.keyboard.type("Xy");
    held((await page.locator("#handle").inputValue()) === "rent-fundxy-9", `a capital typed in the middle is its small letter, and typing goes on where the person is: ${await page.locator("#handle").inputValue()}`);
    await page.keyboard.press("Backspace");
    await page.keyboard.press("Backspace");
    held((await page.locator("#handle").inputValue()) === "rent-fund-9" && (await page.locator("#handle").evaluate((field) => field.selectionStart)) === 9, "taken out again, the name is as it was and the caret is where the person was");
    await page.waitForFunction(() => document.querySelector("#price")?.getAttribute("aria-busy") === "false");
    await shot("form-named");
    // THE "?" BESIDE THE PRICE: a small guide of names with what each costs, dearest first; the keyboard closes it.
    await press("#price-help", 'the "?" beside the price');
    await page.waitForSelector("#price-guide [data-example]");
    const costs = await page.locator("#price-guide [data-example]").evaluateAll((all) => all.map((line) => `${line.querySelector(".account-name").textContent} ${line.querySelector(".cost")?.textContent.trim() ?? "?"}`));
    const dear = costs.map((line) => Number(line.split(" ")[1].replace(/,/g, "")));
    held(costs.length === 4 && dear.every((cost, at) => cost > 0 && (!at || cost <= dear[at - 1])) && dear[0] > 100 * dear[3] && costs.every((line) => line.endsWith(" psi")), `the guide's names each have what they cost, dearest first: ${costs.join(" | ")}`);
    held((await inView("#price-guide")) && (await inView("#price-help")), "the guide is in the window where it opens, and so is its “?”");
    await shot("form-price-guide");
    const closed = async () => (await page.locator("#price-guide").count()) === 0 && (await page.locator("#price-help").getAttribute("aria-expanded")) === "false";
    await press("#price-help", 'the "?" again');
    held(await closed(), "the same press closes it again");
    // FROM THE KEYBOARD: with the "?" the one the keyboard is at, Enter opens the guide and the person stays at the
    // "?"; Enter closes it. (The walk puts the keyboard there itself: which key reaches a button is an engine's own
    // setting, and a press with a pointer leaves the keyboard elsewhere in WebKit.)
    await page.locator("#price-help").focus();
    await page.keyboard.press("Enter");
    await page.waitForSelector("#price-guide [data-example]");
    held(await page.locator("#price-help").evaluate((help) => document.activeElement === help), "opened from the keyboard, the “?” keeps the person's place");
    await page.keyboard.press("Enter");
    held(await closed(), "and the keyboard closes it again");

    // CREATE ACCOUNT: back on the list at once, the row being made; then made.
    await press("#create", "Create account");
    await page.waitForSelector('#accounts div[data-account="rent-fund-9"][data-state="making"]');
    held((await hash()) === "" && (await page.locator("#new-account").count()) === 0, "after Create account the person is on the list");
    held((await bars()).join() === "Creating @rent-fund-9", "the row that is being made has its bar");
    held(await inView('#accounts [data-account="rent-fund-9"]'), "the row that is being made is in the window");
    await page.waitForSelector('#accounts a[data-account="rent-fund-9"][data-state="made"]');
    held((await runs("rent-fund-9")) === "Only you" && (await bars()).length === 0, "made, it reads Only you, leads to the account, and has no bar");
    await shot("made");

    // TWO OF THE PERSON'S OWN: "Only you", and nothing of approvals or of people.
    await open("own");
    await page.waitForSelector('#page[data-at="some"] #accounts');
    held((await rows()).join() === "savings2 made,shop4 made", `the person's own accounts: ${await rows()}`);
    held((await runs("savings2")) === "Only you" && (await runs("shop4")) === "Only you", "each reads Only you");
    held(!/\d of \d|approv/i.test(await page.locator("#list").innerText()) && (await page.locator("#list .face, #list .wait").count()) === 0, "no number of approvals, no word of approving, nobody's face");
    await shot("own");
    await press('#accounts [data-account="savings2"]', "the row of savings2");
    await page.waitForSelector("#mock-note");
    held((await hash()) === "#/savings2/people", "a row leads to the account's own page");
    await press("#back", "the way back");
    await page.waitForSelector("#accounts");

    // ADD OWNER: the added one joins the Owners, and only then the approvals needed; folded away again with the last of them removed.
    await press("#new", "New account");
    await page.waitForSelector("#new-account #handle");
    await typeName("Our Team 12");
    await press("#more-owners", "Add owner");
    await page.waitForSelector("#add-owner");
    await page.keyboard.type("Bob2");
    held((await page.locator("#add-owner").inputValue()) === "bob2", "an owner's name is made a name as it is typed");
    held((await page.locator("#create").isDisabled()) && (await page.locator("#why-off").textContent()) === "@bob2 is not added yet.", "Create account is off while somebody is typed and not added, and says so");
    await press("#add", "Add");
    await page.waitForSelector('#owners [data-owner="bob2"]');
    held((await owners()).join() === "alice1,bob2" && (await page.locator('#owners [data-owner="bob2"] button').count()) === 1, "somebody added is the next row of the same Owners, with a remove");
    held((await page.locator("#owners #needed-count").textContent()) === "2 of 2", "with two owners the group has the approvals needed");
    held((await shot("form-owners")) === 2, "with somebody added there are two text fields, and each is nobody's sign-in");
    await press('[data-owner="bob2"] button', "the remove of bob2");
    await page.waitForSelector("#more-owners");
    held((await owners()).join() === "alice1" && (await page.locator("#needed, #add-owner").count()) === 0, "with the last added one removed, the maker is the one owner again and the approvals are folded away");

    // A NAME THE PERSON HAS: off, with the reason.
    await page.locator("#handle").fill("savings2");
    held((await page.locator("#create").isDisabled()) && (await page.locator("#why-off").textContent()) === "You already have @savings2.", "Create account is off for a name the person has, and says so");
    await shot("form-yours");

    // WHAT A NAME COSTS, by address: one the person cannot pay (what they have is said at the price), and one they can.
    await open("own", "&name=shop#new");
    await page.waitForSelector('#price[data-short="true"]');
    held((await page.locator("#create").isDisabled()) && (await page.locator("#why-off").textContent()) === "You have 1,000 psi", `a name that costs more than the person has: ${(await page.locator("#price").innerText()).replace(/\s+/g, " ")}`);
    await shot("form-price-short");
    await open("own", "&name=weekend-trip#new");
    await page.waitForSelector('#price[data-short="false"]');
    held((await page.locator("#why-off").count()) === 0 && (await page.locator("#create").isEnabled()), `a name the person can pay: ${(await page.locator("#price").innerText()).replace(/\s+/g, " ")}`);
    await shot("form-price");
    // A short name the person can pay: nothing under the name but its price, and it can be made.
    await open("own", "&name=bobby#new");
    await page.waitForSelector('#price[data-short="false"]');
    const under = (await page.locator("#handle-facts").innerText()).replace(/\s+/g, " ").trim();
    held((await page.locator("#new-account .marks, #new-account ul, #new-account li").count()) === 0 && /^(Price )?[\d,.]+ psi( \?)?$/.test(under), `no list of what a name must be stands under the name, only what it costs: "${under}"`);
    held((await page.locator("#create").isEnabled()) && (await page.locator("#why-off").count()) === 0, `a short name the person can pay can be made: ${(await page.locator("#price").innerText()).replace(/\s+/g, " ")}`);
    await shot("form-short");
    // And a name that fits, which the person cannot pay (here they have 1 psi): the price alone puts the press off.
    await open("own", "&has=1&name=weekend-trip#new");
    await page.waitForSelector('#price[data-short="true"]');
    held(
        (await page.locator("#why-off").textContent()) === "You have 1 psi" && (await page.locator("#create").isDisabled()),
        "a name that fits and costs more than the person has: Create account is off, and what they have is said at the button",
    );
    await shot("form-price-alone");

    // OWN AND SHARED, WITH THINGS WAITING: an invitation, counts, and the strip's "i".
    await open("mixed");
    await page.waitForSelector('[data-invite="bakery5"]');
    held((await rows()).join() === "savings2 made,team7 made,shop4 made,garden2 made,book-club9 made", `the accounts are in the order handed over: ${await rows()}`);
    const said = await page.locator("#accounts [data-account]").evaluateAll((all) => all.map((row) => `${row.dataset.account}: ${row.querySelector("[data-runs]").dataset.runs} ${[...row.querySelectorAll(".wait")].map((one) => one.textContent).join(", ")}`.trim()));
    held(said.join("; ") === "savings2: you; team7: some 2 to approve; shop4: you; garden2: some 1 to send; book-club9: some", `who runs each, and what waits for the person: ${said.join("; ")}`);
    held(await inView("#new"), "New account is in the window, however long the list is");
    // (How a row with something waiting looks here: "How it works" is held against it below.)
    const listLook = await lookOf('#accounts [data-account="team7"]');
    await shot("mixed");
    await press('#accounts [data-account="team7"]', "the row of team7");
    await page.waitForSelector("#mock-note");
    held((await hash()) === "#/team7/waiting", "a row with something waiting leads to the account's page, at what waits");
    await press("#back", "the way back");
    await page.waitForSelector('[data-invite="bakery5"]');
    await press('[data-invite="bakery5"] button.accept', "Accept");
    await page.waitForSelector('#accounts [data-account="bakery5"]');
    held((await page.locator("#invites").count()) === 0, "accepted, the invitation is gone and the account is among the person's");
    await pressBelow("#info-points", 'the strip\'s "i"');
    await page.waitForSelector("#welcome.strip .points");
    await shot("mixed-info");

    // ONE BEING MADE (here the network never answers): its bar; and a second one started meanwhile.
    await open("making");
    await page.waitForSelector('#accounts div[data-account="trip-fund8"][data-state="making"]');
    held((await rows()).join() === "trip-fund8 making,savings2 made,shop4 made", `the one being made is first: ${await rows()}`);
    held((await bars()).join() === "Creating @trip-fund8" && (await runs("trip-fund8")) === "Only you", "it has its bar and says who will run it");
    held((await page.locator('#accounts a[data-account="trip-fund8"]').count()) === 0, "it leads nowhere until it is made");
    await shot("making");
    await press("#new", "New account, while one is being made");
    await page.waitForSelector("#new-account #handle");
    await typeName("Gift Box 3");
    await press("#create", "Create account");
    await page.waitForSelector('#accounts div[data-account="gift-box-3"][data-state="making"]');
    held((await rows()).join() === "trip-fund8 making,gift-box-3 making,savings2 made,shop4 made", `two are being made at once: ${await rows()}`);
    held((await bars()).join() === "Creating @trip-fund8,Creating @gift-box-3", "each row has its own bar");
    await shot("making-two");

    // ONE REFUSED: it says so in its own place, with why; Edit and Remove.
    await open("refused");
    await page.waitForSelector('#accounts div[data-account="cafe-club6"][data-state="refused"]');
    held((await page.locator('[data-account="cafe-club6"] .chip').textContent()) === "Not created" && (await page.locator('[data-account="cafe-club6"] .why').textContent()) === "The name cafe-club6 is already taken. Choose another.", "it says that it was not created, and why");
    held((await page.locator('#accounts a[data-account="cafe-club6"]').count()) === 0 && (await bars()).length === 0, "it is not drawn as made, nor as being made");
    await shot("refused");
    await press('[data-account="cafe-club6"] .fix a', "Edit");
    await page.waitForSelector("#new-account #handle");
    held((await page.locator("#handle").inputValue()) === "cafe-club6", "Edit opens the form as it was asked for");
    await page.locator("#handle").fill("cafe-club7");
    await press("#create", "Create account");
    await page.waitForSelector('#accounts div[data-account="cafe-club7"][data-state="making"]');
    held((await page.locator('[data-account="cafe-club6"]').count()) === 0, "sent again under another name, it takes the refused one's place");
    await page.waitForSelector('#accounts a[data-account="cafe-club7"][data-state="made"]');
    await open("refused");
    await page.waitForSelector('#accounts div[data-account="cafe-club6"][data-state="refused"]');
    await press('[data-account="cafe-club6"] .fix button', "Remove");
    await page.waitForSelector('[data-account="cafe-club6"]', { state: "detached" });
    held((await rows()).join() === "savings2 made,shop4 made", "Remove takes the refused one off the list, and nothing else");

    // It could not be read: "Not available", never "none"; Refresh reads it.
    await open("unread");
    await page.waitForSelector("#unread");
    held((await page.locator("#welcome.welcome, #accounts").count()) === 0 && (await page.locator("#welcome.strip").count()) === 1, "unread is not drawn as none, nor as a list");
    await shot("unread");
    await press("#unread button", "Refresh");
    await page.waitForSelector("#accounts");
    held((await rows()).length === 5, "Refresh reads the list");

    // Not answered yet.
    await open("loading");
    await page.waitForSelector("#loading");
    held((await page.locator("#welcome.welcome, #accounts, #unread").count()) === 0, "loading is not drawn as none, as a list, or as unread");
    await shot("loading");

    // THE SECOND WAY: under the form, a link to "A separate account". There: what differs, each with its drawing; what
    // the network takes; and one action, which leads to the other page (here the mock says which). No second form.
    await open("own", "#new");
    await page.waitForSelector("#new-account #handle");
    held(
        (await page.locator("#page .primary").count()) === 1 && (await page.locator("#separate-link").evaluate((link) => link.tagName === "A" && !link.closest("#card") && link.getBoundingClientRect().top > document.querySelector("#create").getBoundingClientRect().bottom)),
        "the second way is a link under the form, and the form keeps its one action",
    );
    await pressBelow("#separate-link", "A separate account, with its own passkey");
    await page.waitForSelector("#separate #separate-facts");
    const differs = await page.locator("#separate-facts li").evaluateAll((all) => all.map((fact) => `${fact.innerText.trim()}${fact.querySelector("svg")?.getBoundingClientRect().width >= 24 ? "" : " (no drawing)"}`));
    held(differs.join("; ") === "Its own passkey; Signs in by itself; @alice1 cannot act for it", `it says what differs, each line with its drawing: ${differs.join("; ")}`);
    const takes = (await page.locator("#separate-cost").innerText()).trim().replace(/\s+/g, " ");
    held(/^Network fee [\d,.]+ psi$/.test(takes) && (await page.locator("#separate-cost img.coin").count()) === 1, `it says what the network takes, the token by its coin and its name: ${takes}`);
    held((await page.locator("#page input, #page form, #page button").count()) === 0, "there is no second form: nothing is typed or chosen here");
    await shot("separate");
    await pressBelow("#continue", "Continue");
    await page.waitForSelector("#mock-note");
    held((await hash()) === "#invite" && (await page.locator("#mock-note").innerText()).includes("Invite"), "Continue leads to the other page (here the mock says which)");
    await page.goBack();
    await page.waitForSelector("#separate");
    await press("#back", "the way back to the form");
    await page.waitForSelector("#new-account #handle");
    held((await hash()) === "#new", "the way back from a separate account is the form");

    // Every "i" of the welcome read, one after another, as somebody who wants to know does. Then "How it works".
    await open("none");
    await page.waitForSelector("#welcome.welcome");
    for (const point of ["own", "others", "act", "fuel"]) await pressBelow(`#info-${point}`, `the "i" of the point "${point}"`);
    held((await page.locator("#welcome .more").count()) === 4, 'each "i" that was opened stays open: all four are read at once');
    await shot("none-info-all");
    await pressBelow("#guide-link", '"How it works"');
    await page.waitForSelector("#guide #cases");
    // "HOW IT WORKS": a few cases, each a card with the row as the list draws it, and one line. No running text.
    const cases = await page.locator("#cases [data-case]").evaluateAll((all) =>
        all.map((card) => `${card.dataset.case}: ${[...card.querySelectorAll(".accounts.example .chip.count, .accounts.example .wait, .apart-row .chip.count")].map((part) => part.textContent.replace(" must approve", "")).join(" + ")}`),
    );
    held(cases.join("; ") === "own: Only you; either: 1 of 2; club: 2 of 3; waits: 2 of 3 + 1 to approve; apart: Own passkey", `each case is shown as its row: ${cases.join("; ")}`);
    // The account that is not the person's to act for is no row of the list, and is not drawn as one: no list box in
    // its card, and a box of its own whose outline is broken, with its face, its handle and its key in the card.
    const apart = await page.locator('[data-case="apart"]').evaluate((card) => {
        const box = card.querySelector(".apart-row");
        const [inner, outer] = [box.getBoundingClientRect(), card.getBoundingClientRect()];
        const drawn = (part) => box.querySelector(part)?.getBoundingClientRect().width > 0;
        return { list: card.querySelectorAll(".accounts, .account-row").length, outline: getComputedStyle(box).borderTopStyle, inside: inner.left >= outer.left && inner.right <= outer.right, parts: drawn(".avatar") && drawn(".account-name") && drawn(".chip svg") };
    });
    held(apart.list === 0 && apart.outline === "dashed" && apart.inside && apart.parts, `the account apart is no row of the list: a box of its own, its outline broken (${JSON.stringify(apart)})`);
    const lines = await page.locator("#guide p").evaluateAll((all) => all.filter((one) => one.getClientRects().length).map((one) => one.className));
    held(lines.join() === "case-line,case-line,case-line,case-line,case-line", `no running text: what is said is each card's one line (${lines.length} paragraphs in sight)`);
    const tops = await page.locator("#cases [data-case]").evaluateAll((all) => all.map((card) => Math.round(card.getBoundingClientRect().top)));
    held(width >= 720 ? tops[0] === tops[1] && tops[2] === tops[3] && tops[2] > tops[0] && tops[4] > tops[2] : tops.every((top, at) => !at || top > tops[at - 1]), `the cards stand ${width >= 720 ? "two abreast" : "one under another"}: their tops ${tops.join(", ")}`);
    // The example and the real list look alike: the row with something waiting, part by part, as this engine drew both.
    const caseLook = await lookOf('[data-case="waits"] .accounts.example [data-account]');
    const unlike = Object.keys(listLook).filter((part) => listLook[part] !== caseLook[part]);
    held(!unlike.length, `a case's row looks as the list's own row does${unlike.length ? `: not its ${unlike.map((part) => `${part} (${caseLook[part]} for ${listLook[part]})`).join(", ")}` : ""}`);
    // Each card's colour, in this scheme: its drawing stands out from its tile, and its words from the card.
    const faint = await page.locator("#cases [data-case]").evaluateAll((all) => {
        const light = (text) => {
            const parts = text.match(/[\d.]+/g).map(Number);
            const [r, g, b] = (text.startsWith("color(") ? parts.slice(0, 3) : parts.slice(0, 3).map((part) => part / 255)).map((c) => (c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4));
            return 0.2126 * r + 0.7152 * g + 0.0722 * b;
        };
        const apart = (ink, ground) => (Math.max(light(ink), light(ground)) + 0.05) / (Math.min(light(ink), light(ground)) + 0.05);
        return all.flatMap((card) => {
            const of = (part) => getComputedStyle(card.querySelector(part));
            const ground = getComputedStyle(card).backgroundColor;
            const found = { drawing: [apart(of(".case-icon").color, of(".case-icon").backgroundColor), 3], title: [apart(of("h2").color, ground), 4.5], line: [apart(of(".case-line").color, ground), 4.5], band: [apart(getComputedStyle(card).borderTopColor, ground), 3] };
            return Object.entries(found).flatMap(([what, [ratio, least]]) => (ratio >= least ? [] : [`${card.dataset.case}: its ${what} ${ratio.toFixed(1)} to 1`]));
        });
    });
    held(!faint.length, `each card's drawing, band and words stand out from their ground in ${scheme}${faint.length ? `: not ${faint.join("; ")}` : ""}`);
    await shot("how");
    await pressBelow("#info-case-club", 'the "i" of a card');
    await page.waitForSelector("#more-case-club", { state: "visible" });
    held((await page.locator("#cases .more").evaluateAll((all) => all.filter((one) => one.getClientRects().length).length)) === 1, 'a card\'s "i" opens its own sentences and no other card\'s');
    await shot("how-info");
    // The long text is one link further, and leads back to the cases.
    await pressBelow("#details-link", "the link to the long text");
    await page.waitForSelector("#details");
    held((await page.locator("#details h2").first().textContent()) === "An account of your own" && (await page.locator("#details [data-section]").count()) > 3, "the long text starts with an account of the person's own");
    await shot("details");
    await press("#back", "the way back to the cases");
    await page.waitForSelector("#guide #cases");
    held((await hash()) === "#how", "the long text leads back to the cases");
    await press("#back", "the way back");
    await page.waitForSelector("#welcome.welcome");

    if (errors.length || asked.length) {
        failed++;
        console.log("FAIL", `${width} ${scheme}: page errors ${JSON.stringify(errors)}; asked of a network ${JSON.stringify(asked)}`);
    }
    await context.close();
}
await browser.close();
console.log(failed ? `${failed} failed` : "all held");
process.exit(failed ? 1 : 0);
