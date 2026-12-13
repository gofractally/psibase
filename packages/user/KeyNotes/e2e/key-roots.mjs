// key-roots.mjs: the key roots, end to end, on the scratch chain (../chain-up.sh; KeyRoots and KeyNotes installed,
// notes-x and notes-y listed in the store). Headless Chromium, a virtual passkey device a context (chat-lib.mjs).
//   CHAT_HOST=psikeys.localhost CHAT_PORT=8480 /opt/homebrew/opt/node@22/bin/node key-roots.mjs
// Two NEW accounts made by the automated sign-up. What is shown:
//   1. the platform publishes each account's roots with no question, soon after sign-up (nobody opens an app for it);
//   2. A seals a note to B's key in notes-x while B has NEVER opened notes-x; B opens notes-x and reads it;
//   3. notes-y, under the same two accounts, cannot open that note (and can open one sealed in notes-y);
//   4. a SECOND DEVICE of B reads the note; nothing is published twice;
//   5. an account with no roots is answered as that, and nothing is sealed; an unknown name likewise;
//   6. B signs a text in notes-x; A checks it there; the same signature is not B's in notes-y.
// (The terminal: key-roots-terminal.mjs, run after this one with the two accounts it printed.)
// Prints PASS/FAIL lines; exit 1 if any FAIL.
import { launch, newDevice, signUp, signIn, openApp, dockAccount, testName, originOf, sleep, until } from "./chat-lib.mjs";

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
const rootsLines = (device) => device.log.filter((l) => l.includes("key roots of"));
const text = async (frame, id) => (await frame.locator(`#${id}`).innerText()).trim();
const ready = async (f) => (await f.locator("body").getAttribute("data-status").catch(() => null)) === "live" && (await f.locator("body").getAttribute("data-state").catch(() => null)) !== null;
/** Waits for a status line to stop saying it is working, and returns it. */
const settled = (frame, id, working) => until(`#${id} to settle`, async () => ((await text(frame, id)) && !(await text(frame, id)).endsWith(working) ? text(frame, id) : undefined), 60000);
const seal = async (frame, to, note, button) => {
    await frame.locator("#to").fill(to);
    await frame.locator("#text").fill(note);
    await frame.locator(button).click();
    const said = await settled(frame, "sent", "Sealing…");
    return { said, sealed: await frame.locator("#sealed").inputValue() };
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

    // 1. Published by the platform: the dock's own supervisor frame says so, and nobody pressed or opened anything.
    await step(`the platform published ${bob}'s key roots after sign-up, unasked (device B stays on Home: no app opened)`, async () => {
        const line = await until("the host frame's word", () => rootsLines(B).find((l) => l.includes(`key roots of ${bob}: published`)), 60000);
        return `${line.slice(0, 120)}; ${((Date.now() - tBob) / 1000).toFixed(1)} s after the sign-up began`;
    });
    await step(`and ${alice}'s`, async () => (await until("the host frame's word", () => rootsLines(A).find((l) => l.includes(`key roots of ${alice}: published`)), 60000)).slice(0, 120));
    say(new URL(B.page.url()).host.startsWith("home.") && !B.page.frames().some((f) => f.url().includes("notes-")), `${bob} has not opened notes-x or notes-y`, B.page.url());

    // 2. A seals to B's key in notes-x. B has never opened it.
    let ax, sealedX;
    await step(`${alice} opens notes-x in the dock`, async () => {
        ax = await openApp(A, "notes-x", { ready });
        return `${await text(ax, "title")}; ${(await text(ax, "mine")).slice(0, 60)}…`;
    });
    // 5. No roots is an answer.
    await step("an account with no roots (the sign-up sponsor: no passkey) is answered as that, and NOTHING is sealed", async () => {
        const { said, sealed } = await seal(ax, "signupsvc", "should not be sealed", "#seal-button");
        if (!/^Not sealed: signupsvc has published no key roots/.test(said) || sealed !== "") throw new Error(`said "${said}", sealed "${sealed.slice(0, 20)}"`);
        return said;
    });
    await step("a name that is no account likewise", async () => {
        const { said, sealed } = await seal(ax, "nosuchacct", "should not be sealed", "#seal-button");
        if (!/^Not sealed: nosuchacct is not an account/.test(said) || sealed !== "") throw new Error(`said "${said}"`);
        return said;
    });
    await step(`${alice} seals a note to ${bob}'s key in notes-x and sends it (one transaction, ${alice}'s own app action)`, async () => {
        const { said, sealed } = await seal(ax, bob, NOTE, "#send-button");
        if (!/^Sealed to .* and sent\.$/.test(said) || sealed.length < 2 * 49) throw new Error(`said "${said}"`);
        sealedX = sealed;
        if (sealed.includes(Buffer.from(NOTE).toString("hex"))) throw new Error("the note is in the clear in what was sent");
        return `${said} ${sealed.length / 2} bytes: ${sealed.slice(0, 24)}…`;
    });

    let bx;
    await step(`${bob} opens notes-x for the FIRST time and reads the note`, async () => {
        bx = await openApp(B, "notes-x", { ready });
        await bx.locator("#read").click();
        const item = bx.locator("#inbox li.opened").first();
        await until("the opened note", () => item.isVisible(), 60000);
        const shown = await item.innerText();
        if (shown !== `${alice}: ${NOTE}`) throw new Error(`shows "${shown}"; ${await text(bx, "inbox-status")}`);
        return `shows "${shown}"`;
    });
    const keyBX = await bx?.locator("body").getAttribute("data-key");

    // 3. notes-y cannot.
    let by, ay, keyBY;
    await step(`${bob} opens notes-y: the same account has ANOTHER key there`, async () => {
        by = await openApp(B, "notes-y", { ready });
        keyBY = await by.locator("body").getAttribute("data-key");
        if (!keyBX || !keyBY || keyBX === keyBY) throw new Error(`notes-x ${keyBX}, notes-y ${keyBY}`);
        return `notes-x ${keyBX.slice(0, 18)}…  notes-y ${keyBY.slice(0, 18)}…`;
    });
    await step("notes-y cannot open the note sealed in notes-x (the same account, the same vault, the same bytes)", async () => {
        const said = await openGiven(by, sealedX);
        if (!/^Not opened: not sealed to your key in this app/.test(said)) throw new Error(`said "${said}"`);
        return said;
    });
    await step("and notes-y is not simply broken: a note sealed in notes-y opens in notes-y, and not in notes-x", async () => {
        ay = await openApp(A, "notes-y", { ready });
        const { said, sealed } = await seal(ay, bob, "a note of notes-y", "#seal-button");
        if (!/^Sealed to/.test(said)) throw new Error(`alice's notes-y said "${said}"`);
        const inY = await openGiven(by, sealed);
        if (inY !== "Opened: a note of notes-y") throw new Error(`notes-y said "${inY}"`);
        bx = await openApp(B, "notes-x", { ready });
        const inX = await openGiven(bx, sealed);
        if (!/^Not opened: not sealed to your key in this app/.test(inX)) throw new Error(`notes-x said "${inX}"`);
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
        await f.locator("#read").click();
        const item = f.locator("#inbox li.opened").first();
        await until("the opened note", () => item.isVisible(), 60000);
        const shown = await item.innerText();
        if (shown !== `${alice}: ${NOTE}`) throw new Error(`shows "${shown}"`);
        const key = await f.locator("body").getAttribute("data-key");
        if (key !== keyBX) throw new Error("another key than device 1's");
        return `shows "${shown}"; the same key in notes-x as device 1`;
    });
    await step("the second device published nothing: it found the account's roots to be its vault's own", async () => {
        const line = await until("the host frame's word", () => rootsLines(B2).find((l) => l.includes(`key roots of ${bob}:`)), 30000);
        if (!line.includes(`key roots of ${bob}: same`)) throw new Error(line);
        return line.slice(0, 120);
    });
    await step("and device 1 never published twice", async () => {
        const lines = rootsLines(B).filter((l) => l.includes("published") && !l.includes("not published"));
        if (lines.length !== 1) throw new Error(`${lines.length} lines: ${lines.join(" | ").slice(0, 300)}`);
        return "one publication for the account, over every page it opened";
    });
    console.log(`(${((Date.now() - t0) / 1000).toFixed(0)} s)`);
} finally {
    if (failed) for (const d of [A, B, B2]) console.log(`--- ${d.label} ---\n${d.log.filter((l) => /key roots|pageerror|http 4|http 5|client host/.test(l)).slice(-25).join("\n")}`);
    await browser.close();
}
console.log(failed ? `${failed} FAILED` : "ALL PASS");
process.exit(failed ? 1 : 0);
