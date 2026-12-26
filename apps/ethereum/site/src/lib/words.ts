// THE PAGE'S OWN WORDS for what the plugin says in numbers: a withdrawal's
// and a batch's state, a share, a count. One place, so that a screen and
// its sheet say the same. (Why something was refused is never worded here:
// that is the plugin's.)

/** The bridge's token, by its name. */
export const TOKEN = "eth";
/** The bridge's account: the app this page is of. */
export const APP = "eth";

/** A withdrawal's `status` (../../../client-plugin/api/src/lib.rs, `status`). */
export const QUEUED = 0;
export const IN_BATCH = 1;
export const PAID = 2;
export const CANCELLED = 3;
/** A batch's `status`: 1, the vault's execution of it is proven. */
export const SETTLED = 1;

/** How many of the signers' signatures are gathered: the bits set in a batch's `gathered`. */
export const signedCount = (gathered: number): number => {
    let count = 0;
    for (let bits = gathered; bits > 0; bits >>= 1) count += bits & 1;
    return count;
};

/** "signed 2 of 3". */
export const signedText = (gathered: number, signers: number): string => `signed ${signedCount(gathered)} of ${signers}`;

/** A deposit the bridge says is the account's: it is credited. */
export const DEPOSIT_STATE = "credited";

/**
 * A withdrawal's state in a few words. `batches`: the batches as the bridge
 * says them (one that is not among them is named without its signatures);
 * `signers`: how many signers the vault has.
 */
export const withdrawalState = (
    withdrawal: { status: number; batch: bigint | null },
    batches: readonly { nonce: bigint; gathered: number }[],
    signers: number,
): string => {
    switch (withdrawal.status) {
        case QUEUED:
            return "waiting for a batch";
        case IN_BATCH: {
            const row = batches.find((batch) => batch.nonce === withdrawal.batch);
            return row ? `in batch ${withdrawal.batch}, ${signedText(row.gathered, signers)}` : `in batch ${withdrawal.batch}`;
        }
        case PAID:
            return "paid";
        case CANCELLED:
            return "cancelled";
        default:
            return `state ${withdrawal.status}`;
    }
};

/** A share in hundredths of a percent, as a percentage: 10 is "0.1%", 5000 is "50%". */
export const percentText = (hundredths: number): string => {
    const fraction = (hundredths % 100).toString().padStart(2, "0").replace(/0+$/, "");
    const whole = Math.floor(hundredths / 100);
    return `${fraction ? `${whole}.${fraction}` : whole}%`;
};

/** What moving in costs, as the bridge's terms say it: the share kept, and the part of it that is the prover's. */
export const feeText = (feeBps: number, publisherBps: number): string => `${percentText(feeBps)} of the amount; ${percentText(publisherBps)} of that goes to whoever publishes the proof`;

/**
 * Another fee the bridge has announced, for the Move in sheet: said only
 * where the share kept will differ. A deposit is charged the fee of the
 * moment it is brought over, which is some time after it is sent.
 */
export const feeAhead = (bridge: { feeBps: number; nextFeeBps: number; nextFeeAt: bigint }, format?: Intl.DateTimeFormat): string =>
    bridge.nextFeeAt > 0n && bridge.nextFeeBps !== bridge.feeBps ? `From ${timeText(bridge.nextFeeAt, format)} the bridge keeps ${percentText(bridge.nextFeeBps)} of what is brought over from then on.` : "";

/** A count as a person reads it: 26673412 is "26,673,412". */
export const countText = (count: bigint | number): string => count.toLocaleString("en-US");

/** The vault's state as the wallet says it (../../../client-plugin/api/src/lib.rs, `vault`). */
export const VAULT_NONE = 0;
export const VAULT_LOCKED = 1;
export const VAULT_READY = 2;
export const VAULT_UNAVAILABLE = 3;
export const VAULT_NOT_ASKED = 4;

/** A send's `state` (`send_state`). */
export const SEND_SENT = 0;
export const SEND_IN_BLOCK = 1;

/** A send's state in a few words: "sent", "in block 77", "failed in block 78". */
export const sendState = (send: { state: number; block: bigint }): string =>
    send.state === SEND_SENT ? "sent" : send.state === SEND_IN_BLOCK ? `in block ${send.block}` : `failed in block ${send.block}`;

/** How far a deposit the person brings over themselves has come (`move_state`). */
export const MOVE_SENT = 0;
export const MOVE_IN_BLOCK = 1;
export const MOVE_FINAL = 2;
export const MOVE_READY = 3;
export const MOVE_CREDITED = 4;
export const MOVE_NOTHING = 5;

/** Whether such a deposit is over: credited, or nothing to bring over. */
export const moveOver = (state: number): boolean => state === MOVE_CREDITED || state === MOVE_NOTHING;

/** Its state in a few words (what there is to do, and when to come back, is the plugin's sentence: `said`). */
export const moveState = (move: { state: number; block: bigint; bringing: boolean }): string => {
    if (move.bringing) return "bringing it over…";
    switch (move.state) {
        case MOVE_SENT:
            return "sent";
        case MOVE_IN_BLOCK:
            return `in block ${move.block}`;
        case MOVE_FINAL:
            return "final on Ethereum";
        case MOVE_READY:
            return "proof ready";
        case MOVE_CREDITED:
            return "credited";
        case MOVE_NOTHING:
            return "nothing to bring over";
        default:
            return `state ${move.state}`;
    }
};

/** An Ethereum network, by the name people know it by; one this page has no name for, by its number. */
export const networkText = (chainId: bigint): string => (chainId === 1n ? "Ethereum Mainnet" : chainId === 11155111n ? "Sepolia" : `Ethereum chain ${chainId}`);

/** The wallet's own phrase in the vault, and the kind of name a phrase brought in has. */
export const OWN_WALLET = "ethereum";
/** A wallet of the vault's, as a person reads it: the app's own, or the n-th brought in. */
export const walletText = (name: string): string => (name === OWN_WALLET ? "This vault's wallet" : name.startsWith("imported/") ? `Brought in, ${name.slice("imported/".length)}` : name);

/**
 * What there is to say of a node where the plugin has no sentence of its
 * own (why one is not allowed, or not answering, is the plugin's: `said`):
 * it answered, and when; or nobody has asked it since the plugin started.
 */
export const nodeQuiet = (node: { answering: boolean | null; answered: bigint }, format?: Intl.DateTimeFormat): string =>
    node.answering ? `Answering. Last answered ${momentText(node.answered, format)}.` : "Not asked yet.";

/** What a contract says of itself, as DATA: in quotes. Nothing said: said so. */
export const quoted = (said: string): string => (said ? `“${said}”` : "nothing");

/** A time the plugin says in milliseconds since 1970 (when the wallet was read, when something was sent). */
export const momentText = (milliseconds: bigint, format: Intl.DateTimeFormat = DEVICE): string => format.format(new Date(Number(milliseconds)));

/** A time the plugin says (seconds since 1970), by the device's clock and words; `format`: another's (a test's). */
export const timeText = (seconds: bigint, format: Intl.DateTimeFormat = DEVICE): string => format.format(new Date(Number(seconds) * 1000));
const DEVICE = new Intl.DateTimeFormat(undefined, { dateStyle: "medium", timeStyle: "medium" });
