// app-keys-other.mjs: a published key that is NOT this device's, and a key that changed, end to end on a test
// chain. The wrong row is made by a direct action (auth-sig's `initAccount`, which a development chain's package
// accounts take unsigned): carol's Account row holds a first-contact key her passkey does not make.
//   PSIBASE_HOST PSIBASE_PORT CHROME NODE_EXTRA_CA_CERTS PLAYWRIGHT_CORE as walk-lib.mjs says; PSIBASE and PSIBASE_ARGS for the direct action
import { execFileSync } from "node:child_process";
import { launch, newDevice, signUp, openApp, dockAccount, testName, originOf, sleep, until } from "./walk-lib.mjs";
import { openSettingsAt, leaveSettings } from "../../Home/ui/e2e/settings-steps.mjs";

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
const WRONG = "03ef766a964d4744e1311fc4230eeb3cd36f4634b5a2ad36a3e830239fbbb619b55a3eb9ea4645ff56fe738b84aeadea0a83471b33a88dba4b8156a73e3eeac139";
const carol = testName("akca");
const dave = testName("akda");
console.log(`accounts: ${carol}, ${dave}   chain: ${originOf("home")}`);
const browser = await launch();
const A = await newDevice(browser, { label: "A (carol)" });
const B = await newDevice(browser, { label: "B (dave)" });
const text = async (frame, id) => (await frame.locator(`#${id}`).innerText()).trim();
const ready = async (f) => (await f.locator("body").getAttribute("data-status").catch(() => null)) === "live" && (await f.locator("body").getAttribute("data-state").catch(() => null)) !== null;
const settled = (frame, id, working) => until(`#${id} to settle`, async () => ((await text(frame, id)) && !(await text(frame, id)).endsWith(working) ? text(frame, id) : undefined), 90000);
const seal = async (frame, to, note, button) => {
    await frame.locator("#to").fill(to);
    await frame.locator("#text").fill(note);
    await frame.locator(button).click();
    const said = await settled(frame, "sent", "Sealing…");
    return { said, sealed: await frame.locator("#sealed").inputValue(), kind: await frame.locator("body").getAttribute("data-sealed-kind") };
};
const open = async (frame, sealed) => {
    await frame.locator("#given").fill(sealed);
    await frame.locator("#open button").first().click();
    return settled(frame, "opened", "Opening…");
};
const panel = async (device) => {
    await device.page.evaluate(() => { if (document.getElementById("me")?.getAttribute("aria-expanded") !== "true") document.getElementById("me")?.click(); });
    await sleep(3000);
};
const shut = (device) => device.page.keyboard.press("Escape").catch(() => undefined);
const home = (device) => device.page.evaluate(() => ({ rows: window.__home?.keyRows ?? null, dot: !!document.querySelector("#me .dot.notice"), label: document.getElementById("me")?.getAttribute("aria-label") ?? "", changed: [...document.querySelectorAll("[data-changed-key]")].map((e) => e.textContent.replace(/\s+/g, " ").slice(0, 260)), other: [...document.querySelectorAll('[data-key-state="other"]')].map((e) => e.textContent.replace(/\s+/g, " ").slice(0, 300)) }));

try {
    await step(`${carol} signs up on device A`, async () => `dock says ${(await signUp(A, carol), await dockAccount(A))}`);
    await step(`${dave} signs up on device B`, async () => `dock says ${(await signUp(B, dave), await dockAccount(B))}`);
    await step(`a direct action gives ${carol} an Account row with a key her passkey does not make`, async () => {
        // (The psibase command and how it reaches the chain, e.g. PSIBASE_ARGS="-a http://<host>/ --proxy unix:<the node's socket>".)
        const api = process.env.PSIBASE_ARGS, psibase = process.env.PSIBASE;
        if (!api || !psibase) throw new Error("PSIBASE (the psibase command) and PSIBASE_ARGS (how it reaches the chain) are needed");
        const action = JSON.stringify([{ sender: "auth-sig", service: "key-roots", method: "initAccount", data: { account: carol, init: { suite: 2, first_contact: WRONG } } }]);
        // (THE SENDER PAYS: `auth-sig` sends this, so the test chain's producer first gives `auth-sig` fuel, as fund.sh
        // does. On a real network nobody funds auth-sig and nobody can sign as it: this is the test's own forgery.)
        const fuel = JSON.stringify([{ sender: "prod", service: "tokens", method: "transfer", data: { token_id: 1, from: { trustee: "prod", beneficiary: "prod", kind: 0, tag: "0" }, to: { trustee: "vserver", beneficiary: "auth-sig", kind: 31, tag: "0" }, amount: { value: 1000000 }, memo: "", data: "", flags: 0, terms: 0 } }]);
        execFileSync(psibase, ["push", ...api.split(" "), "-"], { input: fuel, encoding: "utf8" });
        execFileSync(psibase, ["push", ...api.split(" "), "-"], { input: action, encoding: "utf8" });
        return "pushed";
    });
    let wrongBox = "";
    let by;
    await step(`${dave} seals to ${carol} in notes-y under the key the row holds (first contact), and his device remembers that key`, async () => {
        by = await openApp(B, "notes-y", { ready });
        const out = await until("the row", async () => { const o = await seal(by, carol, "sealed to the wrong key", "#seal-button"); return o.kind === "0" ? o : undefined; }, 60000, 3000);
        wrongBox = out.sealed;
        return out.said;
    });
    let ax;
    await step(`${carol} cannot open it: the key is not hers`, async () => {
        const ay = await openApp(A, "notes-y", { ready });
        const said = await open(ay, wrongBox);
        if (!/^Not opened/.test(said)) throw new Error(said);
        return said;
    });
    await step(`${carol} sends herself a note in notes-x: it applies, and her app key is published`, async () => {
        ax = await openApp(A, "notes-x", { ready });
        const { said } = await seal(ax, carol, `to myself ${Date.now()}`, "#send-button");
        if (!/and sent\.$/.test(said)) throw new Error(said);
        return said;
    });
    await step(`Home lists her account's row as NOT THIS DEVICE'S KEY, with the sentence, and the account button has the dot and the words`, async () => {
        const seen = await until("the other row", async () => { await openSettingsAt(A.page, "keys"); const h = await home(A); return h.rows?.rows?.some((r) => r.app === "" && r.other) ? h : (await leaveSettings(A.page), undefined); }, 60000, 2000);
        if (!seen.dot || !/not this device's/.test(seen.label) || seen.other.length !== 1) throw new Error(JSON.stringify(seen));
        return `${JSON.stringify(seen.rows.rows)} | ${seen.other[0]} | ${seen.label}`;
    });
    await step(`${carol} presses Remove on it: one transaction, the row is gone, NOT held, and the dot goes`, async () => {
        await A.page.locator('#settings [data-key-row=""][data-key-state="other"]').click();
        const seen = await until("the removal", async () => { const h = await home(A); if (h.rows?.said) throw new Error(h.rows.said); return h.rows && !h.rows.busy && !h.rows.rows?.some((r) => r.app === "") ? h : undefined; }, 60000);
        await leaveSettings(A.page);
        if (seen.dot) throw new Error(`the dot stays: ${seen.label}`);
        return JSON.stringify(seen.rows.rows);
    });
    await step(`her next transaction in notes-x publishes HER account key`, async () => {
        ax = await openApp(A, "notes-x", { ready });
        const { said } = await seal(ax, carol, `after the remove ${Date.now()}`, "#send-button");
        if (!/and sent\.$/.test(said)) throw new Error(said);
        return said;
    });
    await step(`${dave} seals to ${carol} again: her key CHANGED, he is told so, and nothing is sealed`, async () => {
        const out = await until("the changed key", async () => { const o = await seal(by, carol, "after the change", "#seal-button"); return /chang/i.test(o.said) ? o : undefined; }, 60000, 3000);
        if (out.sealed !== "") throw new Error(`sealed all the same: ${out.said}`);
        return out.said;
    });
    await step(`Home's panel on ${dave}'s device lists the key that changed; he presses it and it is adopted`, async () => {
        await panel(B);
        const seen = await until("the changed key in the panel", async () => { const h = await home(B); return h.changed.length ? h : undefined; }, 60000);
        await B.page.locator("[data-changed-key]").first().click();
        await until("adopted", async () => (await home(B)).changed.length === 0, 60000);
        await shut(B);
        return seen.changed[0];
    });
    await step(`${dave} seals again: sealed to her true first-contact key, and ${carol} opens it in notes-y`, async () => {
        by = await openApp(B, "notes-y", { ready });
        const out = await seal(by, carol, "to your own key", "#seal-button");
        if (out.kind !== "0" || out.sealed.length < 98) throw new Error(out.said);
        const ay = await openApp(A, "notes-y", { ready });
        const said = await open(ay, out.sealed);
        if (said !== "Opened: to your own key") throw new Error(said);
        return `${out.said} | ${said}`;
    });
    const errors = A.log.concat(B.log).filter((l) => l.includes("pageerror"));
    say(errors.length === 0, "no page error on either device", errors.slice(0, 2).join(" | "));
} finally {
    if (failed) for (const d of [A, B]) console.log(`--- ${d.label} ---\n${d.log.filter((l) => /dock:|key-roots|pageerror|http 4|http 5|refused|changed/.test(l)).slice(-25).join("\n")}`);
    await browser.close();
}
console.log(failed ? `${failed} FAILED` : "ALL PASS");
process.exit(failed ? 1 : 0);
