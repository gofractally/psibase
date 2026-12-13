// attach-cost.mjs: what keeping a file costs, measured: one new account attaches 1 MiB with a new account's fuel
// (the refusal, in the node's words, from the plugin's log), then with fuel from the scratch chain's producer; then 3 MiB.
// (The helpers are walk.mjs's.)
//
//   MAIL_E2E_LIB=<…/notes/e2e/chat-lib.mjs> SHOTS=<dir> node walk.mjs
//
// Two NEW accounts are signed up (the passkey is Chromium's virtual authenticator; nothing else is automated: every
// step is pressed and typed as a person does it, inside the app's frame in the dock). Neither account does anything
// about keys. PASS/FAIL lines; COST lines (transactions pushed and fuel, measured around one thing done); exit 1 on a FAIL.
import fs from "node:fs";
import path from "node:path";

const LIB = process.env.MAIL_E2E_LIB ?? "/Users/dlarimer/agents/app/forum-build/mail/notes/e2e/chat-lib.mjs";
const { launch, newDevice, signUp, signIn, openApp, testName, originOf, sleep, until, fund } = await import(LIB);
const SHOTS = process.env.SHOTS ?? "/Users/dlarimer/agents/app/forum-build/mail/shots";
fs.mkdirSync(SHOTS, { recursive: true });
/** An account of the chain that never published key roots (made by the node's own tool, never signed in). */
const NO_ROOTS = process.env.NO_ROOTS ?? "walkera";

let failed = 0;
let passed = 0;
const say = (ok, what, detail = "") => {
    ok ? passed++ : failed++;
    console.log(`${ok ? "PASS" : "FAIL"} ${what}${detail ? `  [${detail}]` : ""}`);
    return ok;
};
const step = async (what, fn) => {
    try {
        return say(true, what, (await fn()) ?? "");
    } catch (e) {
        // (What each device showed when it went wrong.)
        fails += 1;
        for (const d of devices) await d.page.screenshot({ path: path.join(SHOTS, `failed-${fails}-${d.label}.png`) }).catch(() => {});
        return say(false, what, e.message.split("\n")[0].slice(0, 600));
    }
};
let fails = 0;
const devices = [];
const hold = (ok, text) => {
    if (!ok) throw new Error(text);
};
const flat = (text) => text.replace(/\s+/g, " ").trim();
const shot = async (device, name) => device.page.screenshot({ path: path.join(SHOTS, `${name}.png`) });

const watch = (d) => {
    devices.push(d);
    // (The plugin runs in a worker: its log lines are heard there.)
    d.page.on("worker", (w) => w.on("console", (m) => d.log.push(`[worker.${m.type()}] ${m.text().slice(0, 1500)}`)));
    d.context.on("console", (m) => /refused/i.test(m.text()) && d.log.push(`[context.${m.type()}] ${m.text().slice(0, 1500)}`));
    d.pushed = [];
    d.seenTokens = new Set();
    d.context.on("request", (r) => {
        const url = new URL(r.url());
        const auth = r.headers()["authorization"];
        if (auth) (d.seenTokens.delete(auth), d.seenTokens.add(auth));
        if (r.method() === "POST" && /push_transaction|\/push/.test(url.pathname)) d.pushed.push(`${url.host.split(".")[0]}${url.pathname}`);
    });
    return d;
};
const resources = async (device) => {
    for (const token of [device.vserverToken, ...[...device.seenTokens].reverse()].filter(Boolean)) {
        const r = await fetch(`${originOf("vserver")}/graphql`, { method: "POST", headers: { "Content-Type": "application/graphql", Authorization: token }, body: `{ userResources(account: "${device.account}") { balance balanceUnits } }` });
        const j = await r.json().catch(() => null);
        if (j?.data?.userResources) return ((device.vserverToken = token), j.data.userResources);
    }
    return null;
};
const meter = async (device) => {
    const before = { pushed: device.pushed.length, res: await resources(device) };
    return async () => {
        await sleep(1500);
        const now = await resources(device);
        const fuel = before.res && now ? (Number(before.res.balance) - Number(now.balance)).toFixed(4) : "?";
        const units = before.res && now && before.res.balanceUnits != null ? ` (${BigInt(before.res.balanceUnits) - BigInt(now.balanceUnits)} units)` : "";
        return `${device.pushed.length - before.pushed} transaction(s), ${fuel} PSI of fuel${units}`;
    };
};

/**
 * WHAT A PERSON IS ASKED BY OTHER APPS while they use ChainMail (a sheet of that app over the page): each is kept
 * in `asked`, and answered as a person who agrees answers, with its "Allow ..." button.
 */
const asked = [];
const answerSheets = (d) => {
    const seen = new Set();
    void (async () => {
        while (!d.closed) {
            await sleep(250);
            try {
                const sheet = d.page.frames().find((f) => f.url().includes("/approve.html") && !f.isDetached());
                if (!sheet) continue;
                const allow = sheet.locator("button", { hasText: /^Allow/ }).first();
                if (!(await allow.isVisible().catch(() => false))) continue;
                const text = flat(await sheet.locator("body").innerText({ timeout: 2000 }).catch(() => ""));
                if (!seen.has(sheet.url())) asked.push(`${d.label}: ${new URL(sheet.url()).host.split(".")[0]} asked "${text.slice(0, 160)}"`);
                seen.add(sheet.url());
                // (A person may give Files' question another amount than the app asked for: `d.give`.)
                if (d.give && sheet.url().includes("//ipfs.")) {
                    d.fileAsked = flat(await sheet.locator("#amount").inputValue().catch(() => "")) + " " + (await sheet.locator("#unit").inputValue().catch(() => ""));
                    await sheet.locator("#amount").fill(d.give.amount);
                    await sheet.locator("#unit").selectOption(d.give.unit);
                }
                await allow.click({ timeout: 5000 });
            } catch {
                // (The page went on meanwhile: looked at again.)
            }
        }
    })();
    return d;
};

const openMail = (device, at = "/") => openApp(device, "mail", { path: at, ready: async (f) => (await f.locator(".mail, .screen").count()) > 0 });
const shell = (frame) => until("the mail is open", async () => (await frame.locator(".mail").count()) > 0, 90000);
const toast = (frame, re) => until(`the page says ${re}`, async () => re.test(await frame.locator(".toast").innerText().catch(() => "")), 60000);
const line = (frame, subject) => frame.locator(".line", { hasText: subject });
const write = async (frame, { to, subject, body, bcc }) => {
    await frame.locator(".side .write, .fab").locator("visible=true").first().click();
    const field = frame.locator('.people[data-people="To"] input');
    for (const who of to) {
        await field.fill(who);
        await field.press("Enter");
    }
    if (bcc) {
        await frame.locator("button.copies").click();
        await frame.locator('.people[data-people="Bcc"] input').fill(bcc);
        await frame.locator('.people[data-people="Bcc"] input').press("Enter");
    }
    await frame.locator('input[data-field="line"]').fill(subject);
    await frame.locator('textarea[data-field="body"]').fill(body);
};
const pressSend = (frame) => frame.locator(".compose .primary", { hasText: "Send" }).click();


const alice = process.argv[2] ?? testName("mailco");
console.log(`account: ${alice}   chain: ${originOf("home")}`);
const browser = await launch();
const A = answerSheets(watch(await newDevice(browser, { label: "cost" })));
const billed = async (last) => {
    for (const token of [A.vserverToken, ...[...A.seenTokens].reverse()].filter(Boolean)) {
        const r = await fetch(`${originOf("vserver")}/graphql`, { method: "POST", headers: { "Content-Type": "application/graphql", Authorization: token }, body: `{ billedHistory(account: "${alice}", last: ${last}) { nodes { block netBytes cpuMs diskBytes diskAdded diskRemoved writeOnlyBytes netCost cpuCost diskCost cost credit } } userResources(account: "${alice}") { balance bufferCapacity autoFillThresholdPercent } }` }).then((x) => x.json()).catch((e) => ({ errors: String(e) }));
        if (r?.data?.billedHistory) return r.data;
        console.log(`(billed history not read with one token: ${JSON.stringify(r?.errors ?? r).slice(0, 200)})`);
    }
    return null;
};
const attachOnce = async (fa, file, ms = 180000) => {
    await fa.locator(".compose input[type=file]").setInputFiles(file);
    return until("the file in the message, or what the page says", async () => {
        if ((await fa.locator(".files li", { hasText: file.name }).count()) === 1) return "kept";
        const said = flat(await fa.locator(".compose .note.failed").first().innerText().catch(() => ""));
        if (/Files is asking/.test(said)) {
            await fa.locator(".note.room").getByRole("button", { name: "Try again" }).click().catch(() => {});
            return undefined;
        }
        return said || undefined;
    }, ms, 1000);
};
const words = (from) => {
    for (const l of A.log.slice(from).filter((l) => /refused/i.test(l))) console.log(`NODE'S WORDS ${l}`);
    return A.log.length;
};
try {
    await signUp(A, alice);
    const fa = await openMail(A, "/");
    await shell(fa);
    await fa.locator(".side .write, .fab").locator("visible=true").first().click();
    await fa.locator(".compose").waitFor();
    await resources(A);
    console.log(`FUEL of a new account: ${JSON.stringify((await billed(1))?.userResources)}`);
    const one = { name: "one.png", mimeType: "image/png", buffer: Buffer.alloc(1024 * 1024, 7) };
    console.log(`1 MiB with a new account's fuel: the page says "${await attachOnce(fa, one)}"`);
    let seen = words(0);
    for (let n = 0; n < 15; n += 1) fund(alice);
    await sleep(4000);
    console.log(`FUEL after the producer gave 1500 PSI: ${JSON.stringify((await billed(1))?.userResources)}`);
    let done = await meter(A);
    console.log(`1 MiB again: "${await attachOnce(fa, one)}"; ${await done()}`);
    seen = words(seen);
    done = await meter(A);
    const three = { name: "three.png", mimeType: "image/png", buffer: Buffer.alloc(3 * 1024 * 1024, 9) };
    console.log(`3 MiB: "${await attachOnce(fa, three, 300000)}"; ${await done()}`);
    words(seen);
    const all = await billed(20);
    for (const n of all?.billedHistory?.nodes ?? []) console.log(`BILLED block ${n.block}: net ${n.netBytes} B = ${n.netCost}; cpu ${n.cpuMs} ms = ${n.cpuCost}; disk ${n.diskBytes} billed bytes (+${n.diskAdded} -${n.diskRemoved}, write-only ${n.writeOnlyBytes}) = ${n.diskCost}; total ${n.cost}; credit ${n.credit}`);
    console.log(`FUEL at the end: ${JSON.stringify(all?.userResources)}`);
    await shot(A, "attach-cost");
} catch (e) {
    console.log(`FAILED ${e.message.split("\n")[0]}`);
    await shot(A, "attach-cost-failed").catch(() => {});
} finally {
    fs.writeFileSync(path.join(SHOTS, "attach-cost.log"), A.log.join("\n"));
    await browser.close();
}
