// sizes.mjs: what a send by the mailbox costs for a short message, 4 kB and 60 kB of text, on a scratch chain.
//
//   node sizes.mjs            (run it on the build before a change and after: the lines are the measurement)
//
// One new account writes to another three times, as a person does it (the dock, the app's frame); around each send:
// the transactions pushed and the fuel taken (the node's own meter, units). The text is words in a random order
// (the same every run): it compresses better than prose (about 4 to 1 against prose's 3 to 1).
const LIB = process.env.MAIL_E2E_LIB ?? "/Users/dlarimer/agents/app/forum-build/mail/notes/e2e/chat-lib.mjs";
const { launch, newDevice, signUp, openApp, testName, originOf, sleep, until } = await import(LIB);

const WORDS = "the meeting on Friday is moved to noon because council passed a budget that nobody expected and we need figures before then please confirm".split(" ");
const text = (bytes) => {
    let out = "";
    let n = 7n;
    while (out.length < bytes) {
        n = (n * 6364136223846793005n + 1442695040888963407n) & 0xffffffffffffffffn;
        out += WORDS[Number((n >> 33n) % BigInt(WORDS.length))] + ((n >> 20n) % 11n === 0n ? "\n" : " ");
    }
    return out.slice(0, bytes);
};
const watch = (d) => {
    d.pushed = [];
    d.seenTokens = new Set();
    d.context.on("request", (r) => {
        const url = new URL(r.url());
        const auth = r.headers()["authorization"];
        if (auth) (d.seenTokens.delete(auth), d.seenTokens.add(auth));
        if (r.method() === "POST" && /push_transaction|\/push/.test(url.pathname)) d.pushed.push(url.pathname);
    });
    return d;
};
const resources = async (device) => {
    for (const token of [device.vserverToken, ...[...device.seenTokens].reverse()].filter(Boolean)) {
        const r = await fetch(`${originOf("vserver")}/graphql`, { method: "POST", headers: { "Content-Type": "application/graphql", Authorization: token }, body: `{ userResources(account: "${device.account}") { balance balanceUnits } }` }).catch(() => null);
        const j = await r?.json().catch(() => null);
        if (j?.data?.userResources) return ((device.vserverToken = token), j.data.userResources);
    }
    return null;
};
const sheets = (d) => {
    void (async () => {
        while (!d.closed) {
            await sleep(250);
            const sheet = d.page.frames().find((f) => f.url().includes("/approve.html") && !f.isDetached());
            await sheet?.locator("button", { hasText: /^Allow/ }).first().click({ timeout: 2000 }).catch(() => {});
        }
    })();
    return d;
};

const [alice, bob] = [testName("sizeal"), testName("sizebo")];
const browser = await launch();
const A = sheets(watch(await newDevice(browser, { label: "alice" })));
const B = await newDevice(browser, { label: "bob" });
let failed = 0;
try {
    await signUp(A, alice);
    await signUp(B, bob);
    const fa = await openApp(A, "mail", { ready: async (f) => (await f.locator(".mail").count()) > 0 });
    // (His keys are published by his dock shortly after he signs up.)
    await until("his keys", async () => {
        await fa.locator(".side .write").click();
        const field = fa.locator('.people[data-people="To"] input');
        await field.fill(bob);
        const option = fa.locator(".suggest li", { hasText: bob });
        const ok = await until("a suggestion", () => option.isVisible(), 8000).then(async () => !/not set up/.test(await option.innerText()), () => false);
        await fa.locator('.compose .tools button[aria-label^="Discard"]').click();
        return ok || undefined;
    }, 120000, 1500);
    // HIDE=off: she turns "Hide message length" off first (Settings), so what the chain keeps is not padded.
    if (process.env.HIDE === "off") {
        await fa.locator(".side button", { hasText: "Settings" }).click();
        const tick = fa.locator('.settings input[aria-label="Hide message length"]');
        await tick.waitFor();
        await tick.uncheck();
        await until("saved", async () => /Saved/.test(await fa.locator(".toast").innerText().catch(() => "")) || undefined, 30000);
        console.log(`SETTING hide message length: off; note: ${(await fa.locator("[data-settings-note]").innerText().catch(() => "(none: in Files)")).trim()}`);
        await fa.locator('.settings [aria-label="Back to the mail"]').click();
    }
    for (const [name, bytes] of [["a first one (not counted: the first send of a new page)", 100], ["4 kB", 4000], ["60 kB", 60000], ["short (21 bytes)", 21]]) {
        try {
            await fa.locator(".side .write").click();
            const field = fa.locator('.people[data-people="To"] input');
            await field.fill(bob);
            await field.press("Enter");
            await fa.locator('input[data-field="line"]').fill(`Size ${name}`);
            await fa.locator('textarea[data-field="body"]').fill(bytes === 21 ? "Are you free at noon?" : text(bytes));
            await sleep(1500);
            const before = { pushed: A.pushed.length, res: await resources(A) };
            await fa.locator(".compose .primary", { hasText: "Send" }).click();
            const said = await until("what the page says", async () => {
                const toast = (await fa.locator(".toast").innerText().catch(() => "")).trim();
                const error = (await fa.locator(".compose .note.failed").innerText().catch(() => "")).trim();
                return toast === "Sent" ? "Sent" : error || undefined;
            }, 90000);
            await sleep(2500);
            const now = await resources(A);
            console.log(`SIZE ${name}: ${said}; ${A.pushed.length - before.pushed} transaction(s), ${BigInt(before.res.balanceUnits) - BigInt(now.balanceUnits)} units`);
            if (said !== "Sent") await fa.locator('.compose .tools button[aria-label^="Discard"]').click().catch(() => {});
        } catch (e) {
            failed++;
            console.log(`SIZE ${name}: FAILED ${e.message.split("\n")[0]}`);
        }
    }
} finally {
    A.closed = true;
    await browser.close();
}
process.exit(failed ? 1 : 0);
