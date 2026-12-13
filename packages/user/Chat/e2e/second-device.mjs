// second-device.mjs: THE ACCOUNT'S KEYS IN CHAT COME FROM ITS PASSKEY, NOT FROM A DEVICE. Three proofs, on the
// scratch chain, in a headless Chromium through the Home dock:
//
//   /opt/homebrew/opt/node@22/bin/node packages/user/Chat/e2e/second-device.mjs
//
// P. THE PRE-SWITCH ACCOUNT. An account that used Chat on the build BEFORE the key roots (pre-switch-before.mjs made
//    it and wrote it into the accounts file) signs in on a new device and opens the new Chat: nothing is asked,
//    nothing is pushed, no gate; its old conversation is not there (the old store was sealed under the old seed);
//    it writes to a NEW account and reads its answer. The record is marked used.
// (i) OWN-DEVICE SYNC. A new account talks with another (both directions). With its first device OPEN it signs in
//    on a second: the second has the conversation, by the channel between the account's own devices.
// (ii) THE MAILBOX, WITH EVERY EARLIER DEVICE CLOSED. Both of the account's devices are closed entirely (their
//    browser contexts). The other account writes: the mail is sealed and on the chain BEFORE the next device
//    exists. A new device signs in (the passkey carried) and reads it: only the passkey's vault could open it.
//
// PASS / FAIL lines; exit 1 on any FAIL.
import fs from "node:fs";

import { launch, newDevice, signUp, signIn, openApp, appFrame, testName, until, sleep, originOf, ACCOUNTS_FILE, root } from "/Users/dlarimer/agents/app/forum-build/chat/notes/e2e/chat-lib.mjs";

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
    d.asked = [];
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
                if (allow && (await allow.isVisible())) {
                    d.asked.push(flat(await sheetOf(d).locator("body").innerText().catch(() => "?")).slice(0, 80));
                    await allow.click({ timeout: 2000 });
                }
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


const closeDevice = async (d) => {
    d.closed = true;
    await d.answering;
    await d.context.close();
    devices.splice(devices.indexOf(d), 1);
};
const writeTo = async (d, name, text) => {
    await F(d).locator('[data-testid="nav-new"]').click();
    const filter = F(d).locator('[data-testid="people-filter"]');
    await wait("the picker", () => filter.isVisible());
    await filter.pressSequentially(name, { delay: 30 });
    const person = F(d).locator(`[data-testid="person"][data-person="${name}"]`);
    await wait(`${name} in the picker`, () => person.isVisible(), 15000);
    hold((await person.getAttribute("data-state")) === "ready", `${name} is ${await person.getAttribute("data-state")}`);
    await person.click();
    await send(d, text);
};
/** The conversation with `name`, opened on `d`, however it came (a request to accept, or a row). */
const openWith = async (d, name) => {
    const request = F(d).locator('[data-testid="request-row"]', { hasText: name });
    const known = F(d).locator('[data-testid="conv-row"]', { hasText: name });
    const how = await wait(`the conversation with ${name}`, async () => ((await request.first().isVisible()) ? "a request" : (await known.first().isVisible()) ? "a conversation" : undefined), 90000);
    if (how === "a request") await request.first().locator("button", { hasText: /^Accept$/ }).click();
    else await known.first().click();
    return how;
};
const gateOf = async (d) => F(d)?.locator('[data-testid^="gate-"]').first().getAttribute("data-testid", { timeout: 300 }).catch(() => null);

const all = JSON.parse(fs.readFileSync(ACCOUNTS_FILE, "utf8"));
// (An account already used for this proof can be named, to run the proof again: `node second-device.mjs <account>`.)
const old = process.argv[2] ?? Object.keys(all).find((name) => all[name].preSwitch && all[name].preSwitch.host === root && !all[name].preSwitch.used);
const [fresh, mine, peer] = [testName("sdnew"), testName("sdmine"), testName("sdpeer")];
console.log(`accounts: ${old ?? "(NO PRE-SWITCH ACCOUNT LEFT)"} (pre-switch), ${fresh} (new, its peer); ${mine} (two and then three devices), ${peer}   chain: ${originOf("home")}`);
const browser = await launch();
try {
    // ================================================================ P: the pre-switch account
    hold(old, `no unused pre-switch account of ${root} in ${ACCOUNTS_FILE}`);
    const was = all[old].preSwitch;
    const O = await device(browser, "old");
    const N = await device(browser, "new");
    await step(`P: ${old}, which used Chat before the switch, signs in on a new device and opens the new Chat: no gate, nothing asked, nothing pushed`, async () => {
        await signIn(O, old);
        // (Signing in is the dock's: where the account's key roots are not on the chain yet, its host publishes them
        // then, once. That is not Chat's and is counted apart.)
        await sleep(4000);
        const atSignIn = O.pushed;
        const f = await openChat(O);
        await sleep(3000);
        const gate = await gateOf(O);
        hold(!gate, `Chat stands at ${gate}`);
        hold(O.asked.length === 0, `it was asked: ${O.asked.join(" | ")}`);
        hold(O.pushed === atSignIn, `opening Chat pushed ${O.pushed - atSignIn} transaction(s)`);
        let roots = "?";
        for (const token of [...O.seenTokens].reverse()) {
            const j = await (await fetch(`${originOf("key-roots")}/graphql`, { method: "POST", headers: { "Content-Type": "application/graphql", Authorization: token }, body: `{ roots(account: "${old}") { state roots { version setAt } } }` })).json().catch(() => null);
            if (j?.data?.roots) {
                roots = JSON.stringify(j.data.roots);
                break;
            }
        }
        return `signing in pushed ${atSignIn} transaction(s); opening Chat pushed 0; its key roots on the chain: ${roots}; the page: ${flat(await f.locator("body").innerText()).slice(0, 120)}`;
    });
    await step(`P: its conversation of before the switch (with ${was.with}) is not there: the list starts empty`, async () => {
        const text = flat(await F(O).locator("body").innerText());
        for (const line of was.said) hold(!text.includes(line), `"${line}" is shown`);
        hold(await F(O).locator('[data-testid="list-empty"]').isVisible(), `the list: ${text.slice(0, 200)}`);
        return `the list says: ${flat(await F(O).locator('[data-testid="list-empty"]').innerText())}`;
    });
    await step(`P: ${fresh} signs up and opens Chat`, async () => {
        await signUp(N, fresh);
        await openChat(N);
    });
    await step(`P: ${old} writes to ${fresh}: Sent; ${fresh} has it, answers, and ${old} reads the answer (both directions, under the key roots)`, async () => {
        await writeTo(O, fresh, "after the switch, one");
        const how = await openWith(N, old);
        await wait("the text", () => msg(N, "after the switch, one").first().isVisible(), 30000);
        await send(N, "after the switch, two");
        await wait(`the answer on ${old}'s page`, () => msg(O, "after the switch, two").first().isVisible(), 60000);
        return `it came to ${fresh} as ${how}; ${old} pushed ${O.pushed} transaction(s) in all`;
    });
    await step(`P: ${old} is marked used in the accounts file`, async () => {
        const now = JSON.parse(fs.readFileSync(ACCOUNTS_FILE, "utf8"));
        now[old].preSwitch.used = new Date().toISOString();
        fs.writeFileSync(ACCOUNTS_FILE, JSON.stringify(now, null, 1), { mode: 0o600 });
    });
    await closeDevice(O);
    await closeDevice(N);

    // ================================================================ (i): own-device sync, the first device open
    const X1 = await device(browser, "mine-1");
    const Y = await device(browser, "peer");
    await step(`i: ${mine} and ${peer} sign up, open Chat, and talk in both directions`, async () => {
        await signUp(X1, mine);
        await signUp(Y, peer);
        await openChat(X1);
        await openChat(Y);
        await writeTo(X1, peer, "from my first device");
        await openWith(Y, mine);
        await wait("the text", () => msg(Y, "from my first device").first().isVisible(), 30000);
        await send(Y, "an answer to it");
        await wait("the answer", () => msg(X1, "an answer to it").first().isVisible(), 60000);
    });
    const X2 = await device(browser, "mine-2");
    await step(`i: with the first device OPEN, ${mine} signs in on a SECOND device: nothing asked, nothing pushed, and the conversation is there with both messages (from the first device, over the account's own channel)`, async () => {
        await signIn(X2, mine);
        await openChat(X2);
        const row = F(X2).locator('[data-testid="conv-row"]', { hasText: peer });
        await wait("the conversation's row on the second device", () => row.first().isVisible(), 90000);
        await row.first().click();
        await wait("my message there", () => msg(X2, "from my first device").first().isVisible(), 60000);
        await wait("the answer there", () => msg(X2, "an answer to it").first().isVisible(), 60000);
        hold(/\bmine\b/.test((await msg(X2, "from my first device").first().getAttribute("class")) ?? ""), "the message is not shown as the account's own");
        hold(X2.asked.length === 0, `it was asked: ${X2.asked.join(" | ")}`);
        return `second device: ${X2.pushed} transaction(s) pushed, ${X2.asked.length} question(s)`;
    });

    // ================================================================ (ii): the mailbox, every earlier device closed
    await step(`ii: BOTH devices of ${mine} are closed entirely; ${peer} writes: Sent, and it stays Sent (nobody is there to take it)`, async () => {
        await closeDevice(X1);
        await closeDevice(X2);
        await sleep(2000);
        const before = Y.pushed;
        await send(Y, "sealed before your third device existed");
        await sleep(4000);
        const state = await msg(Y, "sealed before your third device existed").first().getAttribute("data-state");
        hold(state === "sent", `the bubble says ${state}`);
        hold(Y.pushed - before >= 1, "no transaction carried it: it did not go by the mailbox");
        return `${peer} pushed ${Y.pushed - before} transaction(s): the mail is on the chain`;
    });
    const X3 = await device(browser, "mine-3");
    await step(`ii: ${mine} signs in on a device that did not exist when it was sealed, the others closed: the message is read there`, async () => {
        await signIn(X3, mine);
        await openChat(X3);
        const gate = await gateOf(X3);
        hold(!gate, `Chat stands at ${gate}`);
        const how = await openWith(X3, peer);
        await wait("the text", () => msg(X3, "sealed before your third device existed").first().isVisible(), 60000);
        hold(X3.asked.length === 0, `it was asked: ${X3.asked.join(" | ")}`);
        return `it came as ${how}; the device was asked ${X3.asked.length} question(s)`;
    });
    await step(`ii: ${peer} sees it delivered or read, and an answer from the new device reaches ${peer}`, async () => {
        await wait("the mark", async () => ["delivered", "read"].includes(await msg(Y, "sealed before your third device existed").first().getAttribute("data-state")), 60000);
        await send(X3, "read on a new device");
        await wait("the answer", () => msg(Y, "read on a new device").first().isVisible(), 60000);
        return `the bubble at ${peer}: ${await msg(Y, "sealed before your third device existed").first().getAttribute("data-state")}`;
    });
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
