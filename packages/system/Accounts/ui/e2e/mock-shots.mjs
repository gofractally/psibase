// Pictures of the MOCK (mock-dist/index.html, opened from disk: no node, no server): every screen and state,
// wide (1280x800) and narrow (390x844), light and dark, into a directory.
//
//   yarn mock && PLAYWRIGHT_CORE=<a directory that holds node_modules/playwright-core> \
//       node e2e/mock-shots.mjs <directory for the pictures> [CHROME=<a Chromium executable>]
//
// It also says, for each picture, what a look would have to catch by eye: how many primary actions there are,
// and whether anything is wider than the screen.
import fs from "node:fs";
import { createRequire } from "node:module";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const out = path.resolve(process.argv[2] ?? "mock-shots");
const pw = createRequire(path.join(process.env.PLAYWRIGHT_CORE ?? process.cwd(), "/"))("playwright-core");
const mock = pathToFileURL(path.resolve(here, "../mock-dist/index.html")).href;
const by = (testid) => `[data-testid="${testid}"]`;

/** Opens the Owner or the Manager card, where it is closed. */
const openSlot = async (page, slot) => {
    const toggle = page.locator(by(`slot-toggle-${slot}`));
    if ((await toggle.getAttribute("aria-expanded")) === "false") await toggle.click();
};
const both = async (page) => {
    await openSlot(page, "owner");
    await openSlot(page, "manager");
};
const change = (slot) => async (page) => {
    await openSlot(page, slot);
    await page.click(by(`slot-change-${slot}`));
};
/** The frame of a card's panel, to press what is in it. */
const inPanel = (page, slot) => page.frameLocator(`${by(`panel-${slot}`)} iframe`);

/** Each screen: its name, where it is, and what is pressed to reach its state. */
const SCREENS = [
    ["profile-person", "#alice1/profile"],
    ["profile-company", "#acme24/profile"],
    // As it opens: on a wide screen the manager's card is open and the owner's closed; on a narrow one both are closed.
    ["security-person", "#alice1/security"],
    ["security-person-both-open", "#alice1/security", both],
    ["security-company", "#acme24/security"],
    ["security-company-both-open", "#acme24/security", both],
    ["security-not-embedded", "#croquet5/security", both],
    ["security-held-by-a-person", "#teaparty3/security", both],
    ["security-not-yours", "#bob42/security", both],
    [
        "keys-format-menu",
        "#alice1/security",
        async (page) => {
            await openSlot(page, "manager");
            await inPanel(page, "manager").locator(".format").click();
        },
    ],
    [
        "keys-format-confirm",
        "#alice1/security",
        async (page) => {
            await openSlot(page, "manager");
            await inPanel(page, "manager").locator(".format").click();
            await inPanel(page, "manager").locator('[data-format="mldsa"]').click();
        },
    ],
    [
        "keys-format-changed-details",
        "#alice1/security",
        async (page) => {
            await openSlot(page, "manager");
            await inPanel(page, "manager").locator(".format").click();
            await inPanel(page, "manager").locator('[data-format="p384"]').click();
            await inPanel(page, "manager").locator(".go").click();
            await inPanel(page, "manager").locator("summary").click();
        },
    ],
    ["change-owner-choose", "#alice1/security", change("owner")],
    [
        "change-owner-all-services",
        "#alice1/security",
        async (page) => {
            await change("owner")(page);
            await page.click(by("flow-show-all"));
        },
    ],
    [
        "change-owner-confirm-service",
        "#alice1/security",
        async (page) => {
            await change("owner")(page);
            await page.click(`${by("flow-service")}[data-pick="auth-multi"]`);
            await page.click(by("flow-continue"));
        },
    ],
    [
        "change-manager-account",
        "#teaparty3/security",
        async (page) => {
            await change("manager")(page);
            await page.click(by("flow-account"));
            await page.fill(by("flow-name"), "Carol5");
        },
    ],
    [
        "change-manager-confirm-account",
        "#teaparty3/security",
        async (page) => {
            await change("manager")(page);
            await page.click(by("flow-account"));
            await page.fill(by("flow-name"), "carol5");
            await page.click(by("flow-continue"));
        },
    ],
    [
        "change-sent-waits",
        "#acme24/security",
        async (page) => {
            await change("manager")(page);
            await page.click(by("flow-account"));
            await page.fill(by("flow-name"), "erin33");
            await page.click(by("flow-continue"));
            await page.click(by("flow-confirm"));
        },
    ],
    ["services-none", "#alice1/services"],
    ["services-listing", "#acme24/services"],
    ["services-not-listed", "#teaparty3/services"],
    ["request-one", "?show=asks"],
    ["request-two", "?show=two"],
    ["signed-out", "?show=out"],
    ["build-status-security", "?status=on#alice1/security", both],
    ["build-status-services", "?status=on#acme24/services"],
    ["what-to-build", "?view=build"],
];
const NARROW_OPEN = [];

const exe = process.env.CHROME ?? path.join(process.env.HOME, "Library/Caches/ms-playwright/chromium_headless_shell-1255/chrome-headless-shell-mac-arm64/chrome-headless-shell");
const browser = await pw.chromium.launch({ executablePath: exe, headless: true });
fs.mkdirSync(out, { recursive: true });
const said = [];
for (const [size, width, height] of [
    ["wide", 1280, 800],
    ["narrow", 390, 844],
])
    for (const scheme of ["light", "dark"]) {
        const context = await browser.newContext({ viewport: { width, height }, colorScheme: scheme, deviceScaleFactor: size === "narrow" ? 2 : 1 });
        for (const [name, where, reach] of [...SCREENS, ...(size === "narrow" ? NARROW_OPEN : [])]) {
            const page = await context.newPage();
            await page.goto(mock + where);
            await page.waitForSelector(`${by("build-view")}, ${by("signed-out")}, ${by("request")}, [role="tabpanel"]`, { state: "attached" });
            if (reach) await reach(page);
            // (A panel says its height a moment after it loads.)
            await page.waitForTimeout(250);
            const seen = await page.evaluate(() => ({
                primaries: [...document.querySelectorAll("#page .primary")].map((one) => one.textContent),
                wide: document.documentElement.scrollWidth > window.innerWidth,
                small: [...document.querySelectorAll("#page button, #page a.button, #page input[type=text], #page select")].filter((one) => one.getBoundingClientRect().height < 44 && one.getBoundingClientRect().height > 0).map((one) => one.textContent || one.dataset.testid),
            }));
            const file = `${name}-${size}-${scheme}.png`;
            // The whole page in one picture. (A frame below the fold is not painted into a "full page" capture:
            // the window is made as tall as the page for the picture, and no wider.)
            const tall = await page.evaluate(() => document.documentElement.scrollHeight);
            await page.setViewportSize({ width, height: Math.max(height, tall) });
            await page.waitForTimeout(150);
            await page.screenshot({ path: path.join(out, file), fullPage: true });
            await page.setViewportSize({ width, height });
            const wrong = [seen.primaries.length > 1 ? `MORE THAN ONE PRIMARY ACTION (${seen.primaries.join(", ")})` : "", seen.wide ? "WIDER THAN THE SCREEN" : "", seen.small.length ? `UNDER 44 px: ${seen.small.join(", ")}` : ""].filter(Boolean);
            said.push(`${file}: ${wrong.join("; ") || "ok"}`);
            await page.close();
        }
        await context.close();
    }
await browser.close();
console.log(said.join("\n"));
if (said.some((line) => !line.endsWith(": ok"))) process.exitCode = 1;
