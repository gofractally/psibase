import { boot } from "wasm-transpiled";

import { PackageInfo } from "@/types";

import { queryClient } from "@shared/lib/query-client";

import { type Choices, SIGNUP_ACCOUNT, canBeMade, openingFor, settingForBoot } from "./boot-opening";
import { signupAccountOfBoot, signupAccountRefusal } from "./chain-packages";
import { type BootPlan, type BootSender } from "./boot-run";
import { within } from "./boot-state";
import { producerNameRefusal, refuseNodeServices } from "./chain-packages";
import { chain } from "./chain-endpoints";
import { exportKeyToPEM } from "./keys";
import { queryKeys } from "./query-keys";
import { signupAdmin } from "./signup-admin";

type BootChainParams = {
    packages: PackageInfo[];
    producerName: string;
    blockSigningPubKey: CryptoKey | undefined;
    txSigningPubKeyPem: string | undefined;
    compression: number;
    /** The sign-up choices of Create's summary (src/lib/boot-opening.ts); left out, the amounts the page has always given. */
    choices?: Choices;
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
    choices,
}: BootChainParams): Promise<BootPlan> => {
    // Before anything is set, fetched or built (src/lib/chain-packages.ts).
    refuseNodeServices(packages);
    const taken = producerNameRefusal(packages, producerName);
    if (taken) throw new Error(`${taken} Nothing was sent to the chain.`);
    // THE SIGN-UP ACCOUNT'S NAME, as the node has it set: a name the boot's packages make, or the boot itself,
    // would stop the boot in its own last step (src/lib/chain-packages.ts). Where the node does not say its
    // setting, the boot goes on as before (and gives no opening where it gets no key).
    const signupSetting = await within(ANSWER, "asking how sign-up is set", signupAdmin().config()).then(
        (config) => config.inviter,
        () => undefined,
    );
    if (signupSetting !== undefined) {
        const refusedSignup = signupAccountRefusal(packages, signupAccountOfBoot(signupSetting, canBeMade, SIGNUP_ACCOUNT), producerName);
        if (refusedSignup) throw new Error(`${refusedSignup} Nothing was sent to the chain.`);
    }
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

    // WHAT THE BOOT DOES LAST BY ITSELF (src/lib/boot-opening.ts): the sign-up account the node names, on the key
    // the node signs as it with, and the miner's pot. Where the node gives no key, or the packages make no token,
    // the boot goes on without it and Setup, Sign-up does it by hand.
    const signup = signupAdmin();
    const inviter = await within(
        ANSWER,
        "asking which account signs people up",
        (async () => {
            // (The setting's first value, `signup`, is an account every chain has: a name of this node's own instead.)
            // (And the gift to each new person, as chosen on the summary: the node's own setting, kept before the
            // chain exists, so that the first invitation already gives it.)
            const config = await signup.config();
            const setting = settingForBoot(config, choices?.gift);
            if (setting) await signup.save(setting);
            const info = await signup.inviter();
            return { account: info.account, key: info.key };
        })(),
    ).catch(() => undefined);
    const { opening, why } = openingFor(packages.map((pack) => pack.name), inviter, choices);
    if (!opening) console.warn(`The boot does not open sign-up by itself: ${why}.`);

    try {
        const [boot_transaction, transactions, labels] = boot.bootTransactions(
            producerName,
            packageBuffers,
            blockSigningPubKeyPem,
            txSigningPubKeyPem,
            compression,
            opening,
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
