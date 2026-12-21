// stage-c.mjs: THE DIRECT CHANNEL BETWEEN TWO DEVICES, INTRODUCED BY THE CHAIN'S SIGNAL, as brand-new accounts, in
// Home, on a chain started as an operator starts one (chat-lib.mjs: the browser, the devices with a software passkey
// each, the sign-up, the app opened, the end of a run).
//
//   PSIBASE_HOST=<host> PSIBASE_CA=<the directory that holds ca.pem> [HASHED_USER=1] [WALK_BROWSER=webkit]
//       node packages/user/Chat/e2e/stage-c.mjs <https-port>
//
// NEEDS: the Chat package installed; the host's sign-up open with two invitations. NO INTRODUCER is needed, and none
// is used: the walk takes the word `peer` out of what the dock's hello says it carries, on its way to Chat's page (a
// script of the walk's in the frame, before the page's own; the page has no switch), and the page does what it does
// in any dock without one: the chain introduces.
//
// WHAT IT HOLDS, and no other walk of this folder does:
//   - NO CHANNEL IS MADE FOR A REQUEST: with a first message shown as a request, neither device has a connection.
//   - THE CHAIN'S SIGNAL CONNECTS: once the request is accepted and answered (by the mailbox), a verified channel
//     comes up between the two devices, the same on both, introduced by the chain; both heads say "Direct".
//   - OVER THE CHANNEL a message is on the other page in well under a second, its bubble says Delivered, and it is NO
//     TRANSACTION of either device.
//   - TYPING is said on the other page, and goes when the field is emptied.
//   - AWAY: with the other page gone the head says "Direct" no more, and a message goes by the mailbox again: Sent, a
//     transaction of the sender's device.
//
// "NO TRANSACTION" is held by the walk's own devices: each one's requests to the node's `push_transaction` are
// counted. Each account's fuel is asked for by the account's own Home page and held to be the same where the node
// answers; where it refuses, the walk prints NOT RUN with the node's line. Whose transactions the blocks of the span
// hold is not read (NOT RUN, in words).
//
// HOW A CONNECTION IS READ: `channels` and `status` of the app's own plugin, asked in the app's frame through the page
// library the page was loaded with (`/common/common-lib.js`), and the head's "Direct" (`data-route`).
//
// ONE MACHINE: every device here is a context of one browser, so the candidates are this machine's own addresses and
// nothing is said of two networks, a NAT, STUN or TURN. Chromium is started so that it gives those addresses as they
// are: behind names of the local network (mDNS) the two contexts did not connect in the walk's browser.
//
// Two NEW accounts each run (names with a digit; readable, or hashed with HASHED_USER=1: an account the page or the
// plugin shows is compared under either of its texts). PASS / FAIL lines; exit 1 on any FAIL, on a RED (a press on
// something that is not in the window) and on a refused passkey prompt. Pictures: the run folder (chat-lib.mjs).
import path from "node:path";

import { appFrame, byAccount, finish, isAccount, kindWords, launch, newDevice, openChat, originOf, press, runFolder, saysAccount, sheetOf, signUp, sleep, TAG, testName, textsOf, until } from "./chat-lib.mjs";

const SHOTS = runFolder("stage-c");

let failed = 0;
const say = (ok, what, detail = "") => {
    if (!ok) failed++;
    console.log(`${ok ? "PASS" : "FAIL"} ${what}${detail ? `  [${detail}]` : ""}`);
    return ok;
};
const note = (text) => console.log(`     ${text}`);
const flat = (text) => (text ?? "").replace(/\s+/g, " ").trim();
const hold = (ok, text) => {
    if (!ok) throw new Error(text);
};
const devices = [];
const shot = (d, name) => d.page.screenshot({ path: path.join(SHOTS, `${name}.png`) }).catch(() => undefined);
const F = (d) => appFrame(d, "chat");
const step = async (what, fn) => {
    const t0 = Date.now();
    try {
        const detail = await fn();
        return say(true, what, `${detail ? `${detail}; ` : ""}${((Date.now() - t0) / 1000).toFixed(1)} s`);
    } catch (e) {
        say(false, what, String(e.message ?? e).split("\n")[0].slice(0, 600));
        for (const d of devices) {
            await shot(d, `fail-${failed}-${d.label}`);
            const frame = F(d);
            note(`${d.label} shows: ${frame ? flat(await frame.locator("body").innerText({ timeout: 3000 }).catch(() => "?")).slice(0, 400) : "(no Chat frame)"}; its plugin's connections: ${JSON.stringify(await channelsOf(d).catch(() => "?"))}`);
        }
        return false;
    }
};

/** For as long as the device is open, the questions other apps put over Chat on a first run are answered by the sheet's own "Allow ..." button. (Which questions a first run raises is first-run.mjs's proof.) */
const watch = (d) => {
    d.watching = (async () => {
        while (!d.closed) {
            await sleep(200);
            try {
                const sheet = sheetOf(d);
                if (!sheet) continue;
                const allow = sheet.locator("button:visible", { hasText: /^Allow/ }).first();
                if (!(await allow.count())) continue;
                await press(allow);
                await until("the sheet to go", () => sheetOf(d) !== sheet || sheet.isDetached(), 3000, 100).catch(() => undefined);
            } catch {
                // (The page went on meanwhile: looked at again.)
            }
        }
    })();
};
/** A device in a dock that says it has no introducer, with what this walk counts: the transactions its pages pushed. */
const device = async (browser, label) => {
    const d = await newDevice(browser, { width: 1280, height: 800, label });
    devices.push(d);
    d.closed = false;
    d.pushed = 0;
    d.context.on("request", (r) => {
        if (r.method() === "POST" && new URL(r.url()).pathname.endsWith("/push_transaction")) d.pushed++;
    });
    await d.context.addInitScript(() => {
        if (!location.host.startsWith("chat.")) return;
        // (Before the page's own listener: what the dock says it carries, less `peer`.)
        window.addEventListener("message", (event) => {
            const said = event.data;
            if (said && typeof said === "object" && Array.isArray(said.carries)) said.carries = said.carries.filter((what) => what !== "peer");
        });
    });
    watch(d);
    return d;
};

const SENT = ["sent", "delivered", "read"];
const wait = (what, fn, ms = 30000, every = 200) => until(what, fn, ms, every);
const at = (d, id) => F(d).locator(`[data-testid="${id}"]`);
const person = (d, account) => F(d).locator(byAccount("person", "data-person", account));
const named = (account) => new RegExp(textsOf(account).map((text) => text.replace(/[.*+?^${}()|[\]\\#]/g, "\\$&")).join("|"));
const msg = (d, text) => F(d).locator('[data-testid="message"]', { hasText: text });
const stateOf = (d, text) => msg(d, text).first().getAttribute("data-state");
const type = async (d, text) => {
    const box = at(d, "composer-text");
    await wait("the field to write in", () => box.isVisible());
    await press(box);
    await box.pressSequentially(text, { delay: 5 });
};
/** Writes `text` and presses Send. When the press was made. */
const send = async (d, text) => {
    await type(d, text);
    await press(at(d, "send"));
    return Date.now();
};
/** Shown on `d` how long after `since`: looked at every 20 ms. */
const shownAfter = async (d, text, since, ms = 20000) => {
    await until(`"${text}" on ${d.label}'s page`, async () => ((await msg(d, text).count()) > 0 ? true : undefined), ms, 20);
    return Date.now() - since;
};
/** What the app's own plugin answers to a query that takes nothing (`channels`, `status`), asked in the app's frame through the page library. */
const chatSays = (d, what) => F(d).evaluate(async (what) => (await import("/common/common-lib.js")).clientPlugin().call(what, {}), what);
const channelsOf = async (d) => (F(d) ? await chatSays(d, "channels") : []);
/** A verified channel to `account` that the chain introduced. */
const verifiedTo = async (d, account) => (await channelsOf(d)).find((c) => isAccount(c.account, account) && c.verified && c.via === "chain");
/** What the conversation's head says of how it travels: "Direct", or nothing. */
const routeOf = async (d) => ((await at(d, "route").count()) ? flat(await at(d, "route").first().innerText()) : "");
/**
 * The account's fuel as the node says it to the account's own Home page (Home's own way to a service's queries);
 * `why`: the node's line where it does not say it.
 */
const fuelOf = (d) =>
    d.page
        .evaluate(async (account) => {
            const answer = await fetch("/proxy/vserver/graphql", { method: "POST", headers: { "Content-Type": "application/graphql" }, body: `{ userResources(account: ${JSON.stringify(account)}) { balance } }` });
            const said = await answer.json().catch(() => null);
            const balance = said?.data?.userResources?.balance;
            return balance === undefined || balance === null ? { why: said?.errors?.[0]?.message ?? `HTTP ${answer.status}` } : { balance: String(balance) };
        }, d.account)
        .catch((e) => ({ why: String(e.message ?? e).split("\n")[0] }));
const notRun = new Set();
/**
 * WHAT SOMETHING COST THE WALK'S OWN DEVICES AND ACCOUNTS, from now until `done()` (which watches four more seconds):
 * the transactions each device pushed, and each account's fuel where the node says it to the account.
 */
const meter = async (list) => {
    const before = await Promise.all(list.map(async (d) => ({ d, pushed: d.pushed, fuel: await fuelOf(d) })));
    return async () => {
        await sleep(4000);
        return Promise.all(
            before.map(async ({ d, pushed, fuel }) => {
                const now = await fuelOf(d);
                if (fuel.why || now.why) notRun.add(`${d.account}'s fuel before and after, asked for by ${d.account}'s own Home page: the node says "${fuel.why ?? now.why}"`);
                return { label: d.label, transactions: d.pushed - pushed, fuel: fuel.why || now.why ? null : [fuel.balance, now.balance] };
            }),
        );
    };
};
const costWords = (rows) => rows.map((r) => `${r.label}: ${r.transactions} transaction(s), fuel ${r.fuel ? `${r.fuel[0]} -> ${r.fuel[1]}` : "not said to the account"}`).join("; ");
const free = (rows) => rows.every((r) => r.transactions === 0 && (!r.fuel || r.fuel[0] === r.fuel[1]));

// ------------------------------------------------------------------ the walk

const [carol, dave] = [testName("c"), testName("d")];
console.log(`${TAG} accounts: ${carol}, ${dave}   chain: ${originOf("home")}`);
console.log(`${TAG} ${kindWords(carol, dave)}`);
const browser = await launch({ args: ["--disable-features=LocalNetworkAccessChecks,WebRtcHideLocalIpsWithMdns"] });
const C = await device(browser, "carol");
const D = await device(browser, "dave");

try {
    for (const [d, name] of [[C, carol], [D, dave]]) {
        if (!(await step(`${name} signs up and opens Chat in a dock that says it has no introducer: the plugin says the chain introduces`, async () => {
            await signUp(d, name);
            const f = await openChat(d);
            await wait("the empty list", () => f.locator('[data-testid="list-empty"]').isVisible(), 60000);
            const status = await wait("the plugin to say who introduces", async () => {
                const said = await chatSays(d, "status");
                return said.introducer === "chain" ? said : undefined;
            }, 30000).catch(async () => chatSays(d, "status"));
            hold(status.introducer === "chain" && isAccount(status.user, name), `the plugin says: ${JSON.stringify(status)}`);
            return `the plugin says introducer "${status.introducer}"`;
        }))) throw new Error("stopped");
    }

    // ============================================================ a request: no channel
    await step(`${carol} writes to ${dave} for the first time: a request on his page, and NO CHANNEL is made for a request`, async () => {
        await press(at(C, "nav-new"));
        await wait("the picker", () => at(C, "people-filter").isVisible());
        await at(C, "people-filter").pressSequentially(dave, { delay: 25 });
        await wait(`${dave} in the picker`, () => person(C, dave).isVisible(), 20000);
        await press(person(C, dave));
        await send(C, "hi dave");
        await wait("Sent", async () => SENT.includes(await stateOf(C, "hi dave")), 40000);
        await wait("the request", () => F(D).locator('[data-testid="request-row"]', { hasText: named(carol) }).first().isVisible(), 90000);
        // (For three seconds with the request shown: neither device has a connection.)
        await sleep(3000);
        const [hers, his] = [await channelsOf(C), await channelsOf(D)];
        hold(hers.length === 0 && his.length === 0, `connections before he accepted: ${JSON.stringify([hers, his])}`);
        hold((await routeOf(C)) === "", `her head says: ${await routeOf(C)}`);
    });

    // ============================================================ the chain's signal
    if (!(await step(`${dave} accepts and answers, by the mailbox: the two devices connect by the chain's signal, a verified channel that is the same on both`, async () => {
        const pushed = [C.pushed, D.pushed];
        const t0 = Date.now();
        await press(F(D).locator('[data-testid="request-row"]', { hasText: named(carol) }).first().locator("button", { hasText: /^Accept$/ }));
        await wait("the message on his page", () => msg(D, "hi dave").first().isVisible(), 60000);
        await send(D, "hello carol");
        await wait("his answer on her page", () => msg(C, "hello carol").first().isVisible(), 60000);
        const hers = await wait("a verified channel on her device, introduced by the chain", () => verifiedTo(C, dave), 90000);
        const his = await wait("the same on his device", () => verifiedTo(D, carol), 30000);
        const took = Date.now() - t0;
        hold(hers.cid === his.cid && !hers.own && !his.own, `the channels: ${JSON.stringify([hers, his])}`);
        return `${took} ms from Accept to the channel being verified on both; introductions by the chain, bytes out/in: ${carol} ${hers.intro_out}/${hers.intro_in}, ${dave} ${his.intro_out}/${his.intro_in}; transactions meanwhile (the answer, the marks, the hellos beside them): ${carol} ${C.pushed - pushed[0]}, ${dave} ${D.pushed - pushed[1]}`;
    }))) throw new Error("stopped");
    await step(`both heads say Direct, and how the channel travels`, async () => {
        await wait("Direct on her head", async () => (await routeOf(C)) === "Direct", 20000);
        await wait("Direct on his head", async () => (await routeOf(D)) === "Direct", 20000);
        const travels = [await at(C, "route").first().getAttribute("data-route"), await at(D, "route").first().getAttribute("data-route")];
        hold(travels.every((r) => r === "direct" || r === "relayed"), `the heads do not say how the channel travels: ${JSON.stringify(travels)}`);
        await shot(C, "carol-direct");
        return `the connection's own statistics say: ${travels.join(", ")}`;
    });

    // ============================================================ over the channel
    await step(`over the channel a message is on the other page in well under a second, its bubble says Delivered, and it is NO TRANSACTION of either device`, async () => {
        const done = await meter([C, D]);
        const first = await shownAfter(D, "direct one", await send(C, "direct one"));
        await wait("Delivered on her bubble", async () => (await stateOf(C, "direct one")) === "delivered", 15000, 20);
        const second = await shownAfter(C, "direct two", await send(D, "direct two"));
        await wait("Delivered on his bubble", async () => (await stateOf(D, "direct two")) === "delivered", 15000, 20);
        const cost = await done();
        hold(first < 1000 && second < 1000, `shown after ${first} and ${second} ms`);
        hold(free(cost), `it cost something: ${costWords(cost)}`);
        return `Send -> shown on the other page: ${first} ms, and ${second} ms the other way; ${costWords(cost)}`;
    });

    // ============================================================ typing
    await step(`${carol} types: ${dave}'s page says so; she empties the field: it goes`, async () => {
        const t0 = Date.now();
        await type(C, "thinking");
        await wait("the line that says she types", () => at(D, "typing").isVisible(), 5000, 20);
        const took = Date.now() - t0;
        const said = flat(await at(D, "typing").innerText());
        hold(saysAccount(said, carol) && /typing/.test(said), `it says: ${said}`);
        await at(C, "composer-text").fill("");
        await wait("the line to go", async () => (await at(D, "typing").count()) === 0, 10000, 50);
        return `his page said "${said}" ${took} ms after her first key`;
    });

    // ============================================================ away
    await step(`${dave}'s page is gone: ${carol}'s head says Direct no more, and her next message goes by the mailbox: Sent, a transaction of her device`, async () => {
        await D.page.goto("about:blank");
        await wait("her head to say Direct no more", async () => (await routeOf(C)) === "", 30000);
        const pushed = C.pushed;
        await send(C, "while you were away");
        await wait("Sent", async () => (await stateOf(C, "while you were away")) === "sent", 40000, 50);
        // (For four seconds nobody takes it: it does not go past Sent.)
        await sleep(4000);
        hold((await stateOf(C, "while you were away")) === "sent", `with nobody there it says: ${await stateOf(C, "while you were away")}`);
        hold(C.pushed - pushed >= 1, `her device pushed ${C.pushed - pushed} transaction(s)`);
        return `her device pushed ${C.pushed - pushed} transaction(s) for it`;
    });

    for (const line of notRun) console.log(`NOT RUN ${line}`);
    console.log(`NOT RUN whose transactions the blocks made meanwhile hold: this walk does not read the blocks; "no transaction" above is each device's own requests to the node's push_transaction${notRun.size ? "" : ", and each account's own fuel"}`);
} catch (e) {
    if (e.message !== "stopped") say(false, "the walk", String(e.message ?? e).split("\n")[0]);
} finally {
    for (const d of devices) {
        d.closed = true;
        await d.watching;
    }
}
await finish(failed);
