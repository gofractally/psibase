import { boot } from "wasm-transpiled";

import { PackageInfo } from "@/types";

import { queryClient } from "@shared/lib/query-client";

import { type BootPlan } from "./boot-run";
import { producerNameRefusal, refuseNodeServices } from "./chain-packages";
import { chain } from "./chain-endpoints";
import { exportKeyToPEM } from "./keys";
import { nodeVisitorGate } from "./node-visitor-gate";
import { queryKeys } from "./query-keys";

type BootChainParams = {
    packages: PackageInfo[];
    producerName: string;
    blockSigningPubKey: CryptoKey | undefined;
    txSigningPubKeyPem: string | undefined;
    compression: number;
};

const words = (e: unknown) => (e instanceof Error ? e.message : String(e));

/**
 * Everything before the first push: the producer's name set on the node,
 * the node set so that visitors must sign in, the packages fetched, and the boot's transactions built, ALL OF THEM, once
 * (the first block names the hash of each: src/lib/boot-run.ts). Nothing has
 * been sent to the chain when this fails, and it can be run again; what
 * failed is said in the error.
 */
export const prepareBoot = async ({
    packages,
    producerName,
    blockSigningPubKey,
    txSigningPubKeyPem,
    compression,
}: BootChainParams): Promise<BootPlan> => {
    // Before anything is set, fetched or built (src/lib/chain-packages.ts).
    refuseNodeServices(packages);
    const taken = producerNameRefusal(packages, producerName);
    if (taken) throw new Error(`${taken} Nothing was sent to the chain.`);
    try {
        await chain.extendConfig({
            producer: producerName,
        });
        queryClient.invalidateQueries({ queryKey: queryKeys.config });
    } catch (e) {
        throw new Error(`The producer's name could not be set on the node: ${words(e)}`);
    }

    // A NETWORK MADE HERE ASKS VISITORS TO SIGN IN FROM ITS FIRST BLOCK: the
    // node's gate (src/lib/visitor-gate.ts) is turned on before anything is
    // sent, so that there is no moment in which the new chain answers
    // somebody who is signed in to nothing. The operator turns it off at
    // Sign-up. A node that does not take the setting boots no chain: the
    // chain is not left open without anybody having chosen that.
    try {
        await nodeVisitorGate.set(true);
    } catch (e) {
        throw new Error(`The node could not be set so that visitors must sign in: ${words(e)}`);
    }

    let packageBuffers: Uint8Array[];
    try {
        const fetchedPackages: ArrayBuffer[] = await chain.getPackages(
            packages.map((pack) => pack.file),
        );
        packageBuffers = fetchedPackages.map((buf) => new Uint8Array(buf));
    } catch (e) {
        throw new Error(`The packages could not be fetched from the node: ${words(e)}`);
    }

    let blockSigningPubKeyPem: string | undefined;
    try {
        if (blockSigningPubKey) {
            blockSigningPubKeyPem = await exportKeyToPEM(
                blockSigningPubKey,
                "PUBLIC KEY",
            );
        }
    } catch (e) {
        throw new Error(`The block-signing key could not be read: ${words(e)}`);
    }

    try {
        const [boot_transaction, transactions, labels] = boot.bootTransactions(
            producerName,
            packageBuffers,
            blockSigningPubKeyPem,
            txSigningPubKeyPem,
            compression,
        );
        return {
            boot: boot_transaction,
            transactions: transactions.map(([bytes, completed, started]) => ({ bytes, completed, started })),
            labels,
        };
    } catch (e) {
        throw new Error(`The boot's transactions could not be built: ${words(e)}`);
    }
};

/** The two pushes of a boot (src/lib/boot-run.ts). */
export const bootSender = {
    pushBoot: (bytes: Uint8Array) => chain.pushArrayBufferBoot(bytes.buffer),
    push: (bytes: Uint8Array) => chain.pushArrayBufferTransactionToBlock(bytes.buffer),
};
