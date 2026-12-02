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
// `fuel` leading actions are accepted only if BOTH hold:
//   (1) they are BYTE-EQUAL (sender, service, method, arguments) to what
//       the host itself obtained from the fuel app's plugin
//       (`claims.fuelObtained`): the broker opened a transaction of its
//       own and asked that plugin itself (`top_up`, from the host, origin
//       the fuel app): no plugin on the asking page's chain can add to it;
//   (2) they conform to the PINNED SHAPE, checkable from the bytes alone:
//       exactly two actions, in this order, each sent by `u`:
//         1. tokens2 `transfer(token_id, from, to, amount, memo, data,
//            requireAck)` with from = { u, u, kind 0, tag "" } (the user's
//            own balance), to = { vserver, u, kind 2, tag "" } (the user's
//            OWN fuel escrow), 0 < amount <= the capacity of the user's own
//            auto-fill setting on the chain, which must be ON (threshold
//            percent not 0), token_id = the network's billing token,
//            data empty, requireAck false, the memo at most 80 bytes;
//         2. vserver `refresh_res()` with no arguments (the one byte 00
//            that packing no arguments gives);
//       and no other action of vserver later in the transaction.
// Why that is safe: both actions move the user's own tokens to the user's
// own fuel and raise the user's own limits, by an amount the user's own
// setting on the chain bounds; nobody else gains, and a user who has not
// turned auto-fill on is never refilled.
//
// DENYLIST (policy, by service): the account-control services. Their
// actions are sent only from their own apps' pages (OWN): never under a
// standing permission, and never by confirmation.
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
    /** The fuel actions as the host obtained them from the fuel app's plugin, in order. */
    fuelObtained: { service: string; method: string; data: Uint8Array }[];
};

/** The user's own auto-fill setting on the chain (the resource service's `userResources` and `getBillingConfig`). */
export type AutoFill = { /** The billing token. */ token: number; /** In its smallest unit. */ capacity: bigint; thresholdPercent: number };

export type ConsentStores = {
    /** Who the key store has `app` entered as, read now; undefined: nobody, or it cannot be read. */
    enteredAs(app: string): Promise<string | undefined>;
    /** Whether the host's record vouch[chain][user][service][app] exists. */
    vouched(chain: string, user: string, service: string, app: string): Promise<boolean>;
    /** The user's auto-fill setting, read from the node now; undefined: billing is off, or it cannot be read. Asked only when there is a fuel prefix. */
    autoFill(user: string): Promise<AutoFill | undefined>;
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
const MEMO_MOST_BYTES = 80;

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
const fuelShape = (prefix: PackedAction[], user: bigint, bound: AutoFill | undefined): string | undefined => {
    if (prefix.length !== FUEL_SHAPE.length) return `a fuel prefix is exactly ${FUEL_SHAPE.length} actions`;
    for (let i = 0; i < FUEL_SHAPE.length; ++i)
        if (prefix[i].service !== number(FUEL_SHAPE[i].service) || prefix[i].method !== methodNumber(FUEL_SHAPE[i].method))
            return `fuel action ${i + 1} is not ${FUEL_SHAPE[i].service}.${FUEL_SHAPE[i].method}`;
    if (!bound) return "the user's auto-fill setting could not be read, or the network does not bill";
    if (!(bound.thresholdPercent > 0)) return "the user has not turned auto-fill on";
    const transfer = transferOf(prefix[0].data);
    if (!transfer) return "the fuel transfer's arguments are not a transfer's";
    const { from, to } = transfer;
    if (from.trustee !== user || from.beneficiary !== user || from.kind !== 0 || from.tag !== "") return "the fuel transfer is not from the user's own balance";
    if (to.trustee !== number(FUEL_APP) || to.beneficiary !== user || to.kind !== KIND_FUEL || to.tag !== "") return "the fuel transfer is not to the user's own fuel";
    if (transfer.token !== bound.token) return "the fuel transfer is not of the billing token";
    if (transfer.amount <= 0n || transfer.amount > bound.capacity) return "the fuel transfer is more than the user's auto-fill setting allows";
    if (transfer.data.length !== 0 || transfer.requireAck) return "the fuel transfer carries what a refill does not";
    if (new TextEncoder().encode(transfer.memo).length > MEMO_MOST_BYTES) return "the fuel transfer's memo is too long";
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
        if (claims.fuelObtained.length !== fuel) return no("the fuel prefix is not what the host obtained from the fuel app's plugin");
        const prefix = actions.slice(0, fuel);
        const rest = actions.slice(fuel);
        for (let i = 0; i < fuel; ++i) {
            const got = claims.fuelObtained[i];
            if (prefix[i].service !== number(got.service) || prefix[i].method !== methodNumber(got.method) || !same(prefix[i].data, got.data))
                return no("the fuel prefix is not what the host obtained from the fuel app's plugin");
        }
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

/** The claims' fuel actions out of a transaction's list, as the host obtained them: its first `fuel`. */
export const fuelOf = <A extends { service: string; method: string; data: Uint8Array }>(actions: A[], fuel: number): A[] =>
    Number.isInteger(fuel) && fuel > 0 ? actions.slice(0, fuel) : [];

/** The auto-fill setting from the resource service's answers to the two queries below (GraphQL JSON). */
export const AUTO_FILL_QUERY = (user: string) =>
    `query { getBillingConfig { enabled token } userResources(account: "${user}") { bufferCapacity autoFillThresholdPercent } }`;
export const autoFillOf = (answer: string): AutoFill | undefined => {
    try {
        const data = JSON.parse(answer)?.data;
        const config = data?.getBillingConfig;
        const row = data?.userResources;
        if (config?.enabled !== true || typeof config.token !== "number" || !row) return undefined;
        // An amount as the service writes it ("12.3456"): its digits are the smallest unit.
        const written = typeof row.bufferCapacity === "string" ? row.bufferCapacity : String(row.bufferCapacity?.value ?? row.bufferCapacity);
        if (!/^[0-9]+(\.[0-9]+)?$/.test(written)) return undefined;
        const threshold = Number(row.autoFillThresholdPercent);
        if (!Number.isInteger(threshold) || threshold < 0 || threshold > 100) return undefined;
        return { token: config.token, capacity: BigInt(written.replace(".", "")), thresholdPercent: threshold };
    } catch {
        return undefined;
    }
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
            fuelObtained: fuelOf(request.actions, request.fuel),
        },
        stores,
    );
    if (!result.ok) throw new Error(/^[a-z-]+: /.test(result.why) ? result.why : failure("host", result.why));
    return result.checked;
};

