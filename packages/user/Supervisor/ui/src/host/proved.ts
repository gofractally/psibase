import { readSignedTransaction, readTransaction } from "../../../../CommonApi/common/packages/common-lib/src/transaction-bytes";
import { requireInBlock } from "../sign-in/push-reply";
import { pushPreparedBytes } from "../sign-in/context";

/** The authenticated dock supplies the log attribution. This call never asks Vault to sign. */
export async function submitProved(node: string, app: string, signed: unknown, person?: string) {
    if (!(signed instanceof Uint8Array) || !(signed.buffer instanceof ArrayBuffer) ||
        !signed.length || signed.byteLength !== signed.buffer.byteLength || signed.length > 16384)
        throw Error("Invalid signed transaction");
    const { transaction, proofs } = readSignedTransaction(signed);
    const tx = readTransaction(transaction);
    if (!tx.actions.length || !proofs.length || proofs.length !== tx.claims.length || proofs.some((p) => !p.length))
        throw Error("Expected complete proofs");
    const response = await pushPreparedBytes(node, new Uint8Array(signed.buffer), app, person);
    const { status } = response;
    // Use the same refusal reader as a sign-in send. A 200 can be a failed trial.
    try {
        await requireInBlock(response);
        return { status, applied: true };
    } catch (e) {
        if (e instanceof DOMException && (e.name === "AbortError" || e.name === "TimeoutError")) throw e;
        return { status, applied: false, error: (e instanceof Error ? e.message : "The node refused the transaction.").slice(0, 1024) };
    }
}
