// roles-x.mjs <port> : WHAT AN ORDINARY APP'S CALLS TO THE HOST'S AND THE TRANSACTION'S PLUGINS ARE ANSWERED IN A ROLE.
// A person enters a team (auth-multi, 1 of 2). From the page of an ordinary app (profiles, told the team) every
// export of host:* and transact:plugin that answers a name, a token or a header is called, with the real plugins on
// my scratch chain; NONE OF THE ANSWERS MAY CARRY THE PERSON (their account name, plain or inside a token's parts).
// The same calls as the person, before the role, are the control: there the person IS answered.
// AND THE VAULT: in the role every export of host:vault that reads or uses the person's secrets must be REFUSED in
// plain words ("Keys are not available while acting as <role>"); only the status is answered, naming the role.
//
// HOW IT IS RUN (a scratch chain with Home, Supervisor, AuthMulti and Profiles installed, never somebody's demo):
//   PSIBASE=<the psibase binary> PSIBASE_HOST=<root host> PSIBASE_SCHEME=https PLAYWRIGHT_CORE=<dir with playwright-core>
//   NODE_EXTRA_CA_CERTS=<the scratch CA> ROLES_SOCKET=<the node's unix socket> ROLES_BUILD=<tool set dir> ROLES_CHAIN=<chain dir>
//   [ROLES_FUEL_AMOUNT=<ten-thousandths of PSI given to each account made, default 10000 = 1 PSI: the least that was seen to do; the treasury is read first and the walk refuses to start where it is too low>]
//   node roles-x.mjs <port>
// (ROLES_BUILD and ROLES_CHAIN are what tools/apps-demo/fuel.sh takes: the team needs fuel to be an account in use.)
// (Like the other walks here it is run from a folder where `playwright-core` resolves, beside lib.mjs; copied there,
// it is told where fuel.sh is with ROLES_FUEL=<this tree>/tools/apps-demo/fuel.sh.)
// It ends "all held" or "<n> failed", each export on a line of its own. Faults it is known to catch, by name: the
// accounts reader answering the person (`legacySaid`), the vault's status naming the person (`vaultNamed`), a vault
// operation let through (`vaultRefusal`).
import { execFileSync } from "node:child_process";
import { HOME, person, signUpAtWww, rand, T, browser, frameOf } from "./lib.mjs";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
const need = (name) => process.env[name] || (console.error(`roles-x: ${name} is not set (see the top of this file)`), process.exit(2));
const A = ["-a", `http://${process.env.PSIBASE_HOST}/`, "--proxy", `unix:${need("ROLES_SOCKET")}`];
const FUEL = process.env.ROLES_FUEL || fileURLToPath(new URL("../../../../../tools/apps-demo/fuel.sh", import.meta.url));
const cli = (args, input) => execFileSync(process.env.PSIBASE, [...args, ...A], { input, encoding: "utf8", stdio: ["pipe", "pipe", "pipe"] });
/**
 * THE TREASURY (the first producer's balance of the network's token, which every account this walk makes is given
 * fuel from): said at the start, and the walk does not start where it would not cover what the walk gives.
 */
const FUEL_EACH = process.env.ROLES_FUEL_AMOUNT || "10000";
const ACCOUNTS_MADE = 1;
{
    const token = Number(fs.readFileSync(path.join(need("ROLES_CHAIN"), "psi-token"), "utf8").trim());
    const trace = cli(["push", "--trace", "json", "-"], JSON.stringify([{ sender: "prod", service: "tokens", method: "getBalance", data: { token_id: token, account: "prod" } }]));
    const found = /"retval":\s*\{\s*"value":\s*"?(\d+)"?/.exec(trace)?.[1];
    const has = found === undefined ? NaN : Number(found);
    const wants = ACCOUNTS_MADE * Number(FUEL_EACH);
    console.log(`treasury: ${Number.isNaN(has) ? "could not be read" : (has / 10000).toFixed(4) + " PSI"}; this walk gives ${ACCOUNTS_MADE} account(s) ${(Number(FUEL_EACH) / 10000).toFixed(4)} PSI of fuel each`);
    if (!(has >= wants)) {
        console.error(`roles: NOT STARTED: the treasury does not hold the ${(wants / 10000).toFixed(4)} PSI this walk gives its accounts. Give prod more of the token, or boot a new scratch chain.`);
        process.exit(2);
    }
}
const name = "rp" + rand();
const team = "team" + rand();
// (The other member of every account made here: an account of the walk's own, which sends nothing and is given no fuel.)
const mate = "mate" + rand();
const p = await person();
await signUpAtWww(p, name);
cli(["create", "-i", mate]);
cli(["create", "-i", team]);
execFileSync("bash", [FUEL, need("ROLES_BUILD"), need("ROLES_CHAIN"), team, FUEL_EACH], { env: { ...process.env }, encoding: "utf8" });
const m = (a) => ({ account: a, key: null, level: 3, label: "" });
cli(["push", "-"], JSON.stringify([
    { sender: team, service: "auth-multi", method: "setRecord", data: { account: team, members: [m(name), m(mate)], needed: 1, control: 1, public: false, lifetime: 604800 } },
    { sender: team, service: "accounts", method: "setAuthServ", data: { authService: "auth-multi" } },
]));
cli(["push", "-"], JSON.stringify([{ sender: "prod", service: "auth-multi", method: "refresh", data: { account: team } }]));
console.log("signed up", name, "made", team);
const { page } = p;
let failed = 0;
const say = (ok, words) => (ok || failed++, console.log(ok ? "ok  " : "FAIL", words));
const APP = "profiles";
/** The exports called: [service, plugin, interface, method, params]. `as`: the account the page is told. */
const calls = (as) => [
    ["host", "accounts", "api", "getCurrentUser", []],
    ["host", "accounts", "api", "isLoggedIn", []],
    ["host", "accounts", "activeApp", "getConnectedAccounts", []],
    ["host", "accounts", "admin", "knownAccounts", []],
    ["host", "accounts", "admin", "getConnectedAccounts", [APP]],
    ["host", "accounts", "admin", "getConnectedApps", [as]],
    ["host", "auth", "api", "getActiveQueryToken", [APP, as]],
    ["host", "client", "api", "getSender", []],
    ["host", "client", "api", "getReceiver", []],
    ["host", "client", "api", "getActiveApp", []],
    ["host", "client", "api", "getAppUrl", [APP]],
    ["host", "http", "api", "getWsTicket", [APP, "/"]],
    ["host", "http", "api", "getJson", ["/common/rootdomain"]],
    ["host", "vault", "keys", "status", []],
    ["host", "vault", "keys", "listImported", []],
    ["transact", "plugin", "auth", "getQueryToken", [APP, as]],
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
/** The page of the app, framed by the dock; each call is made by the page's own supervisor, as any page's is. */
const answers = async (as, more = []) => {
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
    // THE CONTROL, as the person: the reader does answer the person, so the check below can fail.
    const own = await answers(name);
    const ownCarry = own.out.filter(([, r]) => carries(r, name)).map(([n]) => n);
    say(own.told === name && ownCarry.includes("host:accounts/api.getCurrentUser"), `CONTROL, AS THE PERSON: the page is told ${own.told}; the person is carried by ${JSON.stringify(ownCarry)}`);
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
    say((await page.evaluate(() => window.__home.role?.path?.length)) === 2, "the role is still in use after the calls");
} catch (e) {
    failed++;
    console.log("FAILED AT", String(e).slice(0, 400));
}
console.log(failed ? `${failed} failed` : "all held");
await browser.close();
