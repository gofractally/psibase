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

/** A count as a person reads it: 26673412 is "26,673,412". */
export const countText = (count: bigint | number): string => count.toLocaleString("en-US");

/** A time the plugin says (seconds since 1970), by the device's clock and words; `format`: another's (a test's). */
export const timeText = (seconds: bigint, format: Intl.DateTimeFormat = DEVICE): string => format.format(new Date(Number(seconds) * 1000));
const DEVICE = new Intl.DateTimeFormat(undefined, { dateStyle: "medium", timeStyle: "medium" });
