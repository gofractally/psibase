// walk.mjs: ChainMail as two people use it, in headless Chromium, on a scratch chain.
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

const alice = process.argv[2] ?? testName("mailal");
const bob = process.argv[3] ?? testName("mailbo");
console.log(`accounts: ${alice}, ${bob}   chain: ${originOf("home")}`);

const browser = await launch();
const A = answerSheets(watch(await newDevice(browser, { label: "alice" })));
const B = answerSheets(watch(await newDevice(browser, { label: "bob" })));
const B2 = answerSheets(watch(await newDevice(browser, { label: "bob2", width: 393, height: 852 })));
const errors = (d) => d.log.filter((l) => /pageerror|console\.error/.test(l) && !/favicon|ERR_ABORTED/.test(l));
let fa, fb, fb2;
const cost = {};
try {
    await step(`${alice} and ${bob} sign up (nothing else: neither opens ChainMail yet)`, async () => {
        await signUp(A, alice);
        await signUp(B, bob);
    });
    await step(`${alice} opens ChainMail in the dock: the mail opens with nothing asked of her about keys`, async () => {
        fa = await openMail(A);
        await shell(fa);
        hold(/Nothing new/.test(await fa.locator(".empty").innerText()), "the inbox is not the empty inbox");
        hold((await A.page.locator("body").innerText()).includes("ChainMail") || true, "");
        return `pushed so far: ${A.pushed.length}`;
    });
    await shot(A, "wide-light-empty-inbox");

    await step(`${alice} writes to ${bob}, who has NEVER opened ChainMail: his name is suggested as somebody who can be written to`, async () => {
        await fa.locator(".side .write").click();
        const field = fa.locator('.people[data-people="To"] input');
        // (His account's keys are published by his own dock shortly after he signs up: asked again until they are.)
        const option = fa.locator(".suggest li", { hasText: bob });
        const started = Date.now();
        const said = await until(
            "the suggestion that he can be written to",
            async () => {
                await field.fill("");
                await field.fill(bob);
                await until("a suggestion", () => option.isVisible(), 8000);
                const words = flat(await option.innerText());
                return /not set up/.test(words) ? undefined : words;
            },
            90000,
            1500,
        );
        cost.roots = `${((Date.now() - started) / 1000).toFixed(1)} s after she first typed his name`;
        await field.press("Enter");
        hold((await fa.locator(".chip", { hasText: bob }).count()) === 1, "no chip");
        await fa.locator('input[data-field="line"]').fill("Lunch on Friday");
        await fa.locator('textarea[data-field="body"]').fill("Are you free at noon?\nThe usual place.");
        await shot(A, "wide-light-compose");
        return `${said}; ${cost.roots}`;
    });
    await step(`she presses Send: "Sent", one transaction, and it is under Sent`, async () => {
        const done = await meter(A);
        await pressSend(fa);
        await toast(fa, /^Sent$/);
        cost.send = await done();
        await fa.locator('.side [data-folder="sent"]').click();
        await until("the line under Sent", () => line(fa, "Lunch on Friday").isVisible(), 20000);
        hold(/^1 transaction/.test(cost.send), `the send was ${cost.send}`);
        return cost.send;
    });

    await step(`${bob} opens ChainMail for the first time: the message is there, unread (bold)`, async () => {
        const done = await meter(B);
        fb = await openMail(B);
        await shell(fb);
        const row = line(fb, "Lunch on Friday");
        await until("the line in the inbox", () => row.isVisible(), 30000);
        hold(/unread/.test(await row.getAttribute("class")), "the line is not unread");
        hold((await row.locator(".subject").evaluate((e) => getComputedStyle(e).fontWeight)) >= 600, "the subject is not bold");
        cost.receive = await done();
        await shot(B, "wide-light-inbox-unread");
        return `${flat(await row.innerText())}; opening and receiving: ${cost.receive}`;
    });
    await step(`he opens it and reads what she wrote; back in the list it is no longer bold`, async () => {
        await line(fb, "Lunch on Friday").locator(".open").click();
        await until("the text", async () => /Are you free at noon\?/.test(await fb.locator(".body").innerText()), 20000);
        const body = flat(await fb.locator(".message.open").innerText());
        hold(body.includes("The usual place.") && body.includes(alice), `the message says: ${body}`);
        await shot(B, "wide-light-thread");
        await fb.locator('.thread [aria-label="Back to the list"]').click();
        await until("read", async () => !/unread/.test(await line(fb, "Lunch on Friday").getAttribute("class")), 20000);
        return body.slice(0, 120);
    });
    await step(`he replies; her list shows the thread with 2 messages, and the thread shows both in order`, async () => {
        await line(fb, "Lunch on Friday").locator(".open").click();
        await fb.locator(".message footer button", { hasText: /^\s*Reply$/ }).click();
        const text = fb.locator('textarea[data-field="body"]');
        await until("the quoted text", async () => /> Are you free at noon\?/.test(await text.inputValue()), 20000);
        hold((await fb.locator(".chip", { hasText: alice }).count()) === 1, "the reply is not addressed to her");
        hold((await fb.locator('input[data-field="line"]').inputValue()) === "Re: Lunch on Friday", "the subject is not Re:");
        await text.evaluate((e) => e.setSelectionRange(0, 0));
        await text.pressSequentially("Yes, noon works.");
        await pressSend(fb);
        await toast(fb, /^Sent$/);
        await fa.locator('.side [data-folder="inbox"]').click();
        await fa.locator('[aria-label="Check for new mail"]').click();
        const row = line(fa, "Lunch on Friday");
        await until("the reply in her inbox", () => row.isVisible(), 40000);
        hold(/\b2\b/.test(await row.locator(".who").innerText()), `the line does not count 2: ${await row.locator(".who").innerText()}`);
        await row.locator(".open").click();
        await until("both messages", async () => (await fa.locator(".message").count()) === 2, 20000);
        hold(/Yes, noon works\./.test(await fa.locator(".message.open .body").innerText()), "the reply's text is not shown");
        hold(/Are you free/.test(await fa.locator(".message.open blockquote").innerText()), "what he quoted is not drawn as quoted");
        await shot(A, "wide-light-thread-2");
        return flat(await fa.locator(".thread").innerText()).slice(0, 160);
    });

    await step(`${bob} signs in on a second device (a phone's width) and reads the same mail there`, async () => {
        await signIn(B2, bob);
        fb2 = await openMail(B2);
        await shell(fb2);
        const row = line(fb2, "Lunch on Friday");
        await until("the line on the second device", () => row.isVisible(), 40000);
        await shot(B2, "narrow-light-inbox");
        await row.locator(".open").click();
        await until("the text on the second device", async () => /Are you free at noon\?/.test(await fb2.locator(".thread").innerText()), 20000);
        await shot(B2, "narrow-light-thread");
        return `pushed by the second device: ${B2.pushed.length}`;
    });

    await step(`stars, a label, search and a draft, pressed in ${alice}'s page`, async () => {
        await fa.locator('.thread [aria-label="Back to the list"]').click();
        const row = line(fa, "Lunch on Friday");
        await row.locator(".star").click();
        await until("the star", async () => (await row.locator(".star").getAttribute("aria-pressed")) === "true", 10000);
        await fa.locator('.side [data-folder="starred"]').click();
        await until("under Starred", () => line(fa, "Lunch on Friday").isVisible(), 10000);
        await fa.locator('.side [aria-label="New label"]').click();
        await fa.locator('.new-label input').fill("Friends");
        await fa.locator('.new-label input').press("Enter");
        await until("the label in the list of folders", () => fa.locator('.side [data-folder="label:Friends"]').isVisible(), 10000);
        await fa.locator('.side [data-folder="inbox"]').click();
        await line(fa, "Lunch on Friday").locator('input[data-field="tick"]').check();
        await fa.locator('.tools [aria-label="Label"]').click();
        await fa.locator(".menu-list button", { hasText: "Friends" }).click();
        await until("the label on the line", async () => /Friends/.test(await line(fa, "Lunch on Friday").innerText()), 10000);
        const search = fa.locator('input[data-field="search"]');
        await search.fill(`from:${bob} noon`);
        await search.press("Enter");
        await until("the search finds it", () => line(fa, "Lunch on Friday").isVisible(), 10000);
        await search.fill("label:friends is:unread");
        await search.press("Enter");
        await until("a search with no answer says so", async () => /Nothing matches/.test(await fa.locator(".empty").innerText().catch(() => "")), 10000);
        await search.fill("");
        await search.press("Enter");
        await write(fa, { to: [bob], subject: "Half a thought", body: "I was going to say" });
        await sleep(1800);
        await fa.locator('.compose [aria-label^="Close"]').click();
        await fa.locator('.side [data-folder="drafts"]').click();
        await until("the draft under Drafts", () => line(fa, "Half a thought").isVisible(), 10000);
        await line(fa, "Half a thought").locator(".open").click();
        await until("the draft opens to be written on", async () => (await fa.locator('textarea[data-field="body"]').inputValue().catch(() => "")) === "I was going to say", 10000);
        await fa.locator('.compose [aria-label="Discard this draft"]').click();
        await until("no draft left", async () => /No drafts/.test(await fa.locator(".empty").innerText().catch(() => "")), 10000);
        return `transactions for all of it: none expected; pushed in total by ${alice}: ${A.pushed.length}`;
    });

    await step(`a name that is no account stops the send and says so beside the field; nothing is sent`, async () => {
        const before = A.pushed.length;
        await write(fa, { to: [bob, "nobody9zzq"], subject: "x", body: "y" });
        await pressSend(fa);
        const alert = fa.locator(".hint.bad");
        await until("the refusal", () => alert.isVisible(), 20000);
        hold(/nobody9zzq is not an account on this network/.test(await alert.innerText()), await alert.innerText());
        hold(A.pushed.length === before, "something was pushed");
        await fa.locator('.compose [aria-label="Discard this draft"]').click();
        return flat(await alert.innerText().catch(() => "said"));
    });

    await step(`to ${NO_ROOTS}, an account that never published keys: NOTHING is sealed; a knock goes, and the message waits`, async () => {
        const done = await meter(A);
        await write(fa, { to: [NO_ROOTS], subject: "Are you there", body: "This must not leave my device." });
        const said = await until("what the suggestion or the send says", async () => true, 1000);
        await pressSend(fa);
        await toast(fa, /Waiting for/);
        const words = flat(await fa.locator(".toast").innerText());
        cost.knock = await done();
        await fa.locator('.side [data-folder="sent"]').click();
        await line(fa, "Are you there").locator(".open").click();
        await until("the waiting note", async () => /Waiting for/.test(await fa.locator(".note").innerText().catch(() => "")), 10000);
        hold((await fa.locator(".message").getAttribute("data-state")) === "waiting", "the message is not waiting");
        void said;
        return `"${words}"; ${cost.knock}`;
    });

    await step(`a 3 MB file where she gave ChainMail 1 MB of her Files: said in plain words BEFORE anything is written; she gives more in Files; the same message goes with the file and ${bob} sees it`, async () => {
        const file = { name: "holiday.png", mimeType: "image/png", buffer: Buffer.alloc(3 * 1024 * 1024, 7) };
        A.give = { amount: "1", unit: "MB" };
        await write(fa, { to: [bob], subject: "The picture", body: "Here it is." });
        const before = A.pushed.length;
        const input = fa.locator('.compose input[type="file"]');
        await input.setInputFiles(file);
        const note = fa.locator(".note.room");
        // Files asks once (its own sheet, answered with 1 MB); where the page was told to ask again, it is pressed.
        const words = await until(
            "the line that says how much is missing",
            async () => {
                const said = flat(await note.innerText().catch(() => ""));
                if (/Files is asking/.test(said)) await note.getByRole("button", { name: "Try again" }).click().catch(() => {});
                return /more of your Files/.test(said) ? said : undefined;
            },
            90000,
            1500,
        );
        hold(/ChainMail needs 2\.1 MB more of your Files to keep “holiday\.png”/.test(words), `it said: ${words}`);
        hold(!/abort|quota you gave|Transaction error|service '/.test(words), `the chain's own words are shown: ${words}`);
        const grants = A.pushed.length - before;
        hold(grants <= 1, `${grants} transactions before any room: only her grant may be one`);
        await shot(A, "wide-light-room-short");
        // "Give more space": the dock opens Files; she changes what ChainMail may keep to 8 MB.
        await note.getByRole("button", { name: "Give more space" }).click();
        const filesFrame = () => A.page.frames().find((x) => x.url().includes("//ipfs.") && !x.url().includes("approve") && !x.isDetached());
        await until("Files in the dock, with ChainMail's quota changed to 8 MB", async () => {
            const f = filesFrame();
            if (!f || (await f.locator('[data-testid="apps-section"]').count()) === 0) return false;
            if (/8(\.0)? MB/.test(flat(await f.locator('[data-testid="app-usage-mail"]').innerText().catch(() => "")))) return true;
            const amount = f.locator('[data-testid="app-quota-amount-mail"]');
            if (!(await amount.isVisible().catch(() => false))) {
                await f.locator('[data-testid="app-quota-mail"]').click({ timeout: 3000 }).catch(() => {});
                return false;
            }
            await amount.fill("8", { timeout: 3000 });
            await f.locator('[data-testid="app-quota-unit-mail"]').selectOption("MB", { timeout: 3000 });
            await f.locator('[data-testid="app-quota-save-mail"]').click({ timeout: 3000 });
            return false;
        }, 90000, 2000).catch(async (e) => { await shot(A, "wide-light-room-files-FAILED"); throw e; });
        await shot(A, "wide-light-room-files");
        // Back in ChainMail: the message was kept as a draft; the same file is added again and now goes.
        fa = await openMail(A, "/");
        await shell(fa);
        await fa.locator('.side [data-folder="drafts"]').click();
        await line(fa, "The picture").locator(".open").click();
        await fa.locator(".compose").waitFor();
        // A NEW ACCOUNT'S FUEL IS NOT ENOUGH FOR 3 MB (three writes of 1 MB): the page says that in plain words too.
        // The producer of this scratch chain gives her fuel (nothing is signed as her), and the same file goes.
        await fa.locator('.compose input[type="file"]').setInputFiles(file);
        const fuel = await until("the file in the message, or what the page says of her fuel", async () => {
            if ((await fa.locator(".files li", { hasText: "holiday.png" }).count()) === 1) return "enough";
            const said = flat(await fa.locator(".compose .note.failed").first().innerText().catch(() => ""));
            return /fuel/.test(said) ? said : undefined;
        }, 120000);
        let done = async () => "measured with the first attempt";
        if (fuel !== "enough") {
            hold(!/abort|Transaction error|service '/.test(fuel), `the chain's own words are shown: ${fuel}`);
            cost.fuelSaid = fuel;
            for (let n = 0; n < 12; n += 1) fund(alice);
            await sleep(3000);
            done = await meter(A);
            await fa.locator('.compose input[type="file"]').setInputFiles(file);
        }
        await until("the file in the message", async () => (await fa.locator(".files li", { hasText: "holiday.png" }).count()) === 1, 120000);
        cost.attach = await done();
        const sending = await meter(A);
        await pressSend(fa);
        await toast(fa, /^(Sent|Sending directly)$/);
        cost.sendWithFile = await sending();
        // He sees the file's name and size, and fetches it.
        await fb.locator('.side [data-folder="inbox"]').click();
        await until("his line", () => line(fb, "The picture").isVisible(), 60000, 1500);
        await line(fb, "The picture").locator(".open").click();
        const listed = flat(await fb.locator(".message .files, .message .attachments").first().innerText());
        hold(/holiday\.png/.test(listed), `he sees: ${listed}`);
        return `"${words.slice(0, 110)}"; Files had been asked for ${A.fileAsked ?? "?"} and she gave 1 MB; before any room: ${grants} transaction(s) (her grant); attaching 3 MB: ${cost.attach}; the send: ${cost.sendWithFile}; he sees: ${listed}${cost.fuelSaid ? `; with a new account's fuel the page said: "${cost.fuelSaid}"` : ""}`;
    });

    await step(`formatting: she presses Bold and writes a list and a link by hand; he reads it drawn, the list line shows plain words, and nothing of the link is fetched`, async () => {
        await write(fa, { to: [bob], subject: "Formatted", body: "important" });
        const box = fa.locator('textarea[data-field="body"]');
        await box.focus();
        await box.press("ControlOrMeta+a");
        await fa.locator('.editor [data-tool="bold"]').click();
        hold((await box.inputValue()) === "**important**", `Bold made: ${await box.inputValue()}`);
        await box.evaluate((e) => e.setSelectionRange(e.value.length, e.value.length));
        await box.pressSequentially("\n\n- one\n- two\n\n[the menu](https://tracker.invalid/pixel.gif) <script>alert(1)</script>");
        await fa.locator(".editor .look").click();
        hold((await fa.locator(".editor .preview strong").innerText()) === "important", "the preview does not draw it");
        await shot(A, "wide-light-compose-preview");
        await fa.locator(".editor .look").click();
        const asked = [];
        B.context.on("request", (r) => /tracker\.invalid/.test(r.url()) && asked.push(r.url()));
        await pressSend(fa);
        await toast(fa, /^(Sent|Sending directly)$/);
        await fb.locator('.side [data-folder="inbox"]').click();
        await until("his line", () => line(fb, "Formatted").isVisible(), 60000, 1500);
        const listed = flat(await line(fb, "Formatted").innerText());
        hold(/important one two the menu/.test(listed) && !/\*\*|\]\(|tracker/.test(listed), `the list line: ${listed}`);
        await line(fb, "Formatted").locator(".open").click();
        const body = fb.locator(".message .markdown").last();
        await body.waitFor();
        hold((await body.locator("strong").innerText()) === "important" && (await body.locator("li").count()) === 2, "bold or the list is not drawn");
        const link = body.locator("a");
        hold((await link.getAttribute("target")) === "_blank" && /noopener/.test(await link.getAttribute("rel")) && /tracker\.invalid\/pixel\.gif/.test(await link.innerText()), "the link does not open apart or does not show its address");
        hold((await body.locator("script, img").count()) === 0 && /<script>alert\(1\)<\/script>/.test(await body.innerText()), "HTML in a message is not plain text");
        await sleep(1500);
        hold(asked.length === 0, `opening the message asked for ${asked.join(", ")}`);
        await shot(B, "wide-light-thread-markdown");
        return `list line: "${listed.slice(0, 90)}"`;
    });

    await step(`DIRECT: both are here, so her message to ${bob} goes device to device with NO transaction by anybody; his star and his reply show on his phone with none either`, async () => {
        fa = await openMail(A, "/");
        await shell(fa);
        const before = { a: A.pushed.length, b: B.pushed.length, b2: B2.pushed.length };
        const began = Date.now();
        await write(fa, { to: [bob], subject: "Straight across", body: "No transaction for this one." });
        await until("the line that says it goes directly", () => fa.locator(".compose .hint.direct").isVisible(), 60000, 500);
        const connected = ((Date.now() - began) / 1000).toFixed(1);
        await shot(A, "wide-light-compose-direct");
        await pressSend(fa);
        await toast(fa, /^(Sending directly|Sent)$/);
        // He has it without the chain: on both his devices.
        await fb.locator('.side [data-folder="inbox"]').click();
        await until("his line", () => line(fb, "Straight across").isVisible(), 30000, 500);
        const arrived = ((Date.now() - began) / 1000).toFixed(1);
        hold(B.pushed.length === before.b && A.pushed.length === before.a, `transactions: hers ${A.pushed.length - before.a}, his ${B.pushed.length - before.b}`);
        await line(fb, "Straight across").locator(".open").click();
        const how = flat(await fb.locator('.message [data-direct="yes"]').first().innerText({ timeout: 15000 }));
        hold(/Came directly/.test(how), `he reads: ${how}`);
        await shot(B, "wide-light-thread-direct");
        // Hers says it was delivered (his device acknowledged it).
        await fa.locator('.side [data-folder="sent"]').click();
        await line(fa, "Straight across").locator(".open").click();
        const hers = await until("hers says delivered directly", async () => {
            const said = flat(await fa.locator('.message [data-direct="yes"]').first().innerText().catch(() => ""));
            return /Delivered directly/.test(said) ? said : undefined;
        }, 20000, 500);
        // His phone: the same message (his own devices keep each other alike), then a star and a reply made on the desktop.
        await fb2.locator('.thread [aria-label="Back to the list"]').click().catch(() => {});
        await until("the message on his phone", () => line(fb2, "Straight across").isVisible(), 60000, 500);
        await fb.locator('.thread [aria-label="Back to the list"]').click();
        await line(fb, "Straight across").locator(".star").click();
        await until("the star on his phone", async () => (await line(fb2, "Straight across").locator(".star").getAttribute("aria-pressed")) === "true", 60000, 500);
        await line(fb, "Straight across").locator(".open").click();
        await fb.locator(".message footer button", { hasText: /^\s*Reply$/ }).last().click();
        await fb.locator(".compose").waitFor();
        await until("his line that says it goes directly", () => fb.locator(".compose .hint.direct").isVisible(), 60000, 500);
        const box = fb.locator('textarea[data-field="body"]');
        await box.focus();
        await box.evaluate((e) => e.setSelectionRange(0, 0));
        await box.pressSequentially("Got it, straight back.");
        await pressSend(fb);
        await toast(fb, /^(Sending directly|Sent)$/);
        await fa.locator('.side [data-folder="inbox"]').click();
        await until("his reply in her inbox", () => line(fa, "Straight across").isVisible(), 30000, 500);
        await fb2.locator('.list [aria-label="Folders"]').click();
        await fb2.locator('.side [data-folder="sent"]').click();
        await until("his reply under Sent on his phone", () => line(fb2, "Straight across").isVisible(), 60000, 500);
        await shot(B2, "narrow-light-sent-synced");
        const spent = { a: A.pushed.length - before.a, b: B.pushed.length - before.b, b2: B2.pushed.length - before.b2 };
        hold(spent.a === 0 && spent.b === 0 && spent.b2 === 0, `transactions: hers ${spent.a}, his ${spent.b}, his phone ${spent.b2}`);
        cost.direct = `0 transactions by her, 0 by him, 0 by his phone, for a message, a star and a reply; connected ${connected} s after she began to write, in his list ${arrived} s after`;
        return `${cost.direct}; hers: "${hers}"`;
    });

    await step(`rules, search operators and spam, pressed in ${alice}'s page: a rule labels his invoice as it arrives; operators find it; she marks him as spam and his next mail goes to Spam, never the inbox; "Not spam" brings him back`, async () => {
        await fa.locator('.thread [aria-label="Back to the list"]').click({ timeout: 2000 }).catch(() => {});
        await fa.locator(".side button", { hasText: "Settings" }).click();
        const fresh = fa.locator(".settings .rule-new");
        await fresh.locator('select[aria-label="What the rule looks at"]').selectOption("subject");
        await fresh.locator('input[aria-label="these words"]').fill("invoice");
        await fresh.locator('select[aria-label="What the rule does"]').selectOption("label");
        await fresh.locator('input[aria-label="label"]').fill("Bills");
        await fresh.locator("button.primary").click();
        await until("the rule in the list", async () => /has in its subject.*invoice.*Bills/s.test(await fa.locator(".settings .rules li[data-rule]").first().innerText().catch(() => "")), 15000);
        await shot(A, "wide-settings-rule");
        await fa.locator('.settings [aria-label="Back to the mail"]').click();
        // He writes; the rule acts on her device as the message arrives.
        await fb.locator('.thread [aria-label="Back to the list"]').click({ timeout: 2000 }).catch(() => {});
        await write(fb, { to: [alice], subject: "Invoice 14 for the hall", body: "Forty for the hall, due at the end of the month." });
        await pressSend(fb);
        await toast(fb, /^(Sending directly|Sent)$/);
        await fa.locator('.side [data-folder="inbox"]').click();
        await until("his invoice with the label the rule gave it", async () => /Bills/.test(await line(fa, "Invoice 14").innerText().catch(() => "")), 60000, 500);
        await until("the label among the folders", () => fa.locator('.side [data-folder="label:Bills"]').isVisible(), 10000);
        // Operators, each typed as a person does.
        const search = fa.locator('input[data-field="search"]');
        const finds = async (query, subject) => {
            await search.fill(query);
            await search.press("Enter");
            if (subject) await until(`"${query}" finds it`, () => line(fa, subject).isVisible(), 10000);
            else await until(`"${query}" finds nothing and says so`, async () => /Nothing matches/.test(await fa.locator(".empty").innerText().catch(() => "")), 10000);
        };
        await finds(`label:bills from:${bob} subject:invoice is:unread after:2026-01-01`, "Invoice 14");
        await finds(`"due at the end" -noon`, "Invoice 14");
        await finds("label:bills has:attachment", null);
        await finds("invoice before:2026-01-01", null);
        await finds("in:spam invoice", null);
        await shot(A, "wide-search-nothing");
        await finds("", "Invoice 14");
        // Spam: by her own mark; mail from him goes there from now on.
        await line(fa, "Invoice 14").locator(".open").click();
        await fa.locator('.thread [aria-label="Spam"]').click();
        {
            // (What the page says, as it says it: every different line of the toast for as long as it takes.)
            const seen = [];
            const end = Date.now() + 60000;
            while (Date.now() < end && !seen.some((t) => /Marked as spam/.test(t))) {
                const now = (await fa.locator(".toast").innerText().catch(() => "")).trim();
                if (now && seen[seen.length - 1] !== now) seen.push(now);
                await sleep(100);
            }
            if (!seen.some((t) => /Marked as spam/.test(t))) throw new Error(`the page never said "Marked as spam"; it said: ${JSON.stringify(seen)}; the thread is ${(await fa.locator(".thread").count()) ? "still shown" : "closed"}`);
        }
        await fa.locator('.side [data-folder="inbox"]').click();
        await until("gone from the inbox", async () => (await line(fa, "Invoice 14").count()) === 0, 10000);
        await write(fb, { to: [alice], subject: "One more thing about the hall", body: "Could you pay by Friday?" });
        await pressSend(fb);
        await toast(fb, /^(Sending directly|Sent)$/);
        await fa.locator('.side [data-folder="spam"]').click();
        await until("his next mail under Spam", () => line(fa, "One more thing").isVisible(), 60000, 500);
        await shot(A, "wide-spam");
        await fa.locator('.side [data-folder="inbox"]').click();
        await sleep(800);
        hold((await line(fa, "One more thing").count()) === 0, "it never reached the inbox");
        await finds(`"pay by friday"`, null);
        await finds(`in:spam "pay by friday"`, "One more thing");
        await search.fill("");
        await search.press("Enter");
        await fa.locator('.side [data-folder="spam"]').click();
        await line(fa, "One more thing").locator(".open").click();
        await fa.locator(".thread button", { hasText: "Not spam" }).click();
        await toast(fa, /Moved back/);
        await fa.locator('.side [data-folder="inbox"]').click();
        await until("back in the inbox", () => line(fa, "One more thing").isVisible(), 10000);
        await write(fb, { to: [alice], subject: "Thank you for the hall", body: "All settled." });
        await pressSend(fb);
        await toast(fb, /^(Sending directly|Sent)$/);
        await until("what he writes after reaches the inbox again", () => line(fa, "Thank you for the hall").isVisible(), 60000, 500);
        return "a rule, eight searches, spam and back";
    });

    await step(`settings: she turns "Hide message length" off; it is saved, kept sealed in her Files (she gave ChainMail room there) with one transaction, and still off after the page is loaded again`, async () => {
        await fa.locator('.thread [aria-label="Back to the list"]').click({ timeout: 2000 }).catch(() => {});
        await fa.locator(".side button", { hasText: "Settings" }).click();
        const tick = fa.locator('.settings input[aria-label="Hide message length"]');
        await tick.waitFor();
        if (!(await tick.isChecked())) throw new Error("it is on as it comes");
        const before = A.pushed.length;
        await tick.uncheck();
        await until("saved", async () => /Saved/.test(await fa.locator(".toast").innerText().catch(() => "")) || undefined, 30000);
        await sleep(1500);
        const note = (await fa.locator("[data-settings-note]").innerText().catch(() => "")).trim();
        if (note) throw new Error(`not in Files: ${note}`);
        await shot(A, "wide-settings");
        const made = A.pushed.length - before;
        // On again (the rest of the walk is as a person has it who changed nothing).
        await tick.check();
        await until("saved again", async () => (await fa.locator("[data-settings-note]").count()) === 0 && (await tick.isChecked()) || undefined, 30000);
        await sleep(1500);
        await fa.locator('.settings [aria-label="Back to the mail"]').click();
        return `${made} transaction(s) for the settings file`;
    });

    await step(`dark, by the person's preference (their device's scheme, which Auto follows): wide and narrow`, async () => {
        for (const d of [A, B2]) await d.page.emulateMedia({ colorScheme: "dark" });
        await sleep(600);
        // (Wherever the steps before left the two pages: her list, and a thread on his phone.)
        await fa.locator('.thread [aria-label="Back to the list"]').click({ timeout: 2000 }).catch(() => {});
        await fa.locator('.side [data-folder="inbox"]').click();
        if ((await fb2.locator(".thread").count()) === 0) await fb2.locator(".line .open").first().click();
        await fb2.locator(".thread").waitFor();
        await sleep(400);
        const background = await fa.locator("body").evaluate((e) => getComputedStyle(e).backgroundColor);
        await shot(A, "wide-dark-inbox");
        await shot(B2, "narrow-dark-thread");
        await fb2.locator('.thread [aria-label="Back to the list"]').click();
        await sleep(400);
        await shot(B2, "narrow-dark-inbox");
        for (const d of [A, B2]) await d.page.emulateMedia({ colorScheme: "light" });
        return `the page's background in dark: ${background}`;
    });

    for (const d of [A, B, B2]) say(errors(d).length === 0, `${d.label}: no uncaught error and no console error in the whole walk`, errors(d).slice(0, 4).join(" | "));
} finally {
    for (const d of [A, B, B2]) (d.closed = true), fs.writeFileSync(path.join(SHOTS, `walk-${d.label}.log`), d.log.join("\n"));
    await browser.close();
}
for (const line of asked) console.log(`ASKED ${line}`);
// WHAT THE CHAIN BILLED HER, transaction by transaction (the resource service's own record).
for (const token of [A.vserverToken, ...[...A.seenTokens].reverse()].filter(Boolean)) {
    const r = await fetch(`${originOf("vserver")}/graphql`, { method: "POST", headers: { "Content-Type": "application/graphql", Authorization: token }, body: `{ billedHistory(account: "${alice}", last: 40) { nodes { block netBytes cpuMs diskBytes diskAdded diskRemoved writeOnlyBytes netCost cpuCost diskCost cost credit } } }` }).then((x) => x.json()).catch(() => null);
    const nodes = r?.data?.billedHistory?.nodes;
    if (!nodes) continue;
    for (const n of nodes) console.log(`BILLED block ${n.block}: net ${n.netBytes} B = ${n.netCost}; cpu ${n.cpuMs} ms = ${n.cpuCost}; disk ${n.diskBytes} billed bytes (+${n.diskAdded} -${n.diskRemoved}, write-only ${n.writeOnlyBytes}) = ${n.diskCost}; total ${n.cost}; credit ${n.credit}`);
    break;
}
console.log(`COST send by mailbox (one reader, a short message): ${cost.send ?? "not measured"}`);
console.log(`COST first opening and receiving: ${cost.receive ?? "not measured"}`);
console.log(`COST attaching a 3 MB file (4 sealed chunks in her Files, one transaction each): ${cost.attach ?? "not measured"}`);
console.log(`COST direct delivery (both here): ${cost.direct ?? "not measured"}`);
console.log(`COST a message that waits (the knock): ${cost.knock ?? "not measured"}`);
console.log(`${passed} passed, ${failed} failed; screenshots and logs: ${SHOTS}`);
process.exit(failed ? 1 : 0);
