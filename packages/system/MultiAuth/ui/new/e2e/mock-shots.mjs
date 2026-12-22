// mock-shots.mjs: PICTURES OF THE MOCK (mock-dist/new.html, built by `yarn mock`), opened from disk in a headless
// browser: no node, no network. Each screen at a phone's width and a desk's, light and dark:
//   empty, a name too short, a name that fits, filled, name taken, made, waiting, invited, accepted, where none
//   can be made, signed out
// and for each it says the smallest control it found (a RED under 44 px, narrow or wide).
//
// At each screen that has a text field it also says whether the field is nobody's sign-in to the engine that drew
// it (`loud`, below), and at each that has the button, whether what keeps it off is said at it (`unsaid`).
//
//   PLAYWRIGHT_CORE=<a directory that holds node_modules/playwright-core> SHOTS=<folder for the pictures>
//       [ENGINE=webkit] node e2e/mock-shots.mjs
// It ends "all held (<engine>)" or "<n> failed (<engine>)".
import fs from "node:fs";
import path from "node:path";
import { createRequire } from "node:module";
import { fileURLToPath, pathToFileURL } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const mock = path.join(here, "../mock-dist/new.html");
const shots = process.env.SHOTS;
if (!shots || !fs.existsSync(mock)) {
    console.error(`not started: ${shots ? "the mock is not built (yarn mock)" : "SHOTS is not set"} (see the top of this file)`);
    process.exit(2);
}
const pw = createRequire(process.env.PLAYWRIGHT_CORE ? path.join(process.env.PLAYWRIGHT_CORE, "/") : path.join(process.cwd(), "/"))("playwright-core");
// Which engine draws it: Chromium, or Playwright's WebKit (which is not Safari, and has no password manager).
const ENGINE = process.env.ENGINE ?? "chromium";
if (!["chromium", "webkit"].includes(ENGINE)) {
    console.error(`not started: ENGINE is ${ENGINE} (chromium or webkit)`);
    process.exit(2);
}
// What a field that is nobody's sign-in says, and the words a password manager reads: the library's own source.
const { QUIET_ATTRIBUTES, WORDS_A_MANAGER_READS } = await import("../../../../../user/CommonApi/common/packages/common-lib/src/quiet-field.ts");
fs.mkdirSync(shots, { recursive: true });

let failed = 0;
const browser = await pw[ENGINE].launch({ headless: true });
for (const [width, height] of [[390, 844], [1280, 800]]) {
    for (const scheme of ["light", "dark"]) {
        const context = await browser.newContext({ viewport: { width, height }, colorScheme: scheme, deviceScaleFactor: 2 });
        // (From disk and nowhere else: anything the page asked of a network would be a fault of the mock.)
        const asked = [];
        await context.route(/^https?:/, (route) => (asked.push(route.request().url()), route.abort()));
        const page = await context.newPage();
        const errors = [];
        page.on("pageerror", (e) => errors.push(String(e)));
        /** How many text fields each screen has. */
        const FIELDS = { empty: 2, short: 2, named: 2, filled: 2, taken: 2, invited: 2, accepted: 2 };
        // EVERY TEXT FIELD IN SIGHT IS NOBODY'S SIGN-IN, as this engine has it: what the library has such a field say
        // (its attributes), no `name`, none of a manager's words in its id, its placeholder or what labels it, and
        // the rule that keeps Safari's own two buttons out of it among the page's styles. (The list a password
        // manager draws is not something a headless engine has: what is held is what a manager reads.)
        const loud = (screen) =>
            page.evaluate(
                ({ attributes, words, wanted }) => {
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
                    if (fields.length !== wanted) faults.push(`${fields.length} text fields, not ${wanted}`);
                    const rules = [...document.styleSheets].flatMap((sheet) => [...sheet.cssRules]).map((rule) => rule.selectorText ?? "");
                    for (const button of ["credentials-auto-fill-button", "contacts-auto-fill-button"]) if (fields.length && !rules.some((selector) => selector.includes(`input[data-form-type="other"]::-webkit-${button}`))) faults.push(`no style rule keeps Safari's ${button} out of a field`);
                    return faults;
                },
                { attributes: QUIET_ATTRIBUTES, words: WORDS_A_MANAGER_READS.source, wanted: FIELDS[screen] ?? 0 },
            );
        /** What stands at the button on each screen to say why it is off (the mock's rule: 8 characters at the least). On the others: nothing. */
        const WHY = { short: "Name too short: 8 characters at least" };
        // WHY THE BUTTON IS OFF IS SAID AT THE BUTTON, as this engine draws it: one line with those words, in sight
        // and inside the window's width, right above the button and no further from it than a line's own height,
        // and the button, which is off, described by it. Where nothing is to be said: no line, and the button
        // described by nothing.
        const unsaid = (screen) =>
            page.evaluate(
                ({ wanted }) => {
                    const button = document.querySelector("#page #create");
                    if (!button) return wanted ? ["no button to say it at"] : [];
                    const lines = [...document.querySelectorAll("#page #create-why")];
                    const by = button.getAttribute("aria-describedby");
                    const faults = [];
                    if (!wanted) {
                        if (lines.length) faults.push(`a line stands at the button: "${lines[0].textContent}"`);
                        if (by) faults.push(`the button is described by ${by}`);
                        return faults;
                    }
                    if (lines.length !== 1) return [`${lines.length} lines at the button, not 1`];
                    const [line] = lines;
                    if (line.textContent !== wanted) faults.push(`the line says "${line.textContent}", not "${wanted}"`);
                    if (!button.disabled) faults.push("the button is on");
                    if (by !== line.id) faults.push(`the button is described by ${by}, not by the line`);
                    const at = line.getBoundingClientRect();
                    const to = button.getBoundingClientRect();
                    const drawn = getComputedStyle(line);
                    if (!at.height || !at.width || drawn.visibility !== "visible" || Number(drawn.opacity) < 1) faults.push("the line is not in sight");
                    if (at.left < 0 || at.right > window.innerWidth + 0.5 || line.scrollWidth > line.clientWidth + 1) faults.push("the line is cut at the window's edge");
                    const above = to.top - at.bottom;
                    if (above < -0.5 || above > at.height) faults.push(`the line ends ${Math.round(above)} px above the button`);
                    return faults;
                },
                { wanted: WHY[screen] ?? "" },
            );
        const shot = async (name) => {
            const file = path.join(shots, `new-shared-account-${name}-${width}x${height}-${scheme}.png`);
            await page.screenshot({ path: file, fullPage: true });
            // Every control in sight is 44 by 44 at the least, and inside the window's width.
            const small = await page.evaluate(() =>
                [...document.querySelectorAll("#page button, #page input, #page summary")]
                    .map((c) => ({ id: c.id || c.tagName, box: (c.closest(".name-field") ?? c).getBoundingClientRect() }))
                    .filter((c) => c.box.width && (c.box.width < 43.5 || c.box.height < 43.5 || c.box.right > window.innerWidth + 0.5))
                    .map((c) => `${c.id} ${Math.round(c.box.width)}x${Math.round(c.box.height)}`),
            );
            const primary = await page.locator("#page button.primary").count();
            const read = await loud(name);
            const why = await unsaid(name);
            const ok = !small.length && primary <= 1 && !read.length && !why.length;
            if (!ok) failed++;
            console.log(ok ? "ok  " : "FAIL", path.basename(file), small.length ? `too small or out of the window: ${small.join(", ")}` : "", primary > 1 ? `${primary} primary actions` : "", read.length ? `a field a password manager would read as a sign-in's: ${read.join("; ")}` : "", why.length ? `at the button: ${why.join("; ")}` : "");
        };
        await page.goto(pathToFileURL(mock).href);
        await page.waitForSelector("#handle");
        await shot("empty");
        // (Six letters, as a person types them: short of the rule, and the button says so.)
        await page.locator("#handle").pressSequentially("danllc");
        await shot("short");
        await page.locator("#handle").fill("");
        await page.locator("#handle").pressSequentially("Our Team 1");
        // (A name that fits, the maker alone, 1 of 1: nothing is in the way, and nothing is said at the button.)
        await shot("named");
        for (const person of ["Bob", "carol"]) {
            await page.locator("#add-person").pressSequentially(person);
            await page.locator("#add-person").press("Enter");
        }
        await page.waitForSelector('[data-person="carol"]');
        await shot("filled");
        await page.locator("#handle").fill("teamspace");
        await page.locator("#create").click();
        await page.waitForSelector("#problem");
        await shot("taken");
        await page.locator("#handle").fill("our-team-1");
        await page.locator("#create").click();
        await page.waitForSelector("#created-row");
        await shot("made");
        // (What waits is a notice with Review: the mock's hooks note the press and open nothing.)
        await page.waitForSelector('[data-waiting="7"] button.small');
        await shot("waiting");
        // (Invited to one: Accept is the row's press; accepted, the account is among the person's.)
        await page.goto(`${pathToFileURL(mock).href}?show=invited`);
        await page.waitForSelector('[data-invite="bookclub"]');
        await shot("invited");
        await page.locator('[data-invite="bookclub"] button.accept').click();
        await page.waitForSelector('[data-group="bookclub"]');
        await shot("accepted");
        // (As the network answers today: none can be made; the person's are listed, with Review.)
        await page.goto(`${pathToFileURL(mock).href}?show=today`);
        await page.waitForSelector("#none");
        await page.waitForSelector('[data-group="treasury"]');
        await shot("today");
        await page.goto(`${pathToFileURL(mock).href}?show=out`);
        await page.waitForSelector("#sign-in");
        await shot("signed-out");
        if (errors.length || asked.length) {
            failed++;
            console.log("FAIL", `${width}x${height} ${scheme}: page errors ${JSON.stringify(errors)}; asked of a network ${JSON.stringify(asked)}`);
        }
        await context.close();
    }
}
await browser.close();
console.log(failed ? `${failed} failed (${ENGINE})` : `all held (${ENGINE})`);
process.exit(failed ? 1 : 0);
