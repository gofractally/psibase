// app-keys-ask.mjs: THE ASK, end to end on a test chain, in an app whose messages are NOT transactions (notes-y:
// the sealed note is carried by hand here, as a chat or a mail carries it), so neither account ever has a row of
// the app's. First contact to the public child with an ask in the note; the answer rides the other account's own
// reply; the first then seals to the other's PRIVATELY DERIVED key; and an answer that differs (the app declares
// the other kind of key on the answering device) is SHOWN in the account's panel and NOT ADOPTED.
//   PSIBASE_HOST=<the network's name> PSIBASE_PORT=<its TLS port> CHROME=<a Chromium that trusts the chain> NODE_EXTRA_CA_CERTS=<its CA>
//   PLAYWRIGHT_CORE=<a directory with node_modules/playwright-core> node app-keys-ask.mjs   (the chain: https on loopback only; walk-lib.mjs)
import { launch, newDevice, signUp, openApp, dockAccount, testName, originOf, sleep, until } from "./walk-lib.mjs";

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
        return say(false, what, e.message.split("\n")[0].slice(0, 700));
    }
};
const alice = testName("akqa");
const bob = testName("akqb");
console.log(`accounts: ${alice}, ${bob}   chain: ${originOf("home")}`);
const browser = await launch();
const A = await newDevice(browser, { label: "A (alice)" });
const B = await newDevice(browser, { label: "B (bob)" });
const text = async (frame, id) => (await frame.locator(`#${id}`).innerText()).trim();
const ready = async (f) => (await f.locator("body").getAttribute("data-status").catch(() => null)) === "live" && (await f.locator("body").getAttribute("data-state").catch(() => null)) !== null;
const settled = (frame, id, working) => until(`#${id} to settle`, async () => ((await text(frame, id)) && !(await text(frame, id)).endsWith(working) ? text(frame, id) : undefined), 90000);
const seal = async (frame, to, note, button) => {
    await frame.locator("#to").fill(to);
    await frame.locator("#text").fill(note);
    await frame.locator(button).click();
    const said = await settled(frame, "sent", "Sealing…");
    return { said, sealed: await frame.locator("#sealed").inputValue(), kind: await frame.locator("body").getAttribute("data-sealed-kind"), carried: await frame.locator("body").getAttribute("data-carried") };
};
const open = async (frame, sealed, from = "") => {
    await frame.locator("#given").fill(sealed);
    await frame.locator("#from").fill(from);
    await frame.locator("#open button").first().click();
    return settled(frame, "opened", "Opening…");
};
const panel = async (device) => {
    await device.page.evaluate(() => { if (document.getElementById("me")?.getAttribute("aria-expanded") !== "true") document.getElementById("me")?.click(); });
    await sleep(3000);
};
const shut = (device) => device.page.keyboard.press("Escape").catch(() => undefined);
const home = (device) => device.page.evaluate(() => ({ rows: window.__home?.keyRows ?? null, dot: !!document.querySelector("#me .dot.notice"), label: document.getElementById("me")?.getAttribute("aria-label") ?? "", changed: [...document.querySelectorAll("[data-changed-key]")].map((e) => e.textContent.replace(/\s+/g, " ").slice(0, 260)), other: [...document.querySelectorAll('[data-key-state="other"]')].map((e) => e.textContent.replace(/\s+/g, " ").slice(0, 300)) }));

const sealUntil = (frame, to, note, good, what) => until(what, async () => { const o = await seal(frame, to, note, "#seal-button"); return good(o) ? o : undefined; }, 90000, 4000);

try {
    await step(`${alice} signs up on device A`, async () => `dock says ${(await signUp(A, alice), await dockAccount(A))}`);
    await step(`${bob} signs up on device B`, async () => `dock says ${(await signUp(B, bob), await dockAccount(B))}`);
    await step(`each sends themselves a note in notes-x: their ACCOUNT'S key is published (and their key in notes-x)`, async () => {
        const out = [];
        for (const [device, name] of [[A, alice], [B, bob]]) {
            const x = await openApp(device, "notes-x", { ready });
            const { said } = await seal(x, name, `to myself ${Date.now()}`, "#send-button");
            if (!/and sent\./.test(said)) throw new Error(`${name}: ${said}`);
            out.push(said);
        }
        return out.join(" | ");
    });
    let ay, by, first, reply, moved, second;
    await step(`FIRST CONTACT: ${alice} seals to ${bob} in notes-y, where he has no row: to the public child, AND AN ASK RIDES IN THE NOTE`, async () => {
        ay = await openApp(A, "notes-y", { ready });
        first = await sealUntil(ay, bob, "hello bob", (o) => o.kind === "0" && o.carried === "1", "the child with an ask");
        return first.said;
    });
    await step(`${bob} opens it in notes-y (it came from ${alice}): nothing is answered on arrival`, async () => {
        by = await openApp(B, "notes-y", { ready });
        const said = await open(by, first.sealed, alice);
        if (said !== "Opened: hello bob") throw new Error(said);
        return said;
    });
    await step(`${bob} WRITES BACK: his vault's answer rides his own reply (and his own ask for her key); he has no row in notes-y`, async () => {
        reply = await sealUntil(by, alice, "hello alice", (o) => o.kind === "0" && o.carried === "3", "the reply with the answer");
        await panel(B);
        const rows = (await home(B)).rows?.rows ?? [];
        await shut(B);
        if (rows.some((r) => r.app === "notes-y")) throw new Error(`a row of notes-y: ${JSON.stringify(rows)}`);
        return `${reply.said} | published: ${JSON.stringify(rows)}`;
    });
    await step(`${alice} opens the reply; her next note to ${bob} is sealed to HIS OWN KEY in notes-y, no ask with it (though she has an answer to carry for him)`, async () => {
        ay = await openApp(A, "notes-y", { ready });
        const said = await open(ay, reply.sealed, bob);
        if (said !== "Opened: hello alice") throw new Error(said);
        moved = await sealUntil(ay, bob, "to your own key", (o) => o.kind === "1", "the private key");
        if (moved.carried !== "2") throw new Error(`carried ${moved.carried}: ${moved.said}`);
        return moved.said;
    });
    await step(`${bob} opens it: it was sealed to his privately derived key (and the first one, to the child, still opens)`, async () => {
        by = await openApp(B, "notes-y", { ready });
        // (No sender named: what rode in it is not handed over, so that his ask of the walk's next step is kept.)
        const said = await open(by, moved.sealed);
        const old = await open(by, first.sealed);
        if (said !== "Opened: to your own key" || old !== "Opened: hello bob") throw new Error(`${said} | ${old}`);
        return said;
    });
    await step(`notes-x does NOT open what was sealed to his key in notes-y`, async () => {
        const bx = await openApp(B, "notes-x", { ready });
        const said = await open(bx, moved.sealed);
        if (!/^Not opened/.test(said)) throw new Error(said);
        return said;
    });
    await step(`A DIFFERING ANSWER: notes-y on ${bob}'s device now declares the OTHER kind of key; a minute later his next reply carries that answer`, async () => {
        by = await openApp(B, "notes-y", { ready });
        // (Not a press of the page's: the walk calls the app's plugin itself, as the page does for everything else.)
        const declared = `declare(2) answered ${await by.locator("body").evaluate(async () => (await import("/common/common-lib.js")).clientPlugin().call("declare", { kind: 2 }))}`;
        // (The host asks the vault for one sender and app at most once a minute.)
        await sleep(63000);
        second = await sealUntil(by, alice, "another answer", (o) => o.carried === "2" || o.carried === "3", "the reply with an answer");
        return `${declared} | ${second.said}`;
    });
    await step(`${alice} opens that reply: the answer DIFFERS from the key she uses; she is told his key changed, and NOTHING IS SEALED`, async () => {
        ay = await openApp(A, "notes-y", { ready });
        const said = await open(ay, second.sealed, bob);
        if (said !== "Opened: another answer") throw new Error(said);
        const out = await sealUntil(ay, bob, "after the other answer", (o) => /chang/i.test(o.said), "the changed key");
        if (out.sealed !== "") throw new Error(`sealed all the same: ${out.said}`);
        return out.said;
    });
    await step(`Home's panel on ${alice}'s device SHOWS it under "Keys that changed", for notes-y; she does not press, and it is NOT ADOPTED: still nothing is sealed`, async () => {
        await panel(A);
        const seen = await until("the changed key in the panel", async () => { const h = await home(A); return h.changed.length ? h : undefined; }, 60000);
        await shut(A);
        if (!seen.changed.some((c) => c.includes(`${bob}'s key in notes-y`))) throw new Error(JSON.stringify(seen.changed));
        ay = await openApp(A, "notes-y", { ready });
        const out = await seal(ay, bob, "still not", "#seal-button");
        if (!/chang/i.test(out.said) || out.sealed !== "") throw new Error(out.said);
        return `${seen.changed[0].slice(0, 120)} | ${out.said}`;
    });
    await step(`she presses DISMISS in the panel: it is gone from the list, NOT adopted, and she seals to the key she used before`, async () => {
        await panel(A);
        await until("the Dismiss press", async () => ((await A.page.locator("[data-dismiss-key]").count()) === 1 ? true : undefined), 60000);
        const label = (await A.page.locator("[data-dismiss-key]").innerText()).replace(/\s+/g, " ");
        await A.page.locator("[data-dismiss-key]").click();
        await until("the list to empty", async () => ((await home(A)).changed.length === 0 && (await A.page.locator("[data-dismiss-key]").count()) === 0 ? true : undefined), 60000);
        await shut(A);
        ay = await openApp(A, "notes-y", { ready });
        const out = await sealUntil(ay, bob, "after dismiss", (o) => o.sealed !== "", "a sealed note");
        if (out.kind !== moved.kind || /chang/i.test(out.said)) throw new Error(`${out.kind} (before: ${moved.kind}): ${out.said}`);
        return `${label.slice(0, 110)} | ${out.said}`;
    });
    await step(`the same answer comes again in his reply: it is NOT listed again, and she still seals`, async () => {
        const said = await open(ay, second.sealed, bob);
        if (said !== "Opened: another answer") throw new Error(said);
        const out = await seal(ay, bob, "and again", "#seal-button");
        if (out.sealed === "" || /chang/i.test(out.said)) throw new Error(out.said);
        await panel(A);
        const seen = await home(A);
        const presses = await A.page.locator("[data-dismiss-key]").count();
        await shut(A);
        if (seen.changed.length || presses) throw new Error(JSON.stringify(seen.changed));
        return out.said;
    });
    const errors = A.log.concat(B.log).filter((l) => l.includes("pageerror"));
    say(errors.length === 0, "no page error on either device", errors.slice(0, 2).join(" | "));
} finally {
    if (failed) for (const d of [A, B]) console.log(`--- ${d.label} ---\n${d.log.filter((l) => /dock:|key-roots|pageerror|http 4|http 5|refused|changed|key_/.test(l)).slice(-25).join("\n")}`);
    await browser.close();
}
console.log(failed ? `${failed} FAILED` : "ALL PASS");
process.exit(failed ? 1 : 0);
