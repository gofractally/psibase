// pre-switch-before.mjs: THE BEFORE-HALF of the pre-switch proof. Run ONCE on a chain, with the build of Chat that
// keeps its keys in its own table (a seed in a file, `setKeys`), BEFORE the build on the account's key roots is
// installed:
//
//   /opt/homebrew/opt/node@22/bin/node packages/user/Chat/e2e/pre-switch-before.mjs
//
// Two new accounts sign up, open Chat (the old first run: the seed is made, its file written, the keys published)
// and write to each other, both directions. The first of them is written into the e2e accounts file as THE
// PRE-SWITCH ACCOUNT of this chain (`preSwitch` on its record: when, with whom, what was said). The after-half is
// part of e2e/second-device.mjs, which reads that record: the account signs in again on the new build, its key
// roots are there (published by the platform at sign-in), and it chats with a NEW account, both directions.
//
// It also prints what the old first open and the old first message cost (fuel), for the comparison after.
import fs from "node:fs";

import { launch, newDevice, signUp, openApp, appFrame, testName, until, sleep, originOf, root, ACCOUNTS_FILE } from "/Users/dlarimer/agents/app/forum-build/chat/notes/e2e/chat-lib.mjs";

let failed = 0;
const say = (ok, what, detail = "") => {
    if (!ok) failed++;
    console.log(`${ok ? "PASS" : "FAIL"} ${what}${detail ? `  [${detail}]` : ""}`);
    return ok;
};
const flat = (text) => text.replace(/\s+/g, " ").trim();
const hold = (ok, text) => {
    if (!ok) throw new Error(text);
};
const devices = [];
const F = (d) => appFrame(d, "chat");
const sheetOf = (d) => d.page.frames().find((f) => f.url().includes("/approve.html") && !f.isDetached());
const step = async (what, fn) => {
    const t0 = Date.now();
    try {
        const detail = await fn();
        return say(true, what, `${detail ? `${detail}; ` : ""}${((Date.now() - t0) / 1000).toFixed(1)} s`);
    } catch (e) {
        say(false, what, String(e.message ?? e).split("\n")[0].slice(0, 600));
        for (const d of devices) console.log(`     ${d.label} shows: ${F(d) ? flat(await F(d).locator("body").innerText({ timeout: 3000 }).catch(() => "?")).slice(0, 300) : "(no Chat frame)"}`);
        return false;
    }
};
/** A device whose person answers Allow to what another app asks, and whose host's tokens and pushes are watched. */
const device = async (browser, label) => {
    const d = await newDevice(browser, { label });
    devices.push(d);
    d.closed = false;
    d.seenTokens = new Set();
    d.pushed = 0;
    d.context.on("request", (r) => {
        const auth = r.headers()["authorization"];
        if (auth) {
            d.seenTokens.delete(auth);
            d.seenTokens.add(auth);
        }
        if (r.method() === "POST" && /push_transaction|\/push/.test(new URL(r.url()).pathname)) d.pushed++;
    });
    d.answering = (async () => {
        while (!d.closed) {
            await sleep(200);
            try {
                const allow = sheetOf(d)?.locator("button:visible", { hasText: /^Allow/ }).first();
                if (allow && (await allow.isVisible())) await allow.click({ timeout: 2000 });
            } catch {
                // (The page went on meanwhile.)
            }
        }
    })();
    return d;
};
const resources = async (d) => {
    for (const token of [d.vserverToken, ...[...d.seenTokens].reverse()].filter(Boolean)) {
        const r = await fetch(`${originOf("vserver")}/graphql`, { method: "POST", headers: { "Content-Type": "application/graphql", Authorization: token }, body: `{ userResources(account: "${d.account}") { balance } }` });
        const j = await r.json().catch(() => null);
        if (j?.data?.userResources) {
            d.vserverToken = token;
            return Number(j.data.userResources.balance);
        }
    }
    return null;
};
/** What `fn` cost the device's account: transactions pushed, fuel. */
const metered = async (d, fn) => {
    const [fuel, pushed] = [await resources(d), d.pushed];
    await fn();
    await sleep(2500);
    const now = await resources(d);
    return `${d.account}: ${d.pushed - pushed} transaction(s), ${fuel === null || now === null ? "fuel ?" : `${(fuel - now).toFixed(4)} PSI of fuel`}`;
};
const openChat = async (d, at = "/") => {
    await openApp(d, "chat", { path: at });
    await until(`${d.account}'s Chat to show its list`, async () => ((await F(d)?.locator('[data-testid="shell"]').count().catch(() => 0)) ? true : undefined), 90000, 250);
    return F(d);
};
const wait = (what, fn, ms = 30000) => until(what, fn, ms, 200);
const msg = (d, text) => F(d).locator('[data-testid="message"]', { hasText: text });
const send = async (d, text) => {
    const box = F(d).locator('[data-testid="composer-text"]');
    await wait("the composer", () => box.isVisible());
    await box.click();
    await box.pressSequentially(text, { delay: 5 });
    await box.press("Enter");
    await wait("the bubble to say Sent", async () => ["sent", "delivered", "read"].includes(await msg(d, text).first().getAttribute("data-state")), 40000);
};

const [old, pal] = [process.argv[2] ?? testName("presw"), process.argv[3] ?? testName("prepal")];
console.log(`accounts: ${old} (THE PRE-SWITCH ACCOUNT), ${pal}   chain: ${originOf("home")}`);
const browser = await launch();
const A = await device(browser, "old");
const B = await device(browser, "pal");
const costs = {};
try {
    for (const [d, name] of [[A, old], [B, pal]]) if (!(await step(`${name} signs up`, async () => void (await signUp(d, name))))) throw new Error("stopped");
    for (const d of [A, B]) {
        await step(`${d.account} opens Chat for the first time, on the build before the switch (a seed is made, its file written, the keys published)`, async () => {
            await sleep(3000); // (the account's first token has been seen)
            const cost = await metered(d, async () => {
                const f = await openChat(d);
                await wait("the empty list", () => f.locator('[data-testid="list-empty"]').isVisible());
            });
            if (d === A) costs.firstOpen = cost;
            return cost;
        });
    }
    await step(`${old} writes to ${pal} (the exact name in New message): Sent`, async () => {
        await F(A).locator('[data-testid="nav-new"]').click();
        const filter = F(A).locator('[data-testid="people-filter"]');
        await wait("the picker", () => filter.isVisible());
        await filter.pressSequentially(pal, { delay: 30 });
        const person = F(A).locator(`[data-testid="person"][data-person="${pal}"]`);
        await wait(`${pal} in the picker`, () => person.isVisible(), 15000);
        await person.click();
        costs.firstMessage = await metered(A, () => send(A, "before the switch, one"));
        return costs.firstMessage;
    });
    await step(`${pal} accepts and reads it, and answers; ${old} reads the answer`, async () => {
        const row = F(B).locator('[data-testid="request-row"]').first();
        await wait("the request", () => row.isVisible(), 60000);
        await row.locator("button", { hasText: /^Accept$/ }).click();
        await wait("the text", () => msg(B, "before the switch, one").first().isVisible(), 30000);
        await send(B, "before the switch, two");
        await wait(`the answer on ${old}'s page`, () => msg(A, "before the switch, two").first().isVisible(), 60000);
    });
    await step(`${old} is written into the accounts file as the pre-switch account of ${root}`, async () => {
        const all = JSON.parse(fs.readFileSync(ACCOUNTS_FILE, "utf8"));
        hold(all[old]?.credentials?.length, `${old} has no passkey in ${ACCOUNTS_FILE}`);
        all[old].preSwitch = { host: root, at: new Date().toISOString(), with: pal, said: ["before the switch, one", "before the switch, two"], used: false };
        fs.writeFileSync(ACCOUNTS_FILE, JSON.stringify(all, null, 1), { mode: 0o600 });
        return ACCOUNTS_FILE;
    });
    console.log(`COST BEFORE the first open of Chat (the seed's file in Files and setKeys): ${costs.firstOpen}`);
    console.log(`COST BEFORE the first message of a conversation (1 send, by the mailbox): ${costs.firstMessage}`);
} catch (e) {
    say(false, "the walk", String(e.message ?? e).split("\n")[0]);
} finally {
    for (const d of devices) {
        d.closed = true;
        await d.answering;
    }
    await browser.close();
}
console.log(failed ? `${failed} FAILED` : "ALL PASSED");
process.exit(failed ? 1 : 0);
