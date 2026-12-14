// key-roots.mjs: the key roots, end to end, on a test chain (sign-up open; KeyRoots and KeyNotes installed,
// notes-x and notes-y listed in the store and among every account's apps: appstore.setPreAdded). Headless Chromium, a virtual passkey device a context (walk-lib.mjs).
//   PSIBASE_HOST=<the chain> PSIBASE_PORT=<its TLS port> PLAYWRIGHT_CORE=<…> CHROME=<a Chromium told the scratch certificate>
//   NODE_EXTRA_CA_CERTS=<the scratch CA> /opt/homebrew/opt/node@22/bin/node key-roots.mjs   (the chain: https on loopback only)
// Two NEW accounts made by the automated sign-up (by invite: walk-lib.mjs's signUp). What is shown, as it is with
// the per-app keys (KeyRoots/APP-KEYS-DESIGN.md; the walk of those keys themselves is app-keys.mjs):
//   1. NOTHING is published unasked: after sign-up an account has no key and no older roots, and a sender is told
//      so. THERE IS NO PRESS that publishes anything: the dock's account panel has no such row. The account's two
//      OLDER key roots (`key-roots::set`, which signatures are still checked against until signing moves to the
//      statement key) ride the account's first ordinary transaction, with its keys, as actions of THAT transaction:
//      ONE transaction is pushed, and the chain then has the roots;
//   2. B's first ordinary transaction (a note to himself in notes-x) publishes his keys; A then seals a note to B's
//      key in notes-x and sends it; B reads it. And A seals to B in notes-y, which B has NEVER opened and where he
//      has no key of the app's: to his first-contact key there; B opens notes-y for the first time and opens it;
//   3. notes-y, under the same two accounts, cannot open the note of notes-x (and notes-x not the one of notes-y);
//   4. a SECOND DEVICE of B reads the note; it is offered no publication and nothing is published twice;
//   5. an account with no key is answered as that, and nothing is sealed; an unknown name likewise;
//   6. B signs a text in notes-x; A checks it there; the same signature is not B's in notes-y.
// (The terminal: key-roots-terminal.mjs, run after this one with the two accounts it printed.)
// Prints PASS/FAIL lines; exit 1 if any FAIL.
import { launch, newDevice, signUp, signIn, openApp, dockAccount, testName, originOf, sleep, until } from "./walk-lib.mjs";

let failed = 0;
const say = (ok, what, detail = "") => {
    if (!ok) failed++;
    console.log(`${ok ? "PASS" : "FAIL"} ${what}${detail ? `  [${detail}]` : ""}`);
    return ok;
};
const step = async (what, fn) => {
    try {
        return say(true, what, (await fn()) ?? "");
    } catch (e) {
        return say(false, what, e.message.split("\n")[0].slice(0, 600));
    }
};
const alice = process.argv[2] ?? testName("kral");
const bob = process.argv[3] ?? testName("krbo");
console.log(`accounts: ${alice}, ${bob}   chain: ${originOf("home")}`);
const NOTE = `for ${bob} only, ${Date.now()}`;

const browser = await launch();
const A = await newDevice(browser, { label: "A (alice)" });
const B = await newDevice(browser, { label: "B (bob, device 1)" });
const B2 = await newDevice(browser, { label: "B2 (bob, device 2)" });
/** Every transaction a device pushed (the node's answer to each), in order; and a token of the account signed in there (this walk's own throwaway accounts), for the walk's own reads of the directory. */
const pushes = new Map();
const tokens = new Map();
for (const device of [A, B, B2]) {
    pushes.set(device, []);
    // (The account's token: the one whose subject is an account. Over https the header is among `allHeaders`, and a
    // guest's token is sent too, before anybody is signed in.)
    device.context.on("request", async (r) => {
        const a = (await r.allHeaders().catch(() => ({})))["authorization"];
        if (!a?.startsWith("Bearer ")) return;
        let subject = "";
        try {
            subject = JSON.parse(Buffer.from(a.slice(7).split(".")[1], "base64url").toString()).sub ?? "";
        } catch {
            return;
        }
        if (subject) tokens.set(device, a.slice(7));
    });
    device.context.on("response", (r) => {
        if (r.url().includes("push_transaction")) pushes.get(device).push(r.status());
    });
}
const QUERY = (name) => `query { roots(account: ${JSON.stringify(name)}) { account state roots { encRoot sigRoot } } }`;
/** The account's OLDER key roots as the chain's directory says them: "no-roots", or "roots" with the pair. */
const rootsOnChain = async (name) => {
    // (The directory answers a signed-in reader: asked as alice, whoever is asked about.)
    // (Over https a page's own reads go with its cookie; the account's token is sent where the supervisor's frame
    // asks another service. Opening alice's account panel makes it read her key rows: a read, and nothing is pushed.)
    if (!tokens.get(A)) {
        await A.page.locator("#me").click();
        await until("a token of the walk's own account", () => tokens.get(A), 20000).finally(() => A.page.keyboard.press("Escape"));
    }
    const token = tokens.get(A);
    const r = await fetch(`${originOf("key-roots")}/graphql`, { method: "POST", headers: { "Content-Type": "application/graphql", Authorization: `Bearer ${token}` }, body: QUERY(name) });
    const body = await r.json().catch(() => undefined);
    const said = body?.data?.roots;
    if (said?.account !== name || typeof said.state !== "string") throw new Error(`the directory answered ${JSON.stringify(body).slice(0, 600)} (${r.status})`);
    return said;
};
/** Opens the dock's account panel and waits until the supervisor's frame has said the account's published keys. */
const openMe = async (device) => {
    if (!(await device.page.locator("#panel-me #me-who").isVisible().catch(() => false))) await device.page.locator("#me").click();
    return until("the dock to hear of the account's keys", async () => ((await device.page.evaluate(() => window.__home.keyRows))?.rows ? "said" : undefined), 30000);
};
const closeMe = async (device) => {
    await device.page.keyboard.press("Escape");
    await sleep(200);
};
const text = async (frame, id) => (await frame.locator(`#${id}`).innerText()).trim();
const ready = async (f) => (await f.locator("body").getAttribute("data-status").catch(() => null)) === "live" && (await f.locator("body").getAttribute("data-state").catch(() => null)) !== null;
/** Waits for a status line to stop saying it is working, and returns it. */
const settled = (frame, id, working) => until(`#${id} to settle`, async () => ((await text(frame, id)) && !(await text(frame, id)).endsWith(working) ? text(frame, id) : undefined), 60000);
const seal = async (frame, to, note, button) => {
    await frame.locator("#to").fill(to);
    await frame.locator("#text").fill(note);
    await frame.locator(button).click();
    const said = await settled(frame, "sent", "Sealing…");
    return { said, sealed: await frame.locator("#sealed").inputValue(), kind: await frame.locator("body").getAttribute("data-sealed-kind") };
};
const openGiven = async (frame, sealed) => {
    await frame.locator("#given").fill(sealed);
    await frame.locator("#open button").click();
    return settled(frame, "opened", "Opening…");
};

try {
    const t0 = Date.now();
    await step(`${alice} signs up on device A`, async () => `dock says ${(await signUp(A, alice), await dockAccount(A))}`);
    const tBob = Date.now();
    await step(`${bob} signs up on device B`, async () => `dock says ${(await signUp(B, bob), await dockAccount(B))}`);

    // 1. NOTHING IS PUBLISHED UNASKED: no transaction was pushed by either device but its sign-up's, and the chain has no roots for either.
    await sleep(6000);
    const afterSignUp = { A: pushes.get(A).length, B: pushes.get(B).length };
    await step("six seconds after the sign-ups the chain has no older roots for either account (no page's load publishes them)", async () => {
        const [a, b] = [await rootsOnChain(alice), await rootsOnChain(bob)];
        if (a.state !== "no-roots" || b.state !== "no-roots") throw new Error(`${alice}: ${a.state}, ${bob}: ${b.state}`);
        return `${alice}: ${a.state}; ${bob}: ${b.state}`;
    });
    await step(`THERE IS NO PRESS: ${bob}'s account panel in the dock has no row that publishes key roots, and opening it pushes nothing`, async () => {
        await openMe(B);
        const rows = await B.page.locator('#panel-me #me-keys, #panel-me [data-do="publish-keys"]').count();
        const words = (await B.page.locator("#panel-me").innerText()).replace(/\s+/g, " ");
        await closeMe(B);
        if (rows !== 0 || /older key roots/i.test(words)) throw new Error(`${rows} row(s); the panel says "${words.slice(0, 200)}"`);
        if (pushes.get(B).length !== afterSignUp.B) throw new Error(`${pushes.get(B).length - afterSignUp.B} transaction(s) pushed`);
        if ((await rootsOnChain(bob)).state !== "no-roots") throw new Error("the chain has roots for him");
        return "no such row; nothing pushed; still no roots";
    });
    let ax, sealedX;
    await step(`${alice} opens notes-x in the dock`, async () => {
        ax = await openApp(A, "notes-x", { ready });
        return `${await text(ax, "title")}; ${(await text(ax, "mine")).slice(0, 60)}…`;
    });
    const noKey = async (who) => {
        const { said, sealed } = await seal(ax, who, "should not be sealed", "#seal-button");
        if (!new RegExp(`^Not sealed: ${who} has published no key: nothing can be sealed to it`).test(said) || sealed !== "") throw new Error(`said "${said}", sealed "${sealed.slice(0, 20)}"`);
        return said;
    };
    await step(`${bob} has done nothing: a sender is told ${bob} has published no key, and NOTHING is sealed`, async () => noKey(bob));
    say(new URL(B.page.url()).host.startsWith("home.") && !B.page.frames().some((f) => f.url().includes("notes-")), `${bob} has not opened notes-x or notes-y`, B.page.url());

    // 5. No key is an answer.
    await step("an account with no key (the sign-up's inviting account: no passkey) is answered as that, and NOTHING is sealed", async () => noKey("signupsvc"));
    await step("a name that is no account likewise", async () => {
        const { said, sealed } = await seal(ax, "nosuchacct", "should not be sealed", "#seal-button");
        if (!/^Not sealed: nosuchacct is not an account/.test(said) || sealed !== "") throw new Error(`said "${said}"`);
        return said;
    });
    // 2. B's keys ride his first ordinary transaction; then A seals to B's key in notes-x.
    let bx;
    let rootsB;
    await step(`${bob} opens notes-x and sends HIMSELF a note (his first ordinary transaction): his account's key and his key in notes-x ride it, AND HIS TWO OLDER KEY ROOTS: ONE transaction is pushed, and the chain then has the roots`, async () => {
        bx = await openApp(B, "notes-x", { ready });
        const before = pushes.get(B).length;
        if ((await rootsOnChain(bob)).state !== "no-roots") throw new Error("the chain had roots for him before his first transaction");
        const { said } = await seal(bx, bob, `to myself ${Date.now()}`, "#send-button");
        if (!/^Sealed to .* and sent\.$/.test(said)) throw new Error(`said "${said}"`);
        rootsB = await until("his roots on the chain", async () => { const now = await rootsOnChain(bob); return now.state === "roots" ? now.roots : undefined; }, 30000, 1000);
        await sleep(3000);
        const pushed = pushes.get(B).slice(before);
        if (pushed.length !== 1 || pushed[0] !== 200) throw new Error(`${pushed.length} transaction(s) pushed for it (${pushed.join(", ")}): the roots ride the person's ONE transaction`);
        if (!/^0[23][0-9a-f]{128}$/i.test(rootsB.encRoot) || !/^0[23][0-9a-f]{128}$/i.test(rootsB.sigRoot) || rootsB.encRoot === rootsB.sigRoot) throw new Error(`not two roots: ${JSON.stringify(rootsB).slice(0, 80)}`);
        return `${said} One transaction; roots ${rootsB.encRoot.slice(0, 14)}… / ${rootsB.sigRoot.slice(0, 14)}…`;
    });
    await step(`${bob}'s NEXT transaction (another note to himself) is one transaction too, and it is not refused: the roots are not sent a second time (the chain would refuse them)`, async () => {
        const before = pushes.get(B).length;
        const { said } = await seal(bx, bob, `to myself again ${Date.now()}`, "#send-button");
        if (!/^Sealed to .* and sent\.$/.test(said)) throw new Error(`said "${said}"`);
        await sleep(3000);
        const pushed = pushes.get(B).slice(before);
        const now = await rootsOnChain(bob);
        if (pushed.length !== 1 || pushed[0] !== 200) throw new Error(`pushed: ${pushed.join(", ")}`);
        if (now.state !== "roots" || now.roots.encRoot !== rootsB.encRoot || now.roots.sigRoot !== rootsB.sigRoot) throw new Error("the roots changed");
        return `${said} One transaction; the same roots`;
    });
    await step(`${alice} seals a note to ${bob}'s PUBLISHED key in notes-x and sends it (one transaction, ${alice}'s own app action)`, async () => {
        // (Sealed first without sending, until the directory answers his app's row: then sent once.)
        const tried = await until("his key in notes-x", async () => { const o = await seal(ax, bob, "not sent", "#seal-button"); return o.kind === "1" ? o : undefined; }, 90000, 4000);
        const { said, sealed } = await seal(ax, bob, NOTE, "#send-button");
        if (!/^Sealed to their own key in this app.* and sent\.$/.test(said) || sealed.length < 2 * 49) throw new Error(`said "${said}" (before: "${tried.said}")`);
        sealedX = sealed;
        if (sealed.includes(Buffer.from(NOTE).toString("hex"))) throw new Error("the note is in the clear in what was sent");
        return `${said} ${sealed.length / 2} bytes: ${sealed.slice(0, 24)}…`;
    });
    await step(`that was ${alice}'s first transaction: her two older key roots rode it too (another pair than ${bob}'s)`, async () => {
        const hers = await until("her roots on the chain", async () => { const now = await rootsOnChain(alice); return now.state === "roots" ? now.roots : undefined; }, 30000, 1000);
        if (hers.encRoot === rootsB.encRoot || hers.sigRoot === rootsB.sigRoot) throw new Error("the same roots as his");
        return `roots ${hers.encRoot.slice(0, 14)}…`;
    });

    /** The note of this walk among what a notes-x page reads (the account's note to itself is there too). */
    const readsNote = (frame) =>
        until("the opened note", async () => {
            await frame.locator("#read").click();
            await settled(frame, "inbox-status", "Reading…");
            return (await frame.locator("#inbox li.opened").allInnerTexts()).find((line) => line === `${alice}: ${NOTE}`);
        }, 60000, 2000);
    await step(`${bob} reads the note in notes-x`, async () => `shows "${await readsNote(bx)}"`);
    const keyBX = await bx?.locator("body").getAttribute("data-key").catch(() => null);

    // 3. notes-y cannot.
    let by, ay, keyBY, sealedY;
    say(!B.page.frames().some((f) => f.url().includes("notes-y")), `${bob} has never opened notes-y, and has no key of that app's published`, B.page.url());
    await step(`${alice} seals a note to ${bob} in notes-y all the same: to his FIRST-CONTACT key there (it needs nobody online and no row of the app's)`, async () => {
        ay = await openApp(A, "notes-y", { ready });
        const { said, sealed, kind } = await seal(ay, bob, "a note of notes-y", "#seal-button");
        if (!/^Sealed to their first-contact key/.test(said) || kind !== "0") throw new Error(`alice's notes-y said "${said}" (kind ${kind})`);
        sealedY = sealed;
        return said;
    });
    await step(`${bob} opens notes-y for the FIRST time: the same account has ANOTHER key there`, async () => {
        by = await openApp(B, "notes-y", { ready });
        keyBY = await by.locator("body").getAttribute("data-key");
        if (!keyBX || !keyBY || keyBX === keyBY) throw new Error(`notes-x ${keyBX}, notes-y ${keyBY}`);
        return `notes-x ${keyBX.slice(0, 18)}…  notes-y ${keyBY.slice(0, 18)}…`;
    });
    await step("notes-y cannot open the note sealed in notes-x (the same account, the same vault, the same bytes)", async () => {
        const said = await openGiven(by, sealedX);
        if (!/^Not opened: not sealed to a key of yours in this app/.test(said)) throw new Error(`said "${said}"`);
        return said;
    });
    await step("and notes-y is not simply broken: the note sealed in notes-y before he ever opened it opens in notes-y, and not in notes-x", async () => {
        const sealed = sealedY;
        const inY = await openGiven(by, sealed);
        if (inY !== "Opened: a note of notes-y") throw new Error(`notes-y said "${inY}"`);
        bx = await openApp(B, "notes-x", { ready });
        const inX = await openGiven(bx, sealed);
        if (!/^Not opened: not sealed to a key of yours in this app/.test(inX)) throw new Error(`notes-x said "${inX}"`);
        return `notes-y: "${inY}"; notes-x: "${inX}"`;
    });
    await step("notes-x still opens its own note when given as bytes", async () => {
        const said = await openGiven(bx, sealedX);
        if (said !== `Opened: ${NOTE}`) throw new Error(`said "${said}"`);
        return said;
    });
    await step("one flipped bit of the sealed note: not opened", async () => {
        const flipped = sealedX.slice(0, -1) + (sealedX.endsWith("0") ? "1" : "0");
        const said = await openGiven(bx, flipped);
        if (!/^Not opened/.test(said)) throw new Error(`said "${said}"`);
        return said;
    });

    // 6. Signatures.
    await step(`${bob} signs a text in notes-x; ${alice} checks it there (yes) and in notes-y (no)`, async () => {
        await bx.locator("#sign-text").fill("I agree, in notes-x");
        await bx.locator("#sign button").first().click();
        const signedSaid = await settled(bx, "signed", "Signing…");
        const signature = await bx.locator("#signature").inputValue();
        if (signature.length !== 128) throw new Error(`"${signedSaid}", signature ${signature.length / 2} bytes`);
        const check = async (frame, words) => {
            await frame.locator("#sign-text").fill(words);
            await frame.locator("#by").fill(bob);
            await frame.locator("#signature").fill(signature);
            await frame.locator("#verify").click();
            return settled(frame, "signed", "Checking…");
        };
        ax = await openApp(A, "notes-x", { ready });
        const yes = await check(ax, "I agree, in notes-x");
        const other = await check(ax, "I agree, in notes-x!");
        ay = await openApp(A, "notes-y", { ready });
        const no = await check(ay, "I agree, in notes-x");
        if (!yes.startsWith("Yes") || !other.startsWith("No:") || !no.startsWith("No:")) throw new Error(`notes-x "${yes}"; another text "${other}"; notes-y "${no}"`);
        return `notes-x: "${yes}"  another text: "${other.slice(0, 12)}…"  notes-y: "${no.slice(0, 12)}…"`;
    });

    // 4. The second device.
    await step(`${bob} signs in on a SECOND device (the same passkey, carried)`, async () => `dock says ${(await signIn(B2, bob), await dockAccount(B2))}`);
    await step(`the second device reads the note in notes-x`, async () => {
        const f = await openApp(B2, "notes-x", { ready });
        const shown = await readsNote(f);
        const key = await f.locator("body").getAttribute("data-key");
        if (key !== keyBX) throw new Error("another key than device 1's");
        return `shows "${shown}"; the same key in notes-x as device 1`;
    });
    await step("the second device sends a note of its own (one transaction, not refused): it publishes NOTHING twice, and the chain's roots are the ones device 1 published", async () => {
        const f = await openApp(B2, "notes-x", { ready });
        const before = pushes.get(B2).length;
        const { said } = await seal(f, bob, `to myself from device 2 ${Date.now()}`, "#send-button");
        if (!/^Sealed to .* and sent\.$/.test(said)) throw new Error(`said "${said}"`);
        await sleep(3000);
        const pushed = pushes.get(B2).slice(before);
        const now = await rootsOnChain(bob);
        if (pushed.length !== 1 || pushed[0] !== 200) throw new Error(`pushed: ${pushed.join(", ")}`);
        if (now.state !== "roots" || now.roots.encRoot !== rootsB.encRoot || now.roots.sigRoot !== rootsB.sigRoot) throw new Error("the roots changed");
        return `${said} One transaction; the same roots (the same passkey makes the same pair on every device)`;
    });
    console.log(`(${((Date.now() - t0) / 1000).toFixed(0)} s)`);
} finally {
    if (failed) for (const d of [A, B, B2]) console.log(`--- ${d.label} ---\n${d.log.filter((l) => /publication|pageerror|http 4|http 5|client host/.test(l)).slice(-25).join("\n")}`);
    await browser.close();
}
console.log(failed ? `${failed} FAILED` : "ALL PASS");
process.exit(failed ? 1 : 0);
