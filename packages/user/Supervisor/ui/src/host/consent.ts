// THE ONE CHECK before a client plugin's transaction is signed for a page.
//
// `checkHostTransaction(packed, claims, stores)` is called wherever the
// transaction passes on its way to the key (the host: host.ts; the frame of
// the page that asked: frame.ts; the legacy supervisor before it starts the
// transaction: `Supervisor.hostSubmit`), each time with the PACKED
// TRANSACTION and the same labelled claims. It depends on nothing only the
// supervisor's frame has: its stores are behind `ConsentStores`, so that
// the check, the stores and the consent page can move to the origin that
// holds the key (the vault's) together.
//
// THE RULE. A transaction for a page of app `p` as user `u` is signed iff
//   - every action's SENDER is `u` (read from the bytes), there is at least
//     one action that is not fuel, and the key store has `p` entered as `u`;
//   - the FUEL prefix, if any, is exactly what FUEL below allows; and
//   - EXACTLY ONE of:
//     OWN        `confirm` false, no `under`: every non-fuel action's
//                service is `p`.
//     STANDING   `confirm` false, `under` = s (an app's name, not `p`):
//                every non-fuel action's service is s; s is not on the
//                DENYLIST; the key store has s entered as `u` too (a kept
//                grant needs its app's session); and the host's own record
//                vouch[chain][u][s][p] exists (./vouches.ts: written by the
//                host when s's plugin said, on a call from a page of s,
//                that the user gave p a standing permission).
//     CONFIRMED  `confirm` true: REFUSED. (The consent page is not built.
//                When it is: a one-use grant for exactly these bytes; and
//                it can never approve an action of a DENYLIST service.)
//   The branches are exclusive on the broker's fields: `under` with
//   `confirm` true is refused, not resolved.
//
// FUEL is the one case where another service's action is signed unasked.
// `fuel` leading actions (the broker's count of what it obtained from the
// fuel app's plugin) are accepted only if they conform to the PINNED
// SHAPE, checked from the bytes alone:
//   exactly two actions, in this order, each sent by `u`:
//     1. tokens2 `transfer(token_id, from, to, amount, memo, data,
//        requireAck)` with from = { u, u, kind 0, tag "" } (the user's
//        own balance), to = { vserver, u, kind 2, tag "" } (the user's
//        OWN fuel escrow), 0 < amount <= the capacity of the user's own
//        auto-fill setting on the chain, which must be ON (threshold
//        percent not 0), token_id = the network's billing token,
//        data empty, requireAck false, the memo EXACTLY `FUEL_MEMO` (the
//        text the resource app's plugin writes: no text a page chose);
//     2. vserver `refresh_res()` with no arguments (the one byte 00
//        that packing no arguments gives);
//   and no other action of vserver later in the transaction.
// THE SHAPE IS THE PROTECTION, and the only one. Nothing here compares the
// prefix with a copy "the host obtained": the host that checks (a worker,
// a frame, the key store's side) is handed the prefix inside the same
// request it checks, so such a comparison would compare the prefix with
// itself. That the broker obtained these actions from the fuel app's
// plugin, and not from a plugin on the page's chain, is the BROKER's word
// (`fuel`); the check does not rest on it: whatever is marked as fuel must
// be these two actions with these arguments, whoever made them.
// Why that is safe: both actions move the user's own tokens to the user's
// own fuel and raise the user's own limits, by an amount the user's own
// setting on the chain bounds; nobody else gains, and a user who has not
// turned auto-fill on is never refilled.
//
// DENYLIST (policy, by service): the account-control services. Their
// actions are sent only from their own apps' pages (OWN): never under a
// standing permission, and never by confirmation. (No vouch is recorded
// for one either: host.ts, `vouch`.) WHEN CONFIRMED IS BUILT it must ask
// `denied` of EVERY action's service, not of one name: a confirmed
// transaction may hold actions of several services.
//
// NOTHING IS ADDED AFTER THE CHECK. The check answers the exact list of
// actions it allowed (`checked.actions`); whoever signs compares the
// transaction it is about to send with that list (`sameActions`), action
// for action and byte for byte.
import { failure } from "./failure";
import { NO_ARGUMENTS, type PackedAction, accountNumber, actionsOf, methodNumber, packTransaction, transferOf } from "./transaction";

/** What the caller knows of the transaction beside its bytes. Each is somebody's word; whose is said. */
export type Claims = {
    /** The network (its chain id, hex). */
    chain: string;
    /** Who signs: who the host that asks is running as. */
    user: string;
    /** The page's app `p`: from the ORIGIN the browser recorded for the page that asked, never from a message. */
    page: string;
    /** The plugin that submitted (the broker's word). Not decided on; kept for the consent page. */
    opener: string;
    /** The broker's `under`: the service whose plugin vouched with a standing permission. */
    under: string | undefined;
    /** The broker's `fuel`: how many leading actions it obtained from the fuel app's plugin. */
    fuel: number;
    /** The broker's `confirm`: the user is to be asked. */
    confirm: boolean;
};

/** The user's own auto-fill setting on the chain (the resource service's `userResources` and `getBillingConfig`). */
export type AutoFill = { /** The billing token. */ token: number; /** In its smallest unit: an integer, never a decimal's text. */ capacity: bigint; thresholdPercent: number };
/** The setting as read now, or the sentence that says why there is none (the network was not reached; it does not bill; ...). */
export type AutoFillRead = { ok: true; setting: AutoFill } | { ok: false; why: string };

export type ConsentStores = {
    /** Who the key store has `app` entered as, read now; undefined: nobody, or it cannot be read. */
    enteredAs(app: string): Promise<string | undefined>;
    /** Whether the host's record vouch[chain][user][service][app] exists. */
    vouched(chain: string, user: string, service: string, app: string): Promise<boolean>;
    /** The user's auto-fill setting, read from the node now (`readAutoFill`), or why there is none. Asked only when there is a fuel prefix. */
    autoFill(user: string): Promise<AutoFillRead>;
};

export type Checked = {
    branch: "own" | "standing";
    /** Exactly what may be signed, in order. */
    actions: PackedAction[];
};
export type CheckResult = { ok: true; checked: Checked } | { ok: false; why: string };

/** The fuel app and the wallet: the only services a fuel prefix has actions of. */
export const FUEL_APP = "vserver";
export const WALLET_APP = "tokens2";
/** The pinned list: (service, method), in the order they lead a transaction. */
export const FUEL_SHAPE = [
    { service: WALLET_APP, method: "transfer" },
    { service: FUEL_APP, method: "refresh_res" },
] as const;
/** tokens2's escrow type for fuel (packages/user/Tokens2/service/src/lib.rs, `Address::kind`). */
const KIND_FUEL = 2;
/**
 * The memo of a refill's transfer, exactly: what the resource app's client
 * plugin writes, its ONE constant `REFILL_MEMO`
 * (packages/system/VirtualServer/client-plugin/src/lib.rs, used by its
 * `top_up`; it points back here, and consent.test.ts reads that line and
 * requires the two to be the same text). So the one text in a fuel prefix
 * is nothing a page or another plugin could have chosen, and a rewording
 * of the plugin's memo fails a test before it refuses every refill.
 */
export const FUEL_MEMO = "Refilling resource buffer";

/**
 * The account-control services: see DENYLIST above. `auth-` is matched at the
 * name's beginning, so an account anybody creates as `auth-foo` is denied
 * STANDING too: the safe side (its own pages still send its own actions).
 */
const DENIED = new Set(["accounts", "setcode", "staged-tx", "packages", "transact"]);
export const denied = (service: string) => service.startsWith("auth-") || DENIED.has(service);

/** A psibase account's name in the form an app has (host.ts `validApp`, the broker's `valid_app`). */
const APP = /^[a-z][a-z0-9]*(?:-[a-z0-9]+)*$/;
const isApp = (name: unknown): name is string => typeof name === "string" && name.length <= 10 && APP.test(name) && !name.startsWith("x-");

const same = (a: Uint8Array, b: Uint8Array) => a.length === b.length && a.every((x, i) => x === b[i]);
const no = (why: string): CheckResult => ({ ok: false, why });

const number = (name: string) => accountNumber(name);

/** The pinned shape of a fuel prefix, from the bytes alone; a sentence if it does not conform. */
const fuelShape = (prefix: PackedAction[], user: bigint, read: AutoFillRead): string | undefined => {
    if (prefix.length !== FUEL_SHAPE.length) return `a fuel prefix is exactly ${FUEL_SHAPE.length} actions`;
    for (let i = 0; i < FUEL_SHAPE.length; ++i)
        if (prefix[i].service !== number(FUEL_SHAPE[i].service) || prefix[i].method !== methodNumber(FUEL_SHAPE[i].method))
            return `fuel action ${i + 1} is not ${FUEL_SHAPE[i].service}.${FUEL_SHAPE[i].method}`;
    if (!read.ok) return read.why;
    const bound = read.setting;
    if (!(bound.thresholdPercent > 0)) return "the user has not turned auto-fill on";
    const transfer = transferOf(prefix[0].data);
    if (!transfer) return "the fuel transfer's arguments are not a transfer's";
    const { from, to } = transfer;
    if (from.trustee !== user || from.beneficiary !== user || from.kind !== 0 || from.tag !== "") return "the fuel transfer is not from the user's own balance";
    if (to.trustee !== number(FUEL_APP) || to.beneficiary !== user || to.kind !== KIND_FUEL || to.tag !== "") return "the fuel transfer is not to the user's own fuel";
    if (transfer.token !== bound.token) return "the fuel transfer is not of the billing token";
    if (transfer.amount <= 0n || transfer.amount > bound.capacity) return "the fuel transfer is more than the user's auto-fill setting allows";
    if (transfer.data.length !== 0 || transfer.requireAck) return "the fuel transfer carries what a refill does not";
    if (transfer.memo !== FUEL_MEMO) return "the fuel transfer's memo is not a refill's";
    if (!same(prefix[1].data, NO_ARGUMENTS)) return "refresh_res has no arguments";
    return undefined;
};

/**
 * Whether `packed` (a packed `Transaction`) may be signed for the page
 * the claims name. See the rule at the top of this file. Anything
 * unexpected is a refusal; it never throws.
 */
export const checkHostTransaction = async (packed: Uint8Array, claims: Claims, stores: ConsentStores): Promise<CheckResult> => {
    try {
        const { user, page, under, fuel, confirm } = claims;
        const sender = user ? accountNumber(user) : undefined;
        if (sender === undefined) return no("nobody is signed in");
        if (!isApp(page)) return no("the page that asked is not an app's");
        if (typeof confirm !== "boolean") return no("whether the user is asked is not said");
        if (under !== undefined && !isApp(under)) return no("what vouches is not an app");

        let actions: PackedAction[];
        try {
            actions = actionsOf(packed);
        } catch (e) {
            return no(`the transaction cannot be read: ${(e as Error).message}`);
        }
        if (actions.length === 0) return no("a transaction with no action");
        if (actions.some((a) => a.sender !== sender)) return no(`an action sent by another account is not signed as ${user}`);

        // FUEL: for what the actions ARE.
        if (!Number.isInteger(fuel) || fuel < 0 || fuel >= actions.length) return no("the fuel prefix is not a prefix of this transaction");
        const prefix = actions.slice(0, fuel);
        const rest = actions.slice(fuel);
        if (fuel > 0) {
            const wrong = fuelShape(prefix, sender, await stores.autoFill(user));
            if (wrong) return no(`fuel: ${wrong}`);
            if (rest.some((a) => a.service === number(FUEL_APP))) return no(`fuel: an action of ${FUEL_APP} follows the fuel prefix`);
        }

        // The branches, exclusive on the broker's fields.
        if (confirm && under !== undefined) return no("a transaction is under a standing permission or to be confirmed, not both");
        if (confirm) return no("declined: this needs your confirmation, which this client cannot ask for yet");
        if ((await stores.enteredAs(page)) !== user) return no(`not-signed-in: ${page} is not entered as ${user} in this browser`);

        if (under === undefined) {
            if (rest.some((a) => a.service !== number(page))) return no(`an action of another service is not signed for a page of ${page} unasked`);
            return { ok: true, checked: { branch: "own", actions } };
        }

        if (under === page) return no("a standing permission is another app's");
        if (rest.some((a) => a.service !== number(under))) return no(`an action of another service is not signed under a standing permission of ${under}`);
        if (denied(under)) return no(`an action of ${under} is never signed under a standing permission`);
        if ((await stores.enteredAs(under)) !== user) return no(`not-signed-in: ${under}, which keeps the permission, is not entered as ${user} in this browser`);
        if (!(await stores.vouched(claims.chain, user, under, page)))
            return no(`${under} holds no standing permission the host saw ${user} give ${page}`);
        return { ok: true, checked: { branch: "standing", actions } };
    } catch (e) {
        return no(`unexpected: ${(e as Error)?.message ?? e}`);
    }
};

/**
 * Whether the packed `Transaction` about to be sent has EXACTLY the
 * checked actions: as many, in order, each with the same sender, service,
 * method and bytes. Synchronous: it is called where the bytes leave.
 *
 * OUTSIDE THE COMPARISON: the tapos, and the pushed `SignedTransaction`'s
 * CLAIMS and PROOFS. Today only the key store adds those (the claim of the
 * user's key and its signature); nothing a plugin says reaches them. The
 * coming evidence work (claims or proofs that carry more than the user's
 * signature) MUST extend this comparison to them, or say for each why it
 * may differ from what was checked.
 */
export const sameActions = (packed: Uint8Array, checked: Checked): boolean => {
    let actions: PackedAction[];
    try {
        actions = actionsOf(packed);
    } catch {
        return false;
    }
    return (
        actions.length === checked.actions.length &&
        actions.every((a, i) => {
            const c = checked.actions[i];
            return a.sender === c.sender && a.service === c.service && a.method === c.method && same(a.data, c.data);
        })
    );
};

/**
 * The setting, in ONE query of the resource service: the capacity as a whole
 * number of the billing token's smallest unit, in decimal digits
 * (`bufferCapacityUnits`, gofractally/psibase#2365).
 */
export const AUTO_FILL_QUERY = (user: string) =>
    `query { getBillingConfig { enabled token } userResources(account: "${user}") { bufferCapacityUnits autoFillThresholdPercent } }`;
/** For a node whose resource service has no such field yet: the capacity as a DECIMAL'S TEXT, and (below) the token's precision to scale it by. */
export const AUTO_FILL_QUERY_BEFORE_UNITS = (user: string) =>
    `query { getBillingConfig { enabled token } userResources(account: "${user}") { bufferCapacity autoFillThresholdPercent } }`;
/** The billing token's precision, from the wallet's service (public). */
export const PRECISION_QUERY = (token: number) => `query { token(tokenId: ${token}) { id precision } }`;

const U64_MOST = 2n ** 64n - 1n;
/**
 * An amount in the token's smallest unit from the service's decimal text,
 * EXACTLY: the text must be digits, then (if the precision is not 0) a
 * point and as many digits as the token's precision, no more, no fewer,
 * nothing else; then the integer is the digits without the point.
 * undefined on any mismatch: an amount is never guessed from how a number
 * happens to be printed.
 */
export const unitsOf = (written: unknown, precision: unknown): bigint | undefined => {
    if (typeof written !== "string" || typeof precision !== "number" || !Number.isInteger(precision) || precision < 0 || precision > 18) return undefined;
    const m = /^(0|[1-9][0-9]*)(?:\.([0-9]+))?$/.exec(written);
    if (!m || (m[2]?.length ?? 0) !== precision) return undefined;
    const units = BigInt(m[1] + (m[2] ?? ""));
    return units <= U64_MOST ? units : undefined;
};

/** An amount in the smallest unit from a string that is ALL DIGITS; anything else is undefined. */
export const wholeUnits = (written: unknown): bigint | undefined => {
    if (typeof written !== "string" || !/^(0|[1-9][0-9]*)$/.test(written) || written.length > 20) return undefined;
    const units = BigInt(written);
    return units <= U64_MOST ? units : undefined;
};

const COULD_NOT_ASK = "the network could not be asked for the user's auto-fill setting";
/**
 * The user's auto-fill setting, read from the node now. `ask` posts one
 * GraphQL query to a service with the user's token and answers the body's
 * text (rejecting, or answering undefined, when the node did not answer).
 *
 * The capacity bounds an amount of money, so it is an INTEGER of the
 * token's smallest unit, read from a field that IS one:
 * `userResources.bufferCapacityUnits`, a string that must be all digits.
 * One query; no decimal text is read.
 *
 * A NODE WHOSE RESOURCE SERVICE LACKS THAT FIELD (it refuses the query,
 * naming the field): then, and only then, the capacity is read as the
 * service's decimal text with the billing token's precision read
 * explicitly from the wallet's service, and scaled exactly (`unitsOf`):
 * text whose digits after the point are not exactly the precision is
 * REFUSED. Three queries instead of one. If that fails too, a transaction
 * with a refill is refused with the reason (one with no refill is not
 * affected: the setting is only read when there is a fuel prefix).
 *
 * A failure says what failed: a network that could not be asked is not a
 * user who turned auto-fill off.
 */
export const readAutoFill = async (user: string, ask: (service: string, query: string) => Promise<string | undefined>): Promise<AutoFillRead> => {
    const no = (why: string): AutoFillRead => ({ ok: false, why });
    /** The answer as read, whole (with its `errors`, if it has them); undefined: no answer. */
    const answer = async (service: string, query: string): Promise<Record<string, any> | undefined> => {
        try {
            const text = await ask(service, query);
            const read = text === undefined ? undefined : JSON.parse(text);
            return read && typeof read === "object" ? read : undefined;
        } catch {
            return undefined;
        }
    };
    const data = (read: Record<string, any> | undefined) => (read && !read.errors && read.data && typeof read.data === "object" ? (read.data as Record<string, any>) : undefined);
    if (accountNumber(user) === undefined) return no(COULD_NOT_ASK);

    let first = await answer(FUEL_APP, AUTO_FILL_QUERY(user));
    // Only a refusal that names the field is "this node does not have it".
    const lacksUnits = Array.isArray(first?.errors) && first.errors.some((e: any) => typeof e?.message === "string" && e.message.includes("bufferCapacityUnits"));
    if (lacksUnits) first = await answer(FUEL_APP, AUTO_FILL_QUERY_BEFORE_UNITS(user));
    const resources = data(first);
    if (!resources) return no(COULD_NOT_ASK);
    const config = resources.getBillingConfig;
    if (!config || config.enabled !== true) return no("the network does not bill: there is no fuel to refill");
    const row = resources.userResources;
    if (!Number.isInteger(config.token) || config.token <= 0 || !row) return no(COULD_NOT_ASK);
    const threshold = row.autoFillThresholdPercent;
    if (!Number.isInteger(threshold) || threshold < 0 || threshold > 100) return no(COULD_NOT_ASK);

    let capacity: bigint | undefined;
    if (!lacksUnits) {
        capacity = wholeUnits(row.bufferCapacityUnits);
        if (capacity === undefined) return no("the user's fuel capacity is not a whole number of the billing token's smallest unit: it is not guessed");
    } else {
        const token = data(await answer(WALLET_APP, PRECISION_QUERY(config.token)))?.token;
        if (!token || token.id !== config.token) return no(COULD_NOT_ASK);
        capacity = unitsOf(row.bufferCapacity, token.precision);
        if (capacity === undefined) return no("the user's fuel capacity is not written with the billing token's precision: it is not guessed");
    }
    return { ok: true, setting: { token: config.token, capacity, thresholdPercent: threshold } };
};

/**
 * THE CHECK for a transaction the host is about to hand on, as every place
 * that hands it on makes it: its actions packed as the transaction they
 * will be (the signer adds the tapos and the claims, which the check does
 * not read), with the claims the broker and the page's origin give. Rejects
 * with why it is not signed.
 */
export type HostTransaction = {
    actions: { service: string; method: string; data: Uint8Array }[];
    /** The broker's words: see `Claims`. */
    confirm: boolean;
    under: string | undefined;
    fuel: number;
    /** The plugin that submitted. */
    opener: string;
};
export const checkSubmit = async (request: HostTransaction, page: string, user: string, chain: string, stores: ConsentStores) => {
    let packed: Uint8Array;
    try {
        packed = packTransaction(request.actions.map((a) => ({ sender: user, ...a })));
    } catch (e) {
        throw new Error(failure("host", `the transaction cannot be packed: ${(e as Error).message}`));
    }
    const result = await checkHostTransaction(
        packed,
        {
            chain,
            user,
            page,
            opener: request.opener,
            under: request.under,
            fuel: request.fuel,
            confirm: request.confirm,
        },
        stores,
    );
    if (!result.ok) throw new Error(/^[a-z-]+: /.test(result.why) ? result.why : failure("host", result.why));
    return result.checked;
};

