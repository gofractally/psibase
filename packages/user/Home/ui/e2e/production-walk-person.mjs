// THE PRODUCTION WALK, PART 2 (A): A PERSON. On the chain part 1 leaves running (packages/local/XAdmin/ui/e2e: a
// node started as an operator starts it, its vault made and unlocked by the admin's passkey, the chain made through
// the admin page), a person signs up BY PASSKEY through an invite, lands in Home, and sends a second person one
// psi: a transaction signed in their own browser, which the second person's own session then reads from the chain.
//
// Nothing here is given a key, a flag or a secret. Everything it knows of the chain is THE HAND-OFF, one object
// (part 1's last act):
//   network: { host, httpsPort, socket, caCert, chainDir }
//   tools:   { psibase, packages, clpsi }
//   signup:  { open, url, provider, inviter, gift, fuel }
//   chain:   { producer, tokenId, packageSet }
//   admin:   { vault: "unlocked", development: false }
// A hand-off that says `admin.development` (a vault unlocked by --insecure-test-mode or a development secret) is
// refused: that is a test chain, and this walk has no way of running on one.
//
// WHAT ONLY THE NODE'S OPERATOR MAY ASK (the sign-up service's own count of the invites it made) is asked by
// `operator`, which whoever calls gives: the admin page's own request, made in the browser that holds the admin's
// passkey. That browser is part 1's, and a passkey does not move to another process: so this walk is run only in
// the process that ran part 1 (tools/landing/production-walk.mjs), never from a hand-off kept in a file.
//
// NOT SHOWN: the sign-up provider's own round trip. A production network vouches by GitHub, which no test can
// press; part 1 turns the development provider on for the walk and says so in `signup.provider`.
//
//   import { personWalk } from ".../production-walk-person.mjs"; await personWalk(handOff, { operator })
import path from "node:path";

/** The walk. `handOff`: see above. `operator(service, pathAndQuery)`: the node's operator asking one of the node's own services, answered as parsed JSON. `plant`: a fault to put in first (the walk's own proof, see production-walk-person-faults.mjs). Returns what it made (the two accounts), for the walks after it. */
export const personWalk = async (handOff, { plant, operator } = {}) => {
    const { network, signup, chain, admin } = handOff;
    if (admin?.development !== false) throw new Error(`this is not a production chain: the hand-off says admin.development = ${JSON.stringify(admin?.development)}`);
    if (typeof operator !== "function") throw new Error("nobody here can ask as the node's operator: this walk is run by tools/landing/production-walk.mjs, in the process that holds the admin's browser");
    if (admin?.vault !== "unlocked") throw new Error(`the node's vault is ${JSON.stringify(admin?.vault)}: nobody can sign up at a locked node`);
    // (Home's walk library takes the port and the host as its own script would be given them.)
    process.argv[2] = String(network.httpsPort);
    process.env.PSIBASE_HOST = network.host;
    // (PSIBASE_CA is the CA's DIRECTORY everywhere; the hand-off names the certificate in it.)
    process.env.PSIBASE_CA = path.dirname(network.caCert);
    const { person, step, check, carryOn, frameOf, root, originOf, HOME, T, rand, done, browser } = await import(new URL("./lib.mjs", import.meta.url).href);

    /** A question a signed-in page asks through its own host (the network answers who is signed in). */
    const asks = async (page, service, query) => {
        const said = await page.evaluate(
            async ([service, query]) => {
                const reply = await fetch(`/proxy/${service}/graphql`, { method: "POST", headers: { "Content-Type": "application/graphql" }, body: query, cache: "no-store" });
                return { status: reply.status, text: await reply.text() };
            },
            [service, query],
        );
        try {
            return JSON.parse(said.text).data;
        } catch {
            throw new Error(`${service} answered ${said.status}: ${said.text.slice(0, 200)}`);
        }
    };
    /** Every transaction a person's browser pushed: the node's answer to each. */
    const pushesOf = (p) => {
        const pushes = [];
        p.context.on("response", async (response) => {
            if (response.request().method() !== "POST" || !new URL(response.url()).pathname.endsWith("/push_transaction")) return;
            const entry = { status: response.status(), host: new URL(response.url()).host, text: "" };
            pushes.push(entry);
            entry.text = await response.text().catch(() => "");
        });
        return pushes;
    };
    // (Asked while the tab is on its way from one page to the next, the page has nothing to say: that is a no.)
    const atHome = (p, who) => async () => new URL(p.page.url()).host === `home.${root}` && (await p.page.evaluate(() => window.__home?.account).catch(() => undefined)) === who;
    const PSI = chain.tokenId;
    const gift = Number(signup.gift);
    const fixed = (n) => {
        const [whole, part] = n.toFixed(4).split(".");
        return `${whole.replace(/\B(?=(\d{3})+(?!\d))/g, ",")}.${part}`;
    };

    const A = `a${rand()}pw`;
    const B = `b${rand()}pw`;
    const a = await person();
    const b = await person();
    a.pushes = pushesOf(a);
    b.pushes = pushesOf(b);
    // (For showing that a step fails when what it asserts is not so: a fault put between a browser and the node.)
    await plant?.({ a, b });
    let madeBefore;

    await step(a, "the node's sign-up is open, and its operator's inviting account is the one the hand-off names", async () => {
        const said = await operator("x-signup", "/inviter");
        check(said.ready === true && said.account === signup.inviter, `the inviting account is not ready: ${JSON.stringify(said)}`);
        madeBefore = said.made_total;
        return `@${said.account}, ${said.made_total} invites made so far`;
    });

    /** One person signs up: the sign-up service's page, the provider, the invite's page, a passkey in the vault's window, Home. */
    const signsUp = async (p, name) => {
        await p.page.goto(signup.url ?? `${originOf("x-signup")}/?${new URLSearchParams({ app: "home", path: "/" })}`);
        await p.page.waitForSelector("#providers button", { timeout: T });
        const lede = (await p.page.locator("#lede").innerText()).trim();
        check(lede.includes(`@${signup.inviter} invites you`), `the page does not say who invites: "${lede}"`);
        const made = await p.cdp.send("WebAuthn.getCredentials", { authenticatorId: p.authenticatorId });
        check(made.credentials.length === 0, "the device had a passkey before the sign-up");
        p.arrived = undefined;
        await carryOn(p, name, async () => p.arrived !== undefined && (await atHome(p, name)()), 150000);
        // THE PASSKEY: one, made on this person's device in this sign-up, for the network's vault.
        const keys = (await p.cdp.send("WebAuthn.getCredentials", { authenticatorId: p.authenticatorId })).credentials;
        check(keys.length === 1, `the device has ${keys.length} passkeys after the sign-up`);
        check(keys[0].rpId === network.host || keys[0].rpId.endsWith(`.${network.host}`), `the passkey is for ${keys[0].rpId}`);
        check(keys[0].signCount >= 1, "the passkey was made and never used: nothing was unlocked with it");
        // WHAT THE CHAIN SAYS: the account, with a key (auth-sig), and the operator's account as its recovery partner.
        const record = (await asks(p.page, "auth-sig", `{ account(name: "${name}") { state partner owner { seq } active { seq } } }`))?.account;
        check(record && record.partner === signup.inviter, `the chain's record of ${name}: ${JSON.stringify(record)}`);
        return `${name}: invited by @${signup.inviter}, passkey for ${keys[0].rpId} (used ${keys[0].signCount}x), record ${JSON.stringify(record)}`;
    };
    await step(a, `a person signs up by passkey through the operator's invite and is in Home as ${A}; the chain has the account, keyed, with @${signup.inviter} as its partner`, () => signsUp(a, A));
    await step(b, `a second person, on another device, the same: ${B}`, () => signsUp(b, B));
    await step(a, "the sign-up service counted the two invites", async () => {
        const said = await operator("x-signup", "/inviter");
        check(said.made_total === madeBefore + 2, `the service made ${said.made_total - madeBefore} invites in this walk, not 2`);
        return `${madeBefore} -> ${said.made_total}`;
    });

    /** The wallet, IN THE PERSON'S HOME (the dock), as `name`: its frame, on its home screen with the network's token. */
    const wallet = async (p, name) => {
        await p.page.goto(`${HOME}/@tokens/`);
        const end = Date.now() + 90000;
        for (;;) {
            const frame = frameOf(p.page, "tokens");
            const row = frame?.locator(`main [data-testid="token-row"][data-token="${PSI}"]`);
            if (row && (await row.isVisible().catch(() => false))) {
                check((await p.page.evaluate(() => window.__home?.account)) === name, `the dock is not ${name}'s`);
                p.wallet = frame;
                return row;
            }
            if (Date.now() > end) throw new Error(`${name}'s wallet did not come up in Home: "${(await p.page.locator("#note:not([hidden])").innerText().catch(() => "")).replace(/\s+/g, " ")}"`);
            await p.page.waitForTimeout(300);
        }
    };
    // (The wallet's row shows one short number; the amounts in full ride on it, each only where it is not zero:
    // `data-yours`, `data-held-for-you`.)
    const amountOf = async (row) => Number((await row.locator('[data-testid="token-total"][data-yours]').getAttribute("data-yours")).replace(/,/g, ""));

    let hadA, hadB;
    await step(a, `${A}'s wallet shows the invite's gift, ${fixed(gift)} of the network's token, and ${B}'s the same`, async () => {
        const rowA = await wallet(a, A);
        await rowA.locator(`[data-testid="token-total"][data-yours="${fixed(gift)}"]`).waitFor({ timeout: T });
        const rowB = await wallet(b, B);
        await rowB.locator(`[data-testid="token-total"][data-yours="${fixed(gift)}"]`).waitFor({ timeout: T });
        hadA = await amountOf(rowA);
        hadB = await amountOf(rowB);
        return `${hadA} and ${hadB}`;
    });

    const memo = `production walk ${rand()}`;
    await step(a, `${A} sends ${B} 1 of it from the wallet's Send form: ONE transaction, signed in ${A}'s browser, which the node took`, async () => {
        await wallet(a, A);
        const page = a.wallet;
        const from = a.pushes.length;
        await page.locator('[data-testid="tabbar"]').getByRole("link", { name: "Wallet", exact: true }).click();
        await page.locator('main [data-testid="actions"]').getByRole("link", { name: "Send", exact: true }).click();
        await page.fill("#send-to", B);
        await page.fill("#send-amount", "1");
        await page.fill("#send-memo", memo);
        await page.locator("main").getByRole("button", { name: "Send", exact: true }).click();
        await page.locator("[data-sonner-toast]").filter({ hasText: "Sent" }).first().waitFor({ timeout: T });
        const sent = a.pushes.slice(from);
        check(sent.length === 1, `${A}'s browser pushed ${sent.length} transactions for one Send`);
        check(sent[0].status === 200, `the node answered the push ${sent[0].status}: ${sent[0].text.slice(0, 200)}`);
        check(b.pushes.every((push) => push !== sent[0]), "the push was the other person's");
        return `pushed to ${sent[0].host}: ${sent[0].status}`;
    });

    await step(b, `THE CHAIN, AS ${B}'S OWN SESSION READS IT: 1 from @${A} with the memo, waiting for ${B} or in ${B}'s balance; and ${A} has 1 less`, async () => {
        const row = await wallet(b, B);
        const end = Date.now() + T;
        let how = "";
        for (;;) {
            const text = (await row.innerText().catch(() => "")).replace(/\s+/g, " ");
            if ((await amountOf(row).catch(() => NaN)) === hadB + 1) how = "in the balance";
            else if (((await row.locator('[data-testid="token-total"]').getAttribute("data-held-for-you").catch(() => "")) ?? "").includes("1.0000")) how = "held for them, to be taken";
            if (how || Date.now() > end) break;
            await b.page.waitForTimeout(400);
        }
        check(how, `${B}'s wallet shows nothing from ${A}: "${(await row.innerText().catch(() => "")).replace(/\s+/g, " ").slice(0, 200)}"`);
        // The memo, from the chain, on the receiver's Activity.
        await b.wallet.locator('[data-testid="tabbar"]').getByRole("link", { name: "Activity", exact: true }).click();
        await b.wallet.locator("main").getByText(memo, { exact: false }).first().waitFor({ timeout: T });
        const said = (await b.wallet.locator("main").innerText()).replace(/\s+/g, " ");
        check(said.includes(A), `${B}'s Activity has the memo and does not name ${A}: "${said.slice(0, 300)}"`);
        const rowA = await wallet(a, A);
        const left = await amountOf(rowA);
        check(left === hadA - 1, `${A} had ${hadA} and has ${left}`);
        return `${how}; ${A}: ${hadA} -> ${left}`;
    });

    // A SEND THAT CANNOT BE: to a name that has the form of an account's and is no account. THE REFUSAL IS THE WALLET'S
    // OWN, BEFORE ANYTHING IS PUSHED: a name a person types is the account stored under exactly that spelling, which
    // the wallet asks its host for (Tokens client-plugin/src/names.rs `typed`); where none is, it says so, naming
    // what was typed, "No account is registered as @<name>.", and makes no transaction. (A name of another form it
    // refuses before that: "Not an account name: …".) The node is not asked, and has nothing to answer.
    const nobody = `nb${rand()}`;
    await step(a, `${A} sends 1 to @${nobody}, which is no account: the wallet says "Could not send" AND WHY, in words, and ${A} has what they had`, async () => {
        const had = await amountOf(await wallet(a, A));
        const page = a.wallet;
        const from = a.pushes.length;
        await page.locator('[data-testid="tabbar"]').getByRole("link", { name: "Wallet", exact: true }).click();
        await page.locator('main [data-testid="actions"]').getByRole("link", { name: "Send", exact: true }).click();
        await page.fill("#send-to", nobody);
        await page.fill("#send-amount", "1");
        await page.locator("main").getByRole("button", { name: "Send", exact: true }).click();
        const toast = page.locator("[data-sonner-toast]").filter({ hasText: "Could not send" }).first();
        await toast.waitFor({ timeout: T });
        // THE REASON, IN WORDS: what follows "Could not send" in the same toast. It is the wallet's own sentence, WITH
        // THE NAME THAT WAS TYPED: the refusal is of that name and of no other.
        // (The faults: a refusal with no reason, the words alone; one for another cause, e.g. fuel, taken for this
        // one; the sentence about another name than the one typed.)
        const sentence = `No account is registered as @${nobody}.`;
        let said = "", why = "";
        for (const end = Date.now() + 3000; !why && Date.now() < end; await page.waitForTimeout(200)) {
            said = (await toast.innerText().catch(() => said)).replace(/\s+/g, " ").trim();
            why = said.slice(said.indexOf("Could not send") + "Could not send".length).trim();
        }
        check(why.length > 0, `the wallet says "Could not send" and not why: "${said}"`);
        check(why.includes(sentence), `the reason is not the wallet's "${sentence}": "${why}"`);
        const has = await amountOf(await wallet(a, A));
        check(has === had, `${A} had ${had} and has ${has} after a send that was refused`);
        // (What was pushed for it is SAID, whichever it was: nothing, where the wallet refused by itself.)
        const pushed = a.pushes.slice(from);
        return `"${said}"; ${pushed.length ? `${A}'s browser pushed ${pushed.length} transaction(s) for it, which the node answered ${pushed.map((push) => `${push.status}: ${push.text.replace(/\s+/g, " ").slice(0, 160)}`).join(" | ")}` : `nothing was pushed: the refusal is the wallet's own`}; ${A}: ${had} -> ${has}`;
    });

    const used = async (p) => (await p.cdp.send("WebAuthn.getCredentials", { authenticatorId: p.authenticatorId })).credentials[0]?.signCount ?? 0;
    await step(a, `${A} signs out in Home, and signs in again: the name, then THE PASSKEY, presented at the Vault's page and nowhere else, and back in Home`, async () => {
        const { page } = a;
        await page.goto(`${HOME}/`);
        await page.click("#me");
        await page.waitForSelector("#panel-me.open", { timeout: T });
        await page.locator('#panel-me.open [data-do="sign-out"]:visible').first().click({ timeout: T });
        const out = async () => new URL(page.url()).host === `home.${root}` && (await page.evaluate(() => window.__home && window.__home.account === null).catch(() => false));
        let end = Date.now() + 60000;
        while (!(await out())) {
            if (Date.now() > end) throw new Error(`signing out did not end in Home as nobody: ${page.url().slice(0, 120)}`);
            if (await page.locator("#leave-go").isVisible().catch(() => false)) await page.click("#leave-go").catch(() => {});
            await page.waitForTimeout(300);
        }
        const before = await used(a);
        const from = a.navigations.length;
        await page.locator('#welcome [data-do="sign-in"]:visible').first().click({ timeout: T });
        end = Date.now() + 90000;
        let typed = false;
        const did = [];
        while (!(await atHome(a, A)())) {
            if (Date.now() > end) throw new Error(`the sign-in did not end in Home as ${A} (did: ${did.join(", ") || "nothing"}); the tab is at ${page.url().slice(0, 120)}`);
            const go = page.locator("button.si-btn", { hasText: `Log in as ${A}` });
            if (await go.isVisible().catch(() => false)) {
                await go.click().catch(() => {});
                did.push("Log in as");
            } else if (!typed && (await page.locator("#view-welcome:not([hidden]) #start-name").isVisible().catch(() => false))) {
                await page.fill("#start-name", A);
                await page.click("#btn-create");
                typed = true;
                did.push("typed the name");
            } else if (await page.locator("#act:not([hidden])").isVisible().catch(() => false)) {
                await page.click("#act").catch(() => {});
                did.push("pressed the vault's button");
            }
            await page.waitForTimeout(300);
        }
        const after = await used(a);
        check(after > before, `the passkey was not presented: it was used ${before} times before the sign-in and ${after} after (did: ${did.join(", ")})`);
        // WHERE the passkey was asked for: the tab was at the Vault's page on the way, and at no app's.
        const way = a.navigations.slice(from).filter((n) => n.top).map((n) => new URL(n.url).host.split(".")[0]);
        check(way.includes("vault"), `the tab was never at the Vault's page: ${way.join(" > ")}`);
        check(way.every((host) => ["home", "www", "supervisor", "vault"].includes(host)), `the sign-in went by ${way.join(" > ")}`);
        return `${did.join(", ")}; by ${[...new Set(way)].join(" > ")}; the passkey used ${before} -> ${after} times`;
    });

    const memo2 = `after signing in again ${rand()}`;
    await step(a, `from that new session ${A} sends ${B} 1 more, and ${B}'s session reads 2 held for them`, async () => {
        const row = await wallet(a, A);
        const had = await amountOf(row);
        const page = a.wallet;
        const from = a.pushes.length;
        await page.locator('main [data-testid="actions"]').getByRole("link", { name: "Send", exact: true }).click();
        await page.fill("#send-to", B);
        await page.fill("#send-amount", "1");
        await page.fill("#send-memo", memo2);
        await page.locator("main").getByRole("button", { name: "Send", exact: true }).click();
        await page.locator("[data-sonner-toast]").filter({ hasText: "Sent" }).first().waitFor({ timeout: T });
        check(a.pushes.length === from + 1 && a.pushes[from].status === 200, `the pushes of this Send: ${JSON.stringify(a.pushes.slice(from).map((x) => x.status))}`);
        const rowB = await wallet(b, B);
        await rowB.locator('[data-testid="token-total"][data-held-for-you*="2.0000"]').waitFor({ timeout: T });
        await b.wallet.locator('[data-testid="tabbar"]').getByRole("link", { name: "Activity", exact: true }).click();
        await b.wallet.locator("main").getByText(memo2, { exact: false }).first().waitFor({ timeout: T });
        const left = await amountOf(await wallet(a, A));
        check(left === had - 1, `${A} had ${had} and has ${left}`);
        return `${A}: ${had} -> ${left}; ${B} is held 2.0000`;
    });

    // (The Profile page, which Home shows in its frame from the account's menu. A name saved there is one transaction
    // of A's; the page opened again draws what the network has.)
    const shownName = `Walker ${rand()}`;
    await step(a, `${A} opens Profile from Home's account menu, saves the name "${shownName}" and sees "Saved": ONE transaction, which the node took; opened again, the page shows the name`, async () => {
        const profile = async () => {
            await a.page.goto(`${HOME}/`);
            await a.page.waitForFunction((who) => window.__home?.account === who, A, { timeout: T });
            await a.page.locator("#me").click();
            await a.page.locator('#panel-me.open [data-open="profiles"]').click();
            const end = Date.now() + 90000;
            for (;;) {
                const frame = frameOf(a.page, "profiles");
                if (frame && (await frame.locator("#who").innerText().catch(() => "")) === `@${A}` && (await frame.locator('[data-testid="display-name"]').isEnabled().catch(() => false))) return frame;
                if (Date.now() > end) throw new Error(`${A}'s Profile page did not come up in Home: "${(await a.page.locator("#note:not([hidden])").innerText().catch(() => "")).replace(/\s+/g, " ")}"`);
                await a.page.waitForTimeout(300);
            }
        };
        const page = await profile();
        const from = a.pushes.length;
        await page.locator('[data-testid="display-name"]').fill(shownName);
        await page.locator('[data-testid="save"]').click();
        await page.locator('[data-testid="save-status"]').getByText("Saved", { exact: true }).waitFor({ timeout: T });
        const sent = a.pushes.slice(from);
        check(sent.length === 1, `${A}'s browser pushed ${sent.length} transactions for one Save`);
        check(sent[0].status === 200, `the node answered the push ${sent[0].status}: ${sent[0].text.slice(0, 200)}`);
        const again = await profile();
        await again.locator('[data-testid="shown-name"]').getByText(shownName, { exact: true }).waitFor({ timeout: T });
        return `pushed to ${sent[0].host}: ${sent[0].status}; the page opened again shows "${await again.locator('[data-testid="shown-name"]').innerText()}"`;
    });

    return { accounts: [A, B], people: [a, b], done, browser, lib: { step, check, frameOf, root, HOME, T } };
};
