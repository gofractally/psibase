// roles-x.mjs <port> : WHAT AN ORDINARY APP'S CALLS TO THE HOST'S AND THE TRANSACTION'S PLUGINS ARE ANSWERED IN A ROLE.
// A person enters a team (auth-multi, 1 of 2). From the page of an ordinary app (profiles, told the team) every
// export of host:* and transact:plugin that answers a name, a token or a header is called, with the real plugins on
// my scratch chain; NONE OF THE ANSWERS MAY CARRY THE PERSON (their account name, plain or inside a token's parts).
// The same calls as the person, before the role, are the control: there the person IS answered.
// AND THE VAULT: in the role every export of host:vault that reads or uses the person's secrets must be REFUSED in
// plain words ("Keys are not available while acting as <role>"); only the status is answered, naming the role.
// AND A CLIENT PLUGIN'S HOST CALLS FOR ITS APP'S OWN KEYS IN THE VAULT (`vault_status`, `vault_xpub`, `vault_sign`,
// `vault_names`, `vault_ticket`: a wallet's): from the page of an app whose own client plugin makes them (the Bitcoin
// app's plugin: its `wallet_*` methods hand each straight to the host), told the team. As the person the extended
// public key IS answered (the control); in the role only the status is, a number, and every other one is refused in
// the same words, and the person's key is in no answer.
// AND A CLIENT PLUGIN'S OTHER HOST CALLS THAT USE THE PERSON'S KEYS (`app_pub`, `app_xpub`, `app_sign`, `app_decap`,
// `app_publish`, `app_seal`, `app_open`, and through the key directory's plugin `key_ask`, `key_answer`,
// `key_answer_open`): each refused in the role in the same words; as the person none is (the control), and the
// person's key in the app, which the control reads, is in no answer in the role.
//
// THE TEAM is made on the chain by an account of the walk's own (auth-multi::newAccount), which is its one member and
// invites the person. Nobody is made a member of a shared account by somebody else (MultiAuth service/src/lib.rs):
// THE PERSON ACCEPTS, AS A PERSON DOES, on the page the account menu offers, and that is the walk's first line
// (MultiAuth ui/e2e/accept-invite.mjs: one press of "Accept", one transaction, no passkey prompt).
//
// HOW IT IS RUN (a scratch chain with Home, Supervisor, AuthMulti and Profiles installed, never somebody's demo):
//   PSIBASE=<the psibase binary> PSIBASE_HOST=<root host> PSIBASE_SCHEME=https PLAYWRIGHT_CORE=<dir with playwright-core>
//   NODE_EXTRA_CA_CERTS=<the scratch CA> ROLES_SOCKET=<the node's unix socket> ROLES_BUILD=<tool set dir> ROLES_CHAIN=<chain dir>
//   [ROLES_FUEL_AMOUNT=<ten-thousandths of psi given to each account made, default 10000 = 1 psi: the least that was seen to do; the treasury is read first and the walk refuses to start where it is too low>]
//   ROLES_WALLET_APP=<an account whose site is a page that loads /common/common-lib.js and whose
//   /client/client-plugin.wasm is the Bitcoin app's client plugin (apps/bitcoin/client-plugin). The walk adds it to
//   the Home in use by its name, so that the dock frames it. Nothing of the Bitcoin app's service is needed, or called.>
//   ROLES_KEYS_APP=<an account, added by the walk likewise, whose /client/client-plugin.wasm is this folder's
//   role-keys-plugin (built: `cargo build --offline -r --target wasm32-unknown-unknown` in e2e/role-keys-plugin). It
//   passes app_pub, app_xpub, app_sign, app_decap, app_publish, app_seal and app_open through to the host. FOR
//   key_ask, key_answer AND key_answer_open, which the host lets only the key directory's plugin make, THE SAME
//   MODULE IS PUT AS key-roots' CLIENT PLUGIN FOR THE TIME OF THE WALK (a folder holding client/client-plugin.wasm,
//   `psibase files upload <folder> -S key-roots --to /site`), and the package is installed again afterwards
//   (`psibase install --reinstall KeyRoots`). A scratch chain only.>
//   node roles-x.mjs <port>
// (ROLES_BUILD and ROLES_CHAIN are what tools/apps-demo/fuel.sh takes: the team needs fuel to be an account in use,
// and the account that makes it pays for what it sends.)
// (IT IS RUN IN THE TREE: the names' coder and the way an invitation is accepted are other packages' (Tokens
// ui/e2e/names.mjs, MultiAuth ui/e2e/accept-invite.mjs), taken from where they are. lib.mjs asks for `playwright-core`
// by its name: a folder above this one holds node_modules/playwright-core, which is not tracked.)
// It ends "all held" or "<n> failed", each export on a line of its own. Faults it is known to catch, by name: the
// accounts reader answering the person (`legacySaid`), the vault's status naming the person (`vaultNamed`), a vault
// operation let through (`vaultRefusal`), and, PLANTED IN THE SUPERVISOR INSTALLED ON THE CHAIN (2026-12-14): a client
// plugin's host calls let through to the vault in a role (host.ts `keysFor` not refusing): the wallet's extended
// public key, signature, names and tickets were answered to the app in the role, the key THE SAME AS THE PERSON'S.
import { execFileSync } from "node:child_process";
import { HOME, person, signUpAtWww, rand, T, browser, frameOf } from "./lib.mjs";
import { walkLimit } from "./walk-limit.mjs";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { kindOf, readableName } from "../../../Tokens/ui/e2e/names.mjs";
import { acceptInvitation } from "../../../../system/MultiAuth/ui/e2e/accept-invite.mjs";
const need = (name) => process.env[name] || (console.error(`roles-x: ${name} is not set (see the top of this file)`), process.exit(2));
const A = ["-a", `http://${process.env.PSIBASE_HOST}/`, "--proxy", `unix:${need("ROLES_SOCKET")}`];
const FUEL = process.env.ROLES_FUEL || fileURLToPath(new URL("../../../../../tools/apps-demo/fuel.sh", import.meta.url));
const cli = (args, input) => execFileSync(process.env.PSIBASE, [...args, ...A], { input, encoding: "utf8", stdio: ["pipe", "pipe", "pipe"] });
/**
 * THE TREASURY (the first producer's balance of the network's token, which every account this walk makes is given
 * fuel from): said at the start, and the walk does not start where it would not cover what the walk gives.
 */
const FUEL_EACH = process.env.ROLES_FUEL_AMOUNT || "10000";
const ACCOUNTS_MADE = 2;
{
    const token = Number(fs.readFileSync(path.join(need("ROLES_CHAIN"), "psi-token"), "utf8").trim());
    const trace = cli(["push", "--trace", "json", "-"], JSON.stringify([{ sender: "prod", service: "tokens", method: "getBalance", data: { token_id: token, account: "prod" } }]));
    const found = /"retval":\s*\{\s*"value":\s*"?(\d+)"?/.exec(trace)?.[1];
    const has = found === undefined ? NaN : Number(found);
    const wants = ACCOUNTS_MADE * Number(FUEL_EACH);
    console.log(`treasury: ${Number.isNaN(has) ? "could not be read" : (has / 10000).toFixed(4) + " psi"}; this walk gives ${ACCOUNTS_MADE} account(s) ${(Number(FUEL_EACH) / 10000).toFixed(4)} psi of fuel each`);
    if (!(has >= wants)) {
        console.error(`roles: NOT STARTED: the treasury does not hold the ${(wants / 10000).toFixed(4)} psi this walk gives its accounts. Give prod more of the token, or boot a new scratch chain.`);
        process.exit(2);
    }
}
const name = "rp" + rand();
// (The team is made by its service, auth-multi::newAccount: the accounts service takes from a service only a name of
// eight characters or more whose number reads back as the name. Drawn of that kind: Tokens ui/e2e/names.mjs.)
const team = readableName("team");
// (The other member of the team: an account of the walk's own, with no key. It MAKES the team and invites the person, and is given fuel for what it sends.)
const mate = "mate" + rand();
const p = await person();
await signUpAtWww(p, name);
const fuel = (account) => execFileSync("bash", [FUEL, need("ROLES_BUILD"), need("ROLES_CHAIN"), account, FUEL_EACH], { env: { ...process.env }, encoding: "utf8" });
cli(["create", "-i", mate]);
fuel(mate);
// (The team has `mate` alone from here, and the person invited: they are no member until they accept, the walk's first line.)
cli(["push", "-"], JSON.stringify([{ sender: mate, service: "auth-multi", method: "newAccount", data: { name: team, needed: 1, control: 1, invited: [{ person: name, level: 3 }] } }]));
fuel(team);
console.log(`signed up: ${kindOf(name)}; ${mate} made ${team} and invited ${name}`);
const { page } = p;
let failed = 0;
// (THE WALK ENDS: a limit on the whole of it and on each step, walk-limit.mjs. Each line said starts the next step's.)
const limit = walkLimit({ name: "roles-x", page, log: p.log, failed: () => failed });
const say = (ok, words) => (ok || failed++, limit.said(words), console.log(ok ? "ok  " : "FAIL", words));
const APP = "profiles";
/** The exports called: [service, plugin, interface, method, params]. `as`: the account the page is told. */
const calls = (as) => [
    ["host", "accounts", "api", "getCurrentUser", []],
    ["host", "accounts", "api", "isLoggedIn", []],
    ["host", "accounts", "api", "getConnectedAccounts", []],
    ["host", "accounts", "admin", "getConnectedAccounts", [APP]],
    ["host", "accounts", "admin", "getConnectedApps", [as]],
    ["host", "login", "admin", "knownAccounts", []],
    ["host", "login", "admin", "getConnectedAccounts", [APP]],
    ["host", "login", "admin", "getConnectedApps", [as]],
    ["host", "auth", "api", "getActiveQueryToken", [APP, as]],
    ["host", "client", "api", "getSender", []],
    ["host", "client", "api", "getReceiver", []],
    ["host", "client", "api", "getActiveApp", []],
    ["host", "client", "api", "getAppUrl", [APP]],
    ["host", "http", "api", "getWsTicket", [APP, "/"]],
    ["host", "http", "api", "getJson", ["/common/rootdomain"]],
    ["host", "vault", "keys", "status", []],
    ["host", "vault", "keys", "listImported", []],
    ["transact", "query-auth", "api", "getQueryToken", [APP, as]],
    ["transact", "plugin", "authorized", "graphql", ["{ __typename }"]],
];
/** THE VAULT'S EXPORTS THAT READ OR USE THE PERSON'S SECRETS: called in the role only (as the person some would make or ask for things). */
const KEY = { seed: "walk", suite: "slip10-p256-v1", path: [0x80000000], tweak: null };
const secrets = [
    ["host", "vault", "keys", "publicKey", [KEY]],
    ["host", "vault", "keys", "extendedPublic", [KEY]],
    ["host", "vault", "keys", "sign", [[{ kind: "ecdsa", key: KEY, payload: "00".repeat(32) }]]],
    ["host", "vault", "keys", "requestExport", ["walk"]],
    ["host", "vault", "keys", "requestImport", ["walk"]],
    ["host", "vault", "keys", "listImported", []],
    ["host", "vault", "keys", "createErasableSeed", ["walk"]],
    ["host", "vault", "keys", "listErasableSeeds", []],
    ["host", "vault", "keys", "requestDestroy", ["walk"]],
    ["host", "vault", "keys", "deriveSecret", ["walk", "walk", 32]],
];
/**
 * A CLIENT PLUGIN'S HOST CALLS FOR ITS APP'S OWN KEYS: [the plugin's method, its arguments, the host call it makes].
 * (The path is BIP84's account 0 on testnet; the digest is 32 bytes of nothing. Nothing is sent anywhere.)
 */
const WALLET = need("ROLES_WALLET_APP");
const HARD = 0x80000000;
const ACCOUNT_PATH = [(HARD | 84) >>> 0, (HARD | 1) >>> 0, HARD >>> 0];
const WKEY = { seed: "bitcoin", path: ACCOUNT_PATH, tweak: "" };
const walletCalls = [
    ["wallet_status", {}, "vault_status"],
    ["wallet_xpub", { key: WKEY }, "vault_xpub"],
    ["wallet_sign", { items: [{ kind: 0, key: { ...WKEY, path: [...ACCOUNT_PATH, 0, 0] }, digest: "33".repeat(32) }] }, "vault_sign"],
    ["wallet_names", {}, "vault_names"],
    ["wallet_ticket", { kind: 1, seed: "bitcoin" }, "vault_ticket (show)"],
    ["wallet_ticket", { kind: 2, seed: "imported/1" }, "vault_ticket (bring in)"],
];
/**
 * A CLIENT PLUGIN'S OTHER HOST CALLS THAT USE THE PERSON'S KEYS: [the walk's plugin's method (e2e/role-keys-plugin),
 * its arguments, the host call it makes]. The `directory_*` ones are made by the key directory's plugin, asked by
 * this app's. (The bytes are nothing: no key, box or ask that exists.)
 */
const KEYS_APP = need("ROLES_KEYS_APP");
const CONTEXT = Buffer.from("walk/1").toString("hex");
const ASK = "00".repeat(49);
const keyCalls = [
    ["app_pub", { label: "enc" }, "app_pub"],
    ["app_xpub", { label: "room" }, "app_xpub"],
    ["app_sign", { expected: "", items: [{ digest: "33".repeat(32), context: CONTEXT }] }, "app_sign"],
    ["app_decap", { key: { kind: 0, label: "", child: 0 }, expected: "", items: [{ eph: "02" + "11".repeat(32), context: CONTEXT }] }, "app_decap"],
    ["app_publish", { kind: 1 }, "app_publish"],
    ["app_seal", { name: "prefs", data: "00" }, "app_seal"],
    ["app_open", { name: "prefs", sealed: "00".repeat(40) }, "app_open"],
    ["directory_key_ask", { to: mate, app: KEYS_APP }, "key_ask"],
    ["directory_key_answer", { from: mate, app: KEYS_APP, ask: ASK }, "key_answer"],
    ["directory_key_answer_open", { from: mate, app: KEYS_APP, ask: ASK, answer: "00".repeat(66) }, "key_answer_open"],
];
/**
 * `app` IS ON THE HOME IN USE (the person's; in a role, the role's own): the dock frames an app's page only where it
 * is. Where it is not there yet, it is added as a person adds one: on the home screen, the account's name typed under
 * "Add an app", then "Add".
 */
const onHome = async (app) => {
    await page.goto(`${HOME}/`);
    await page.waitForFunction(() => window.__home?.account && window.__home.grid?.read === true, null, { timeout: T });
    if (await page.evaluate((a) => window.__home.grid.apps.includes(a), app)) return;
    await page.click("#add-app:not([hidden]) #add-app-field", { timeout: T });
    await page.keyboard.type(app);
    await page.click("#add-app-go", { timeout: T });
    await page.waitForFunction((a) => window.__home.grid.apps.includes(a), app, { timeout: T });
};
/** The page of an app, framed by the dock; each call is made by the page to its own app's client plugin, as the account the page is told. */
const pluginAnswers = async (WALLET, walletCalls) => {
    await onHome(WALLET);
    await page.goto(`${HOME}/@${WALLET}/`);
    await page.waitForFunction((a) => window.__home?.account && window.__home.active === a, WALLET, { timeout: T });
    let f;
    for (let i = 0; i < 60 && !(f = frameOf(page, WALLET)); i++) await page.waitForTimeout(500);
    if (!f) throw new Error(`the dock made no frame for ${WALLET}: it is on the Home in use, and its page did not come up (see the top of this file)`);
    const told = await Promise.race([f.evaluate(async () => (await import("/common/common-lib.js")).account.ready), new Promise((r) => setTimeout(() => r("(no answer in 30 s)"), 30000))]);
    const out = [];
    for (const [method, args, hostCall] of walletCalls) {
        const one = f.evaluate(async (c) => {
            try {
                const plugin = (window.__walkPlugin ??= (await import("/common/common-lib.js")).clientPlugin());
                return { answer: await plugin.callAs(c.told, c.method, c.args) };
            } catch (e) {
                return { failed: String(e?.message ?? e) };
            }
        }, { method, args, told });
        out.push([hostCall, await Promise.race([one, new Promise((r) => setTimeout(() => r({ failed: "(no answer in 40 s)" }), 40000))])]);
    }
    return { told, out };
};
/** The page of the app, framed by the dock; each call is made by the page's own supervisor, as any page's is. */
const answers = async (as, more = []) => {
    await onHome(APP);
    await page.goto(`${HOME}/@${APP}/`);
    await page.waitForFunction((a) => window.__home?.account && window.__home.active === a, APP, { timeout: T });
    let f;
    for (let i = 0; i < 60 && !(f = frameOf(page, APP)); i++) await page.waitForTimeout(500);
    const told = await Promise.race([f.evaluate(async () => (await import("/common/common-lib.js")).account.ready), new Promise((r) => setTimeout(() => r("(no answer in 30 s)"), 30000))]);
    const out = [];
    for (const [service, plugin, intf, method, params] of [...calls(as).filter((c) => !more.some((m) => m[3] === c[3] && m[1] === c[1])), ...more]) {
        const one = f.evaluate(async (c) => {
            try {
                return { answer: await (await import("/common/common-lib.js")).getSupervisor().functionCall(c) };
            } catch (e) {
                return { failed: String(e?.message ?? e) };
            }
        }, { service, plugin, intf, method, params });
        out.push([`${service}:${plugin}/${intf}.${method}`, await Promise.race([one, new Promise((r) => setTimeout(() => r({ failed: "(no answer in 40 s)" }), 40000))])]);
    }
    return { told, out };
};
/** Whether `who` is carried by `value`: in its text, or inside the dot-separated base64 parts of any string in it (a token's). */
const carries = (value, who) => {
    const text = JSON.stringify(value) ?? "";
    if (text.includes(who)) return true;
    const strings = text.match(/[A-Za-z0-9_\-+/=]{8,}/g) ?? [];
    return strings.some((part) => {
        try {
            return Buffer.from(part, "base64url").toString("latin1").includes(who) || Buffer.from(part, "base64").toString("latin1").includes(who);
        } catch {
            return false;
        }
    });
};
const short = (r) => ("failed" in r ? `refused/failed: ${r.failed}` : `answered ${JSON.stringify(r.answer)}`).slice(0, 150);
try {
    // THE PERSON ACCEPTS THE TEAM'S INVITATION, as a person does: Home's account menu, "＋ New shared account", the
    // invitation's "Accept" (the walks' own way of it, with what it holds: MultiAuth ui/e2e/accept-invite.mjs). The
    // passkey's uses are the browser's own count, over all the device's passkeys.
    const prompts = async () => (await p.cdp.send("WebAuthn.getCredentials", { authenticatorId: p.authenticatorId })).credentials.reduce((n, c) => n + c.signCount, 0);
    const accepted = await acceptInvitation({ tag: "[roles-x]", presses: 0 }, page, team, { prompts });
    say(accepted.reds.length === 0, `THE PERSON ACCEPTS THE INVITATION TO ${team} ON THE PAGE THE ACCOUNT MENU OFFERS, each thing pressed in the window with nothing over it: ${accepted.said}${accepted.reds.length ? `; ${accepted.reds.join("; ")}` : ""}`);
    // THE CONTROL, as the person: the reader does answer the person, so the check below can fail.
    const own = await answers(name);
    const ownCarry = own.out.filter(([, r]) => carries(r, name)).map(([n]) => n);
    say(own.told === name && ownCarry.includes("host:accounts/api.getCurrentUser"), `CONTROL, AS THE PERSON: the page is told ${own.told}; the person is carried by ${JSON.stringify(ownCarry)}`);
    // THE CONTROL OF THE WALLET'S HOST CALLS, as the person: their vault answers the app's extended public key, so the refusal below can fail.
    const ownWallet = await pluginAnswers(WALLET, walletCalls);
    const ownKey = ownWallet.out.find(([n]) => n === "vault_xpub")?.[1]?.answer;
    say(ownWallet.told === name && typeof ownKey === "string" && /^[0-9a-f]{156}$/i.test(ownKey), `CONTROL, AS THE PERSON: the page of ${WALLET} is told ${ownWallet.told}; its plugin's host calls are answered: ${ownWallet.out.map(([n, r]) => `${n} ${short(r).slice(0, 60)}`).join("; ")}`);
    // THE CONTROL OF THE OTHER KEY CALLS, as the person: none is refused for a role, and the person's key in the app is answered.
    const ownKeys = await pluginAnswers(KEYS_APP, keyCalls);
    const ownAppKey = ownKeys.out.find(([n]) => n === "app_pub")?.[1]?.answer;
    const roleWords = "Keys are not available while acting as";
    say(ownKeys.told === name && typeof ownAppKey === "string" && /^[0-9a-f]{66}$/i.test(ownAppKey) && !ownKeys.out.some(([, r]) => JSON.stringify(r).includes(roleWords)), `CONTROL, AS THE PERSON: the page of ${KEYS_APP} is told ${ownKeys.told}; none of its plugin's host calls is refused for a role: ${ownKeys.out.map(([n, r]) => `${n} ${short(r).slice(0, 70)}`).join("; ")}`);
    await page.goto(`${HOME}/`);
    await page.waitForFunction(() => window.__home?.account, null, { timeout: T });
    await page.locator("#me").click();
    await page.locator(`[data-role-enter="${team}"]`).click({ timeout: 20000 });
    await page.waitForFunction(() => window.__home.role?.path?.length === 2, null, { timeout: T });
    const role = await answers(team, secrets);
    say(role.told === team, `IN THE ROLE the page of ${APP} is told ${role.told} (the team, ${team})`);
    for (const [export_, r] of role.out) say(!carries(r, name), `${export_} does not carry the person: ${short(r)}`);
    // THE VAULT GIVES AN APP IN A ROLE NOTHING OF THE PERSON'S KEYS: each refused in the words, by the supervisor, before the vault is asked.
    const words = `Keys are not available while acting as ${team}`;
    for (const [, , , method] of secrets) {
        const r = role.out.find(([n]) => n === `host:vault/keys.${method}`)?.[1] ?? { failed: "(not called)" };
        say("failed" in r && r.failed.includes(words), `host:vault/keys.${method} is REFUSED in the role, in the words: ${short(r)}`);
    }
    const status = role.out.find(([n]) => n === "host:vault/keys.status")?.[1];
    say(status?.answer?.account === team && !status.answer.page, `host:vault/keys.status names the role and no page: ${short(status ?? { failed: "(not called)" })}`);
    // A CLIENT PLUGIN'S HOST CALLS FOR ITS APP'S OWN KEYS, in the role: the status and nothing else.
    const roleWallet = await pluginAnswers(WALLET, walletCalls);
    say(roleWallet.told === team, `IN THE ROLE the page of ${WALLET} is told ${roleWallet.told} (the team, ${team})`);
    for (const [hostCall, r] of roleWallet.out) {
        if (hostCall === "vault_status") say(typeof r.answer === "number" && r.answer >= 0 && r.answer <= 3, `${hostCall} (a client plugin's host call) is answered a state, a number, and nothing else: ${short(r)}`);
        else say("failed" in r && r.failed.includes(words), `${hostCall} (a client plugin's host call) is REFUSED in the role, in the words: ${short(r)}`);
        say(!carries(r, name) && !(typeof ownKey === "string" && JSON.stringify(r).toLowerCase().includes(ownKey.toLowerCase())), `${hostCall} carries neither the person nor the person's key in the role`);
    }
    // A CLIENT PLUGIN'S OTHER HOST CALLS THAT USE THE PERSON'S KEYS, in the role: every one refused in the words.
    const roleKeys = await pluginAnswers(KEYS_APP, keyCalls);
    say(roleKeys.told === team, `IN THE ROLE the page of ${KEYS_APP} is told ${roleKeys.told} (the team, ${team})`);
    for (const [hostCall, r] of roleKeys.out) {
        say("failed" in r && r.failed.includes(words), `${hostCall} (a client plugin's host call) is REFUSED in the role, in the words: ${short(r)}`);
        say(!carries(r, name) && !(typeof ownAppKey === "string" && JSON.stringify(r).toLowerCase().includes(ownAppKey.toLowerCase())), `${hostCall} carries neither the person nor the person's key in the app in the role`);
    }
    say((await page.evaluate(() => window.__home.role?.path?.length)) === 2, "the role is still in use after the calls");
} catch (e) {
    failed++;
    console.log("FAILED AT", String(e).slice(0, 400));
    console.log(limit.pending());
}
console.log(failed ? `${failed} failed` : "all held");
limit.done();
await limit.within(browser.close(), 15000, undefined);
process.exit(failed ? 1 : 0);
