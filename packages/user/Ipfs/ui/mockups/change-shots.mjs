// PICTURES OF THE SHARING MOCK (change.html), and a check that each state says what it should. The folder
// in a headless browser; the network is this script (every request is answered from the folder; nothing is
// listened on, nothing leaves).
//
//   cd <a directory with node_modules/playwright-core> && node <a copy of this file there> <mockups dir> <pictures dir>
//   CHROME=<path> for another browser.
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { chromium } from "playwright-core";

const MOCK = path.resolve(process.argv[2]);
const OUT = path.resolve(process.argv[3]);
fs.mkdirSync(OUT, { recursive: true });
const APP = "https://files.mock.localhost";
const exe = process.env.CHROME ?? path.join(os.homedir(), "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64", "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing");
const TYPES = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css" };
const LOOKS = [
    { name: "wide-light", width: 1100, height: 800, scheme: "light" },
    { name: "wide-dark", width: 1100, height: 800, scheme: "dark" },
    { name: "narrow-light", width: 390, height: 780, scheme: "light" },
    { name: "narrow-dark", width: 390, height: 780, scheme: "dark" },
];
const said = (page) => page.locator("#said").innerText();
const is = (got, want, what) => {
    if (got !== want) throw new Error(`${what}: "${got}", not "${want}"`);
};
const LLC = "me=alice&as=larimerllc";
const BOB = "view=mine&me=bob&state=shared";
/** The states, in the stories' order: where it starts, what is pressed, what must be on the screen. */
const STATES = [
    // A shared account lets a person edit one folder.
    { n: "10", name: "account-files", at: `${LLC}&state=empty`, check: async (p) => (is(await p.locator("h1").innerText(), "larimerllc's files", "the head"), is(await p.locator("[data-item]").count(), 3, "folders")) },
    {
        n: "11",
        name: "share-nobody-yet",
        at: `${LLC}&state=empty&path=finance`,
        check: async (p) => {
            is(await p.locator(".share h1").innerText(), "Share “finance”", "the sheet's head");
            is(await p.locator("[data-owner] small").innerText(), "Owner · alice, bob and carol see everything; a change here needs 2 of them", "the owner's row");
            is(await p.locator("[data-person]").count(), 0, "people");
            is(await p.locator("input[name=everyone]:checked").inputValue(), "none", "everybody else");
            is(await p.locator("[data-sealed]").innerText(), "This folder is not sealed: the people who run larimerllc's provider could read it.", "the sealing line");
        },
    },
    { n: "12", name: "adding-alice", at: `${LLC}&state=empty&path=finance&typed=alice`, check: async (p) => is(await p.locator("input[name=person]").inputValue(), "alice", "what is typed") },
    {
        n: "13",
        name: "proposed",
        at: `${LLC}&state=empty&path=finance&typed=alice`,
        act: (p) => p.click("[data-do=add]"),
        check: async (p) => {
            is(await said(p), "Proposed for larimerllc — waiting for approval", "what the sheet says");
            is(await p.locator("#said").getAttribute("data-kind"), "proposed", "its kind");
            is(await p.locator("[data-waiting=alice] small").innerText(), "Can edit · proposed by alice · 1 of 2 approvals", "the waiting row");
            is(await p.locator("[data-person]").count(), 0, "people listed before the approval");
            is(await p.locator("input[name=person]").inputValue(), "", "the box after Share");
        },
    },
    { n: "14", name: "approver-reads", at: "view=approve&me=bob&state=proposed", check: async (p) => is(await p.locator(".sheet b").innerText(), "Share the folder finance with alice (can edit)", "the sentence an approver reads") },
    { n: "15", name: "approved-and-sent", at: "view=approve&me=bob&state=proposed", act: (p) => p.click("[data-do=approve]"), check: async (p) => is(await said(p), "Approved and sent.", "what the page says") },
    {
        n: "16",
        name: "can-edit",
        at: "me=bob&as=larimerllc&state=shared&path=finance",
        check: async (p) => {
            is(await p.locator("[data-person=alice] small").innerText(), "Since Dec 14 · approved by alice and bob", "the row");
            is(await p.locator("[data-set=alice]").inputValue(), "edit", "her level");
            is((await p.locator("[data-uses]").innerText()).includes("What they put there uses larimerllc's storage (13 MB of 1 GB used), never more than larimerllc's limit."), true, "whose storage");
        },
    },
    {
        n: "17",
        name: "from-the-folder-above",
        at: "me=bob&as=larimerllc&state=shared&path=finance/2026",
        check: async (p) => {
            is(await p.locator("[data-person=alice] small").innerText(), "Can edit · because “finance” is shared with alice", "the row");
            is(await p.locator("[data-person=alice] .from").innerText(), "Change it on “finance”", "where it is changed");
            is(await p.locator("[data-set=alice]").count(), 0, "a control to change it here");
        },
    },
    { n: "18", name: "unshare-asked", at: "me=bob&as=larimerllc&state=shared&path=finance", act: (p) => p.selectOption("[data-set=alice]", ""), check: async (p) => is(await p.locator("[role=alertdialog] b").innerText(), "Unshare “finance” with alice?", "the question") },
    {
        n: "19",
        name: "unshare-proposed",
        at: "me=bob&as=larimerllc&state=shared&path=finance",
        act: async (p) => (await p.selectOption("[data-set=alice]", ""), await p.click("[data-do=unshare]")),
        check: async (p) => {
            is(await said(p), "Proposed for larimerllc — waiting for approval", "what the sheet says");
            is(await p.locator("[data-person=alice] .chip").innerText(), "Unshare waiting for approval", "the row");
        },
    },
    { n: "20", name: "approver-reads-unshare", at: "view=approve&me=carol&state=removing", check: async (p) => is(await p.locator(".sheet b").innerText(), "Unshare the folder finance with alice", "the sentence an approver reads") },
    {
        n: "21",
        name: "everybody-else",
        at: "me=bob&as=larimerllc&state=shared&path=docs",
        act: (p) => p.click("input[name=everyone][value=signed]"),
        check: async (p) => {
            is(await p.locator("[data-person=bob]").getAttribute("data-level"), "view", "bob's level on docs");
            is(await said(p), "Proposed for larimerllc — waiting for approval", "what the sheet says");
            is(await p.locator("[data-waiting-everyone]").innerText(), "Waiting for approval Let anyone signed in view the folder docs · proposed by bob · 1 of 2 approvals", "the waiting line");
            is(await p.locator("input[name=everyone]:checked").inputValue(), "none", "what holds until it is approved");
        },
    },
    { n: "22", name: "refused", at: "view=refused&me=carol&as=larimerllc&state=shared&path=finance", check: async (p) => is(await said(p), "carol cannot change /finance for larimerllc. Ask for it in Files.", "the refusal") },
    // alice shares a folder with bob (can edit); bob finds it under Shared with you; alice unshares.
    { n: "30", name: "alice-files", at: "me=alice&state=empty", check: async (p) => (is(await p.locator("h1").innerText(), "Your files", "the head"), is(await p.locator("[data-shared-with-you] small").innerText(), "Nothing yet", "her Shared with you")) },
    { n: "31", name: "alice-adds-bob", at: "me=alice&state=empty&path=trips&typed=bob", check: async (p) => (is(await p.locator("[data-owner] small").innerText(), "Owner", "the owner's row"), is(await p.locator("select[name=level]").inputValue(), "edit", "the level")) },
    {
        n: "32",
        name: "shared-at-once",
        at: "me=alice&state=empty&path=trips&typed=bob",
        act: (p) => p.click("[data-do=add]"),
        check: async (p) => {
            is(await said(p), "Shared with bob. bob can edit trips now.", "what the sheet says");
            is(await p.locator("#said").getAttribute("data-kind"), "done", "its kind (no approvals for one person)");
            is(await p.locator("[data-person=bob]").getAttribute("data-level"), "edit", "bob listed at once");
            is((await p.locator("[data-uses]").innerText()).includes("What they put there uses your storage (1.9 GB of 5 GB used), never more than your limit."), true, "whose storage");
        },
    },
    { n: "33", name: "bob-files", at: "me=bob&state=shared", check: async (p) => is(await p.locator("[data-shared-with-you] small").innerText(), "5 items from larimerllc, alice and dave", "bob's Shared with you") },
    {
        n: "34",
        name: "shared-with-you",
        at: BOB,
        check: async (p) => {
            is(await p.locator("[data-shared='alice/trips'] small").innerText(), "From alice · You can edit · Uses alice's storage", "the folder alice shared");
            is(await p.locator("[data-shared='alice/report.pdf'] small").innerText(), "From alice · You can view · Sealed", "alice's report.pdf");
            is(await p.locator("[data-shared='dave/report.pdf'] small").innerText(), "From dave · You can view", "dave's report.pdf, told apart");
            is(await p.locator("[data-open='dave/report.pdf']").innerText(), "Open from dave's provider", "what is kept somewhere else");
        },
    },
    { n: "35", name: "bob-opens-the-folder", at: `${BOB.replace("view=mine", "view=open")}&of=alice/trips`, check: async (p) => is(await p.locator("[data-uses]").innerText(), "You can edit this folder. What you add uses alice's storage, up to alice's limit (1.9 GB of 5 GB used).", "whose storage, to bob") },
    {
        n: "36",
        name: "bob-adds-a-file",
        at: `${BOB.replace("view=mine", "view=open")}&of=alice/trips`,
        act: (p) => p.click("[data-do=addfile]"),
        check: async (p) => (is(await said(p), "beach.jpg added. It uses alice's storage.", "what the page says"), is(await p.locator("[data-item='beach.jpg'] small").innerText(), "3.3 MB · added by you · uses alice's storage", "the new row")),
    },
    {
        n: "37",
        name: "opened-from-another-provider",
        at: BOB,
        act: (p) => p.click("[data-open='dave/report.pdf']"),
        check: async (p) => (is(await said(p), "Opened from dave's provider. You will not be asked again for what dave shares.", "what the page says"), is(await p.locator("[data-open='dave/report.pdf']").innerText(), "Open", "the button the next time")),
    },
    {
        n: "38",
        name: "sealed-file",
        at: "me=alice&state=shared&path=report.pdf",
        check: async (p) => {
            is(await p.locator("[data-sealed]").innerText(), "This file is sealed: only you and the people it is shared with can open it. Sharing it gives a person the means to open it.", "the sealing line");
            is(await p.locator("input[name=everyone][value=public]").isDisabled(), true, "public is off for a sealed file");
            is(await p.locator("[data-sealed-line]").innerText(), "Sealed: only people you share it with can open it.", "the line under everybody else");
        },
    },
    {
        n: "39",
        name: "unshare-sealed-asked",
        at: "me=alice&state=shared&path=report.pdf",
        act: (p) => p.selectOption("[data-set=bob]", ""),
        check: async (p) => is(await p.locator("[data-kept]").innerText(), "This file is sealed, and sharing it gave bob the means to open it. Whatever bob already opened or copied stays with bob: unsharing cannot take that back.", "what unsharing cannot do"),
    },
    {
        n: "40",
        name: "unshared",
        at: "me=alice&state=shared&path=trips",
        act: async (p) => (await p.selectOption("[data-set=bob]", ""), await p.click("[data-do=unshare]")),
        check: async (p) => (is(await said(p), "Unshared. bob can no longer open trips.", "what the sheet says"), is(await p.locator("[data-person]").count(), 0, "people left")),
    },
    { n: "41", name: "remove-from-my-list-asked", at: BOB, act: (p) => p.click("[data-leave='alice/trips']"), check: async (p) => is(await p.locator("[role=alertdialog] b").innerText(), "Remove “trips” from your list?", "the question") },
    {
        n: "42",
        name: "removed-from-my-list",
        at: BOB,
        act: async (p) => (await p.click("[data-leave='alice/trips']"), await p.click("[data-do=leave]")),
        check: async (p) => {
            is(await said(p), "Removed. alice's folder trips is no longer shared with you.", "what the page says");
            is(await p.locator("[data-shared]").count(), 4, "what is left");
        },
    },
    {
        n: "46",
        name: "kept-at-a-provider",
        at: "me=alice&state=shared&path=trips",
        check: async (p) => (is(await p.locator("[data-where]").innerText(), "Kept at your provider, acmehost", "where it is kept"), is(await p.locator("[data-person=bob]").getAttribute("data-level"), "edit", "bob's level")),
    },
    {
        n: "47",
        name: "kept-on-the-network",
        at: "me=alice&state=shared&path=recipes",
        check: async (p) => {
            is(await p.locator("[data-where]").innerText(), "Kept on the network itself", "where it is kept");
            is(await p.locator("[data-person=bob]").getAttribute("data-level"), "edit", "bob's level, in the same sheet");
            is(await p.locator("[data-sealed]").innerText(), "This folder is not sealed: the people who run the network's nodes could read it.", "the sealing line");
            is(await p.locator("select[name=level] option").count(), 2, "the same two levels to add somebody with");
        },
    },
    { n: "43", name: "details", plumbing: true, at: "me=alice&state=shared&path=trips&details=1", check: async (p) => is(await p.locator("details p").nth(1).innerText(), "Can view is R (read). Can edit is RW (read and write), for this folder and everything under it.", "what Details says") },
    { n: "44", name: "terminal-share-list", at: "view=terminal&me=carol&as=larimerllc&state=removing&path=finance", check: async (p) => is((await p.locator("pre").innerText()).includes("! alice        unshare    waiting for approval, 1 of 2 (proposed by bob)"), true, "the waiting line in the terminal") },
    { n: "45", name: "terminal-shared-with-you", at: "view=terminal&me=bob&state=shared", check: async (p) => is((await p.locator("pre").innerText()).includes("  report.pdf     dave         can view    northhost     -"), true, "dave's file in the terminal") },
];
const PLUMBING = /\bgrants?\b|writer|\broots?\b|read level|session|signature|multi-?sig|auth service|\baction\b|pssz|\bcid\b/i;

const browser = await chromium.launch({ executablePath: exe, headless: true });
let failed = 0;
for (const look of LOOKS) {
    const context = await browser.newContext({ viewport: { width: look.width, height: look.height }, deviceScaleFactor: 2, colorScheme: look.scheme });
    const problems = [];
    await context.route("**/*", (route) => {
        const url = new URL(route.request().url());
        const file = path.join(MOCK, url.pathname);
        if (url.origin !== APP || !file.startsWith(MOCK) || !fs.existsSync(file)) return problems.push(`asked for ${url.href}`), route.abort();
        return route.fulfill({ contentType: TYPES[path.extname(file)] ?? "application/octet-stream", body: fs.readFileSync(file) });
    });
    const page = await context.newPage();
    page.on("pageerror", (e) => problems.push(`script: ${e.message}`));
    for (const s of STATES) {
        try {
            // (The scheme is the device's here, as "Auto" takes it; `?scheme=` is for looking by hand.)
            await page.goto(`${APP}/change.html?${s.at}`);
            await page.locator("#page > *").first().waitFor();
            if (s.act) await s.act(page);
            await s.check(page);
            const text = await page.locator("body").innerText();
            if (!s.plumbing && PLUMBING.test(text)) throw new Error(`plumbing words on the screen: ${PLUMBING.exec(text)[0]}`);
            const over = await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
            if (over > 0) throw new Error(`the page is ${over}px wider than the screen`);
            const small = await page.locator("button:visible, select:visible, a.btn:visible").evaluateAll((all) => all.filter((b) => b.getBoundingClientRect().height < 38).map((b) => b.textContent));
            if (small.length) throw new Error(`controls under 38px high: ${small.join(", ")}`);
            await page.screenshot({ path: path.join(OUT, `social-hosts-writers-${s.n}-${s.name}-${look.name}.png`), fullPage: true });
            console.log(`ok    ${look.name} ${s.n} ${s.name}`);
        } catch (e) {
            failed++;
            console.log(`FAIL  ${look.name} ${s.n} ${s.name}: ${e.message.split("\n")[0]}`);
        }
    }
    if (problems.length) (failed++, console.log(`FAIL  ${look.name}: ${problems.join("; ")}`));
    await context.close();
}
await browser.close();
console.log(failed ? `${failed} FAILED` : "all states drawn");
process.exit(failed ? 1 : 0);
