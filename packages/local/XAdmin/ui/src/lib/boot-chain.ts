import { PackageInfo } from "@/types";

import { queryClient } from "@shared/lib/query-client";

import { type Choices, SIGNUP_ACCOUNT, canBeMade, openingFor, settingForBoot } from "./boot-opening";
import { signupAccountOfBoot, signupAccountRefusal } from "./chain-packages";
import { type BootPlan, type BootSender } from "./boot-run";
import { type PrepProgress } from "./boot-setup";
import { type BuildReply, type BuildRequest } from "./boot-worker";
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
    /** Told as the preparation goes: each package read, and then each package prepared as the transactions are built (src/lib/boot-setup.ts). */
    onProgress?: (progress: PrepProgress) => void;
};

/**
 * The boot's transactions, built by the page's wasm IN A WORKER (src/lib/boot-worker.ts: one call that returns only
 * when it is done; on the page's own thread the screen would stand still for as long as it runs). `onPrepared`: how
 * many of the packages are prepared, as the worker says it while it builds.
 */
const buildInWorker = (request: BuildRequest, onPrepared: (done: number, of: number) => void): Promise<Extract<BuildReply, { ok: true }>> => {
    // (Bounded as every wait before the first push is: a worker that never says it is ready, or never answers. A
    // worker that is given up on is stopped.)
    let stop = () => undefined as void;
    return within(BUILDING, "building the boot's transactions", buildNow(request, onPrepared, (end) => (stop = end))).finally(() => stop());
};
const buildNow = (request: BuildRequest, onPrepared: (done: number, of: number) => void, started: (end: () => void) => void): Promise<Extract<BuildReply, { ok: true }>> =>
    new Promise((resolve, reject) => {
        const worker = new Worker(new URL("./boot-worker.ts", import.meta.url), { type: "module" });
        const end = () => worker.terminate();
        started(end);
        worker.onmessage = (event: MessageEvent<BuildReply>) => {
            // (The worker has loaded the wasm and listens: now the request. The packages are handed over, not copied.)
            if ("ready" in event.data) return void worker.postMessage(request, request.packages.map((bytes) => bytes.buffer as ArrayBuffer));
            if ("prepared" in event.data) return onPrepared(event.data.prepared, event.data.of);
            end();
            if (event.data.ok) resolve(event.data);
            else reject(new Error(event.data.words));
        };
        worker.onerror = (event) => {
            end();
            reject(new Error(event.message || "the part of this page that builds them could not be started"));
        };
        worker.onmessageerror = () => {
            end();
            reject(new Error("what was built could not be handed to the page"));
        };
    });

const words = (e: unknown) => (e instanceof Error ? e.message : String(e));

// NOTHING BEFORE THE FIRST PUSH IS WAITED FOR WITHOUT A BOUND: a request the
// node does not answer fails with what was waited for, and the screen then
// has "Try again" (nothing has been sent to the chain).
/** A request the node answers at once. */
export const ANSWER = 30_000;
/** The packages, sent to the page: megabytes, over what may be a slow connection. */
const PACKAGES = 10 * 60_000;
/** The boot's transactions, built in this page: seconds here, minutes on a slow device with every package. */
const BUILDING = 15 * 60_000;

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
    onProgress,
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
        let read = 0;
        onProgress?.({ phase: "reading", done: 0, of: packages.length });
        const fetchedPackages: ArrayBuffer[] = await within(
            PACKAGES,
            "sending the packages to this page",
            chain.getPackages(packages.map((pack) => pack.file), () => onProgress?.({ phase: "reading", done: (read += 1), of: packages.length })),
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

    onProgress?.({ phase: "preparing", done: 0, of: packages.length });
    try {
        const built = await buildInWorker(
            {
                producer: producerName,
                packages: packageBuffers,
                blockSigningKeyPem: blockSigningPubKeyPem,
                accountKeyPem: txSigningPubKeyPem,
                compression,
                opening,
            },
            (done, of) => onProgress?.({ phase: "preparing", done, of }),
        );
        return { boot: built.boot, transactions: built.transactions, labels: built.labels };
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
