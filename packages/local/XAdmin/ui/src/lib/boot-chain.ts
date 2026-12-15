import { boot } from "wasm-transpiled";

import { PackageInfo } from "@/types";

import { queryClient } from "@shared/lib/query-client";

import { type BootPlan, type BootSender } from "./boot-run";
import { within } from "./boot-state";
import { producerNameRefusal, refuseNodeServices } from "./chain-packages";
import { chain } from "./chain-endpoints";
import { exportKeyToPEM } from "./keys";
import { queryKeys } from "./query-keys";

type BootChainParams = {
    packages: PackageInfo[];
    producerName: string;
    blockSigningPubKey: CryptoKey | undefined;
    txSigningPubKeyPem: string | undefined;
    compression: number;
};

const words = (e: unknown) => (e instanceof Error ? e.message : String(e));

// NOTHING BEFORE THE FIRST PUSH IS WAITED FOR WITHOUT A BOUND: a request the
// node does not answer fails with what was waited for, and the screen then
// has "Try again" (nothing has been sent to the chain).
/** A request the node answers at once. */
export const ANSWER = 30_000;
/** The packages, sent to the page: megabytes, over what may be a slow connection. */
const PACKAGES = 10 * 60_000;

/**
 * Everything before the first push: the producer's name set on the node,
 * the packages fetched, and the boot's transactions built, ALL OF THEM, once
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
        await within(
            ANSWER,
            "setting the producer's name",
            chain.extendConfig({
                producer: producerName,
            }),
        );
        queryClient.invalidateQueries({ queryKey: queryKeys.config });
    } catch (e) {
        throw new Error(`The producer's name could not be set on the node: ${words(e)}`);
    }

    let packageBuffers: Uint8Array[];
    try {
        const fetchedPackages: ArrayBuffer[] = await within(
            PACKAGES,
            "sending the packages to this page",
            chain.getPackages(packages.map((pack) => pack.file)),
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

/** The two pushes of a boot, and the question that settles one whose answer does not come (src/lib/boot-run.ts). */
export const bootSender: BootSender = {
    pushBoot: (bytes: Uint8Array) => chain.pushArrayBufferBoot(bytes.buffer),
    push: (bytes: Uint8Array) => chain.pushArrayBufferTransactionToBlock(bytes.buffer),
    state: () => within(ANSWER, "where the boot stands", chain.bootState()),
};
