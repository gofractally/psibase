// SIGNING UP IN A BROWSER UNDER THE REPLAY RULE (gofractally/psibase#2512),
// in Chromium with virtual passkeys, against a running node.
//
// The node's sign-up service signs in hash mode: eight seconds from its
// head block's time. This walks what a new person meets:
//
//   1  A SIGN-UP WITH A PASSKEY, as a new person does it: the provider,
//      the name, the passkey, and into the app as the new account;
//   2  a transfer from that account (it accepts PSI, claims its welcome,
//      sends): the account signs, sequenced;
//   3  THE PROMPT OUTLASTS THE WINDOW: the same sign-up with the passkey's
//      answer held back 12 s. Nothing was signed before the prompt, so
//      nothing has expired after it;
//   4  THE NETWORK DID NOT CONFIRM IN TIME, once: the first request that
//      tells the keys does not reach the service as one (the service is
//      asked with the ticket alone and says, itself, `not-confirmed`). The
//      page asks again by itself; the person sees no error and is in;
//   5  ... and twice: the person reads the sentence, presses "Try again",
//      and is in;
//   6  A SLOW LINK ON THE ONE TRANSACTION A PAGE CARRIES FOR THE SERVICE:
//      an account is frozen and released by its recovery partner
//      (/partner/unfreeze; the sign-up pages call no /create). The push is
//      held on its way for 10 s, so the node refuses it as expired. The
//      page asks the service again; the grant was used up at the first
//      signing; the person reads a plain sentence and is shown the
//      provider again;
//   7  they sign in with the provider once more, on a link that is not
//      slow: released, and in. The time between the service's answer and
//      the push leaving the page is measured.
//
//   PSIBASE_HOST=<host> NODE_EXTRA_CA_CERTS=~/.psibase-dev-ca/ca.pem \
//   CHAIN_DIR=<chain directory> PSIBASE=<path to the psibase client> \
//   APP=tokens SHOTS=<dir> node replay-signup.mjs <port>
//
// Run from a directory that holds this file, signin-lib.mjs and the Tokens
// suite's chain-cli.mjs, welcome.mjs and groups.mjs (or name their
// directory with TOKENS_E2E), and a node_modules with playwright-core.
// ONLY=1,2 runs those steps alone (2 needs 1; 7 needs 6).
process.env.APP ??= "tokens";
const { S, SIGN_IN, T, app, browser, carryOn, check, passkeys, person, port, rand, record, root, sessionSub, shots, signOutEverywhere, signUp, toFirstScreen, visible } = await import("./signin-lib.mjs");
const tokensE2e = process.env.TOKENS_E2E ?? new URL("./", import.meta.url).href;
const { findCli } = await import(new URL("chain-cli.mjs", tokensE2e).href);
const { claimWelcome } = await import(new URL("welcome.mjs", tokensE2e).href);

const cli = findCli(port);
if (!cli) throw new Error("the command-line client or the chain's socket was not found: set PSIBASE and CHAIN_DIR");
const PSI = cli.networkToken();
if (!PSI) throw new Error("this chain has no network token: the walk sends it");
const only = process.env.ONLY ? process.env.ONLY.split(",") : undefined;

// ------------------------------------------------------------- the steps

const results = [];
let shotNo = 0;
const snap = async (p, name) => {
    const file = `${shots}/${String(++shotNo).padStart(2, "0")}-${p.label}-${name}.png`;
    await p.page.screenshot({ path: file, fullPage: true }).catch(() => {});
    return file;
};
const step = async (id, label, p, fn) => {
    if (only && !only.includes(id)) return false;
    const began = Date.now();
    try {
        const out = await fn(p?.page);
        results.push({ id, ok: true });
        console.log(`PASS ${id} ${label}${out ? " — " + out : ""} [${((Date.now() - began) / 1000).toFixed(1)} s]`);
        return true;
    } catch (e) {
        results.push({ id, ok: false });
        console.log(`FAIL ${id} ${label} — ${e.message.split("\n")[0]}`);
        if (p) {
            console.log(`     at ${p.page.url()}  (${await snap(p, `fail-${id}`)})`);
            const text = await p.page.locator("body").innerText().catch(() => "");
            console.log("     text: " + text.replace(/\s+/g, " ").slice(0, 500));
            for (const l of p.said.slice(-14)) console.log("     " + l);
            for (const l of p.asked.slice(-14)) console.log(`     ${l.at} ${l.what} ${l.status ?? ""} ${l.text ?? ""}`);
        }
        return false;
    }
};

// ------------------------------------------------------------ the people

/** The sign-up service's requests and the pushes, as the walk reads them. */
const WATCHED = /\/finalise$|\/partner\/|\/push_transaction|\/oauth\/finish|\/ticket\/info/;
/** A device: a browser profile with its own storage and passkeys. What its pages say and ask is kept, with when. */
const device = async (label) => {
    const p = await person(label, true);
    p.context.setDefaultTimeout(45000);
    p.said = [];
    /** { at (ms), what: "ask <path>" | "answer <path>", keyed, status, text } */
    p.asked = [];
    p.prompts = [];
    p.page.on("console", (m) => {
        const text = m.text();
        p.said.push(`console.${m.type()} ${text.slice(0, 240)}`);
        if (/^PASSKEY_(PROMPT|ANSWER|HELD)/.test(text)) p.prompts.push({ at: Date.now(), text });
    });
    p.context.on("request", (r) => {
        const url = new URL(r.url());
        if (r.method() !== "POST" || !WATCHED.test(url.pathname)) return;
        p.asked.push({ at: Date.now(), what: `ask ${url.pathname}`, keyed: (r.postData() ?? "").includes('"owner"') });
    });
    p.context.on("response", async (r) => {
        const url = new URL(r.url());
        if (r.request().method() !== "POST" || !WATCHED.test(url.pathname)) return;
        const entry = { at: Date.now(), what: `answer ${url.pathname}`, status: r.status(), keyed: (r.request().postData() ?? "").includes('"owner"') };
        p.asked.push(entry);
        entry.text = (await r.text().catch(() => "")).replace(/\s+/g, " ").slice(0, 300);
    });
    return p;
};
const asks = (p, path, keyed) => p.asked.filter((a) => a.what === `ask ${path}` && (keyed === undefined || a.keyed === keyed));
const answers = (p, path) => p.asked.filter((a) => a.what === `answer ${path}`);
const bodyText = async (page) => (await page.locator("body").innerText().catch(() => "")).replace(/\s+/g, " ");
/** The chain's own words for a transaction refused by its time: never for a person to read. */
const RAW = /transaction has expired|submitted too early/i;

/** A new person signs up from the app's first screen. */
const signUpAs = async (p, name) => {
    await toFirstScreen(p.page);
    return signUp(p, name);
};

// --------------------------------------------------------- the wallet

const txSequence = async (p, account) => {
    const r = await p.context.request.post(`${S}://accounts.${root}/graphql`, {
        headers: { "Content-Type": "application/graphql" },
        data: `query { getAccount(accountName: "${account}") { txSequence } }`,
    });
    if (!r.ok()) throw new Error(`the accounts query answered ${r.status()}: ${(await r.text()).slice(0, 120)}`);
    return (await r.json()).data.getAccount.txSequence;
};
const head = async (p) => (await p.context.request.get(`${S}://supervisor.${root}/common/tapos/head`)).json();
const main = (page) => page.locator("main");
const send = async (page, to, amount, memo) => {
    await page.locator('[data-testid="tabbar"]').getByRole("link", { name: "Wallet", exact: true }).click();
    await main(page).locator('[data-testid="actions"]').getByRole("link", { name: "Send", exact: true }).click();
    await page.waitForSelector("#send-to", { timeout: T });
    await page.fill("#send-to", to);
    await page.fill("#send-amount", amount);
    await page.fill("#send-memo", memo);
    await main(page).getByRole("button", { name: "Send", exact: true }).click();
    await page.locator("[data-sonner-toast]").filter({ hasText: "Sent" }).first().waitFor({ timeout: 45000 });
};

// ----------------------------------------------------------- recovery

const state = async (p, name) => String((await record(p, name))?.state ?? "").toLowerCase();
/** Freezes `name` from the manage step, with its passkey (as passkey-replaced.mjs does). */
const freeze = async (p, name) => {
    const { page } = p;
    await page.goto(`${SIGN_IN}?step=manage&app=${app}&path=/&account=${name}`);
    await page.waitForSelector("#view-manage:not([hidden])", { timeout: T });
    await page.click('#view-manage .si-tab:has-text("Security")');
    await page.locator('#view-manage button:has-text("Freeze this account")').first().click();
    await page.locator('#view-manage button:has-text("click again to confirm")').first().click();
    await page.waitForFunction(() => (document.getElementById("mg-notice")?.textContent ?? "").includes("is frozen"), null, { timeout: 60000 });
    check((await state(p, name)) === "frozen", `${name} is ${await state(p, name)}`);
};
/** The passkey is lost: it leaves the device, and the browser is signed out. */
const losePasskey = async (p) => {
    await signOutEverywhere(p);
    for (const c of await passkeys(p)) await p.cdp.send("WebAuthn.removeCredential", { authenticatorId: p.authenticatorId, credentialId: c.credentialId });
};
/** From the first screen to "Recover it" (the name, no passkey on the device). */
const toRecover = async (p, name) => {
    const { page } = p;
    await toFirstScreen(page);
    await page.fill("#start-name", name);
    await page.waitForSelector("#btn-create:not([disabled])", { timeout: T });
    await page.click("#btn-create");
    await page.waitForSelector("#cancel:not([hidden])", { timeout: T });
    await page.click("#cancel");
    await page.waitForSelector('#below button:has-text("Recover it")', { timeout: T });
    await page.click('#below button:has-text("Recover it")');
};
/** The provider's button on the recovery screen, then the provider's own page where it has one; until `until()` is true. */
const throughProvider = async (p, name, until) => {
    const { page } = p;
    const did = new Set();
    for (const end = Date.now() + 120000; ; ) {
        if (Date.now() > end) throw new Error(`the recovery of ${name} did not get there; did: ${[...did].join(", ")}; the page says: ${(await bodyText(page)).slice(0, 300)}`);
        // (The development provider answers at once, with no page of its own.)
        if (did.has("provider") && (await until())) return [...did];
        if (!did.has("provider") && (await visible(page, "#acct-providers button"))) {
            did.add("provider");
            await page.click("#acct-providers button >> nth=0");
        } else if (!did.has("provider-page") && (await visible(page, "#login"))) {
            did.add("provider-page");
            await page.fill("#login", name);
            await page.click("#approve");
        }
        await page.waitForTimeout(250);
    }
};

// ------------------------------------------------------------------ run

const R = `sr${rand()}1`; // who is paid: the command line's
cli.account(R);

// 1 and 2: the plain sign-up, and a transfer from it.
const N1 = `sa${rand()}1`;
const a = await device("A");
const made1 = await step("1", `a new person signs up with a passkey as ${N1}: the provider, the name, the passkey, and into the app as the account`, a, async () => {
    const did = await signUpAs(a, N1);
    check((await sessionSub(a)) === N1, `the app's session is ${await sessionSub(a)}`);
    const r = await record(a, N1);
    check(!!r && String(r.state).toLowerCase() === "normal" && String(r.owner.seq) === "0", `${N1} on the chain: ${JSON.stringify(r)}`);
    const keyed = asks(a, "/finalise", true);
    const answer = answers(a, "/finalise").filter((x) => x.keyed)[0];
    check(keyed.length === 1, `the keys were told ${keyed.length} times`);
    check(/"created":\s*true/.test(answer?.text ?? ""), `the service answered: ${answer?.text}`);
    check(asks(a, "/push_transaction").length === 0, "the page pushed a transaction of its own during the sign-up");
    check(!RAW.test(await bodyText(a.page)), "the chain's refusal is on the page");
    await snap(a, "signed-up");
    return `did: ${did.join(", ")}; the keys were told once and the service answered in ${answer.at - keyed[0].at} ms: ${answer.text}; the node pushed the creation itself (no push from the page); recovery partner ${r.partner}`;
});

if (made1)
    await step("2", `${N1} accepts PSI, claims its welcome and sends 1.0001 to ${R}: the new account signs, sequenced from the head's time`, a, async (page) => {
        check((await txSequence(a, N1)) === 0, `a new account's txSequence is ${await txSequence(a, N1)}`);
        const at = Math.floor(Date.parse((await head(a)).time.replace(/\.\d+Z$/, "Z")) / 1000);
        await claimWelcome(page, { root, psi: PSI });
        const claimed = await txSequence(a, N1);
        check(claimed >= at && claimed <= at + 120, `after the claim txSequence is ${claimed}; the head's time was ${at}`);
        await send(page, R, "1.0001", "replay walk: from a new account");
        const sent = await txSequence(a, N1);
        check(sent > claimed, `after the transfer txSequence is ${sent}, not above ${claimed}`);
        await snap(a, "transfer");
        return `txSequence 0 -> ${claimed} (the claim) -> ${sent} (the transfer); the head's time was ${at}`;
    });

// 3: the passkey's answer is held back 12 s.
const HOLD = 12000;
const N3 = `sb${rand()}1`;
const b = await device("B");
await b.context.addInitScript((hold) => {
    if (!navigator.credentials || !location.host.startsWith("vault.")) return;
    const orig = navigator.credentials.create.bind(navigator.credentials);
    let held = false;
    navigator.credentials.create = async (o) => {
        const made = await orig(o);
        // (The authenticator has answered; the person has not: the page gets the answer `hold` ms later. Once.)
        if (o?.publicKey && !held) {
            held = true;
            console.log(`PASSKEY_HELD ${hold} ms at=${location.host}`);
            await new Promise((r) => setTimeout(r, hold));
            console.log(`PASSKEY_ANSWER at=${location.host}`);
        }
        return made;
    };
}, HOLD);
await step("3", `the passkey prompt takes ${HOLD / 1000} s (${N3}): longer than a signed transaction lives, and the sign-up goes through, because nothing is signed until the keys exist`, b, async () => {
    const began = Date.now();
    const did = await signUpAs(b, N3);
    check((await sessionSub(b)) === N3, `the app's session is ${await sessionSub(b)}`);
    const heldAt = b.prompts.find((x) => x.text.startsWith("PASSKEY_HELD"));
    const answeredAt = b.prompts.find((x) => x.text.startsWith("PASSKEY_ANSWER"));
    check(!!heldAt && !!answeredAt && answeredAt.at - heldAt.at >= HOLD - 200, `the prompt was held ${answeredAt && heldAt ? answeredAt.at - heldAt.at : "?"} ms: ${JSON.stringify(b.prompts.map((x) => x.text))}`);
    const keyed = asks(b, "/finalise", true);
    check(keyed.length === 1 && keyed[0].at >= answeredAt.at, `the keys were told ${keyed.length} times; the first ${keyed[0] ? keyed[0].at - answeredAt.at : "?"} ms after the passkey answered`);
    // The page asked the service where the sign-up stands BEFORE the prompt (ticket alone): more than 12 s before the keys.
    const standing = asks(b, "/finalise", false)[0];
    check(!!standing && keyed[0].at - standing.at >= HOLD, `the ticket was first shown to the service ${standing ? keyed[0].at - standing.at : "?"} ms before the keys`);
    const answer = answers(b, "/finalise").filter((x) => x.keyed)[0];
    check(/"created":\s*true/.test(answer?.text ?? ""), `the service answered: ${answer?.text}`);
    check(!RAW.test(await bodyText(b.page)), "the chain's refusal is on the page");
    const r = await record(b, N3);
    check(!!r && String(r.state).toLowerCase() === "normal", `${N3} on the chain: ${JSON.stringify(r)}`);
    await snap(b, "slow-passkey");
    return `the passkey answered after ${answeredAt.at - heldAt.at} ms; the keys were told ${keyed[0].at - standing.at} ms after the ticket was first shown, once; created ${answer.at - keyed[0].at} ms later; the whole sign-up took ${((Date.now() - began) / 1000).toFixed(1)} s; did: ${did.join(", ")}`;
});

// 4 and 5: the network does not confirm in time. The first `misses`
// requests that tell the keys reach the service with the ticket alone: the
// service itself answers `not-confirmed`, and has signed nothing.
const unconfirmed = async (p, misses) => {
    let missed = 0;
    await p.context.route("**/finalise", async (route) => {
        const request = route.request();
        const body = request.postData() ?? "";
        if (request.method() !== "POST" || !body.includes('"owner"') || missed >= misses) return route.continue();
        missed += 1;
        const response = await route.fetch({ postData: JSON.stringify({ ticket: JSON.parse(body).ticket }) });
        await route.fulfill({ response });
    });
    return () => missed;
};
const NOT_CONFIRMED = (name) => `The network did not confirm ${name} in time. Nothing was lost: try again, or choose another name.`;

const N4 = `sc${rand()}1`;
const c = await device("C");
await step("4", `the network does not confirm ${N4} in time, once: the page asks again by itself, the person is shown no error and is in`, c, async () => {
    const missed = await unconfirmed(c, 1);
    let shown = false;
    const watch = setInterval(async () => {
        if ((await c.page.locator("#title").innerText().catch(() => "")) === "The account was not created") shown = true;
    }, 100);
    try {
        await signUpAs(c, N4);
    } finally {
        clearInterval(watch);
    }
    check((await sessionSub(c)) === N4, `the app's session is ${await sessionSub(c)}`);
    const keyed = answers(c, "/finalise").filter((x) => x.keyed);
    check(missed() === 1 && keyed.length === 2, `the keys were told ${keyed.length} times (${missed()} unconfirmed)`);
    check(/not-confirmed/.test(keyed[0].text) && /"created":\s*true/.test(keyed[1].text), `the service answered: ${keyed.map((k) => k.text).join(" | ")}`);
    check(!shown, 'the person was shown "The account was not created"');
    check(c.said.some((l) => l.includes("it is asked once more")), "the page did not say that it asks again");
    await snap(c, "asked-again");
    return `first answer: ${keyed[0].text}; the page asked again ${asks(c, "/finalise", true)[1].at - keyed[0].at} ms later by itself: ${keyed[1].text}`;
});

const N5 = `sd${rand()}1`;
const d = await device("D");
await step("5", `the network does not confirm ${N5} in time, twice: the person reads a plain sentence, presses "Try again", and is in`, d, async (page) => {
    const missed = await unconfirmed(d, 2);
    let read = "";
    const pressed = (async () => {
        await page.waitForFunction(() => document.getElementById("title")?.textContent === "The account was not created", null, { timeout: 120000 });
        read = (await page.locator("#lede").innerText()).replace(/\s+/g, " ").trim();
        await snap(d, "the-sentence");
        check((await page.locator("#act").innerText()).trim() === "Try again", `the button says "${await page.locator("#act").innerText()}"`);
        await page.click("#act");
    })();
    await signUpAs(d, N5);
    await pressed;
    check(read === NOT_CONFIRMED(N5), `the person read: "${read}"`);
    check((await sessionSub(d)) === N5, `the app's session is ${await sessionSub(d)}`);
    const keyed = answers(d, "/finalise").filter((x) => x.keyed);
    check(missed() === 2 && keyed.length === 3 && /"created":\s*true/.test(keyed[2].text), `the keys were told ${keyed.length} times: ${keyed.map((k) => k.text).join(" | ")}`);
    await snap(d, "tried-again");
    return `the person read "${read}"; the third request: ${keyed[2].text}`;
});

// 6 and 7: the sponsor's transaction, carried by the page, on a slow link.
const N6 = `se${rand()}1`;
const e = await device("E");
const LATE = `${N6} was not released: the request took too long to reach the network. Nothing was changed. Sign in once more the way you did when you created the account.`;
const SLOW = 10000;
const frozen = await step("6", `${N6} is frozen and its passkey lost; its release (the sponsor's transaction, signed for 8 s) is held ${SLOW / 1000} s on a slow link: the node refuses it, the page asks the service again, and the person reads a plain sentence and is shown the provider again`, e, async (page) => {
    await signUpAs(e, N6);
    await freeze(e, N6);
    await losePasskey(e);
    e.asked.length = 0;
    let held = 0;
    await e.context.route("**/push_transaction*", async (route) => {
        if (route.request().method() !== "POST" || held) return route.continue();
        held += 1;
        // The slow link: the push leaves the page at once and arrives SLOW ms later.
        await new Promise((r) => setTimeout(r, SLOW));
        await route.fulfill({ response: await route.fetch() });
    });
    await toRecover(e, N6);
    await throughProvider(e, N6, async () => ((await page.locator("#acct-notice").innerText().catch(() => "")) ?? "").includes("was not released"));
    await e.context.unroute("**/push_transaction*");
    const read = (await page.locator("#acct-notice").innerText()).replace(/\s+/g, " ").trim();
    await snap(e, "release-too-late");
    check(read === LATE, `the person read: "${read}"`);
    check(!RAW.test(await bodyText(page)), `the chain's refusal is on the page: ${(await bodyText(page)).slice(0, 300)}`);
    check(await visible(page, "#acct-providers button"), "the provider is not offered again");
    const grants = answers(e, "/partner/unfreeze");
    const push = answers(e, "/push_transaction")[0];
    check(grants.length === 2 && grants[0].status === 200 && grants[1].status === 403, `the service was asked ${grants.length} times: ${grants.map((g) => `${g.status} ${g.text.slice(0, 80)}`).join(" | ")}`);
    check(RAW.test(push?.text ?? ""), `the node answered the late push: ${push?.status} ${push?.text}`);
    check(asks(e, "/push_transaction").length === 1, `the page pushed ${asks(e, "/push_transaction").length} times`);
    // (Signed out, this browser is told nothing of the account by a query: the page read it again after the failure, and says.)
    check((await bodyText(page)).includes(`${N6} is frozen`), `the page does not say that ${N6} is frozen still`);
    return `the node said of the push that arrived ${SLOW / 1000} s late: ${push.status} ${push.text.slice(0, 140)}; the service's second answer: ${grants[1].status} ${grants[1].text.slice(0, 100)}; the person read "${read}"; the page, having read the account again: "${N6} is frozen"`;
});

if (frozen)
    await step("7", `${N6} signs in with the provider once more, on a link that is not slow: released with new keys, and in`, e, async (page) => {
        e.asked.length = 0;
        await throughProvider(e, N6, async () => {
            const at = new URL(page.url());
            return at.host === `${app}.${root}` && !at.pathname.startsWith("/common/enter") && !(await visible(page, "#signin"));
        });
        const r = await record(e, N6);
        check(String(r.state).toLowerCase() === "normal" && String(r.owner.seq) === "1", `${N6} is now ${JSON.stringify(r)}`);
        check((await sessionSub(e)) === N6, `the app's session is ${await sessionSub(e)}`);
        const grant = answers(e, "/partner/unfreeze");
        const pushes = asks(e, "/push_transaction");
        const pushed = answers(e, "/push_transaction")[0];
        check(grant.length === 1 && grant[0].status === 200 && pushes.length === 1, `the service was asked ${grant.length} times and the page pushed ${pushes.length} times`);
        const gap = pushes[0].at - grant[0].at;
        check(gap >= 0 && gap < 2000, `${gap} ms passed between the service's answer and the push`);
        await snap(e, "released");
        return `between the service's answer (the grant used, the transaction signed) and the push leaving the page: ${gap} ms; the node took it ${pushed.at - pushes[0].at} ms later; owner key number ${r.owner.seq}`;
    });

const failed = results.filter((r) => !r.ok);
console.log(`\n${results.length - failed.length} passed, ${failed.length} failed${failed.length ? ": " + failed.map((r) => r.id).join(", ") : ""}`);
await browser.close();
process.exit(failed.length ? 1 : 0);
