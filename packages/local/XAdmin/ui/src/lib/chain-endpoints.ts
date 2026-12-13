/* eslint-disable @typescript-eslint/no-explicit-any */
import { type TransactionTrace, refusedTrace } from "./action-stack";
import { z } from "zod";

import {
    getArrayBuffer,
    getJson,
    postArrayBufferGetJson,
    postJson,
    siblingUrl,
    throwIfError,
    RPCError,
    readPushRefusal,
    refusalOfReply,
    refusalWords,
    verifierForKeyType,
} from "@psibase/common-lib";

import {
    adminFetch,
    adminGetJson,
    adminPostGraphQL,
    adminPostJson,
} from "./admin-fetch";

import {
    type KeyDevice,
    type PsinodeConfigSelect,
    type PsinodeConfigUpdate,
    type ServerKey,
    psinodeConfigSchema,
} from "../configuration/interfaces";
import { putJson } from "../helpers";
import {
    installAllServices,
    installDataFiles,
} from "./chain-endpoints/install-files";
import {
    callPostinstall,
    callPreinstall,
    installManifest,
} from "./chain-endpoints/package-api";
import {
    buildManifestPayload,
    extractPackage,
} from "./chain-endpoints/package-extraction";
import { Performance, u64, understood } from "./node-answers";
import { recursiveFetch } from "./recursive-fetch";

export const Peer = z
    .object({
        id: z.number(),
        urls: z.string().array(),
        endpoint: z.string(),
    })
    .strict();

export const Peers = Peer.array();

export type PeersType = z.infer<typeof Peers>;
export type PeerType = z.infer<typeof Peer>;

export const StateEnum = z.enum(["persistent", "backup", "transient"]);

export const UIPeer = z
    .object({
        id: z.number(),
        endpoint: z.string(),
        url: z.string().optional().nullable(),
        state: StateEnum,
    })
    .strict();

const TransactStats = z.object({
    unprocessed: u64,
    total: u64,
    failed: u64,
    succeeded: u64,
    expired: u64,
});
export type TransactStatsType = z.infer<typeof TransactStats>;

const packageFetchAttempts = 3;

async function getPackageBuffer(fileName: string): Promise<ArrayBuffer> {
    const url = `/packages/${fileName}`;
    let lastError: unknown;
    for (let attempt = 0; attempt < packageFetchAttempts; attempt++) {
        try {
            return await getArrayBuffer(url);
        } catch (e) {
            lastError = e;
            if (e instanceof RPCError || attempt + 1 >= packageFetchAttempts) {
                break;
            }
            await new Promise((resolve) =>
                setTimeout(resolve, 250 * (attempt + 1)),
            );
        }
    }
    throw lastError;
}

/** Map `items` with at most `limit` calls in flight. Order is preserved. */
async function mapPool<T, R>(
    items: T[],
    limit: number,
    fn: (item: T) => Promise<R>,
): Promise<R[]> {
    const results: R[] = new Array(items.length);
    let next = 0;
    const workers = Array.from(
        { length: Math.min(limit, items.length) },
        async () => {
            while (true) {
                const i = next++;
                if (i >= items.length) {
                    return;
                }
                results[i] = await fn(items[i]);
            }
        },
    );
    await Promise.all(workers);
    return results;
}

class Chain {
    public async getPeers(): Promise<z.infer<typeof Peers>> {
        const url = siblingUrl(null, "x-peers", "/graphql");
        const query = "query { peers { edges { node { id urls endpoint } } } }";
        const res: any = await (
            await adminPostGraphQL(url, query, { credentials: "include" })
        ).json();
        return understood(
            "x-peers /graphql, peers",
            Peers,
            res?.data?.peers?.edges?.map((e: any) => e.node),
        );
    }

    public async getPeerUsers(): Promise<string[]> {
        const url = siblingUrl(null, "x-peers", "/graphql");
        const query = "query { users { edges { node { name } } } }";
        const res: any = await (await adminPostGraphQL(url, query)).json();
        return understood(
            "x-peers /graphql, users",
            z.string().array(),
            res?.data?.users?.edges?.map((e: any) => e.node.name),
        );
    }

    public async setPeerUser(account: string, accept: boolean): Promise<void> {
        const url = siblingUrl(null, "x-peers", "/users");
        await adminPostJson(url, { account, accept });
    }

    public async getAdminAccounts(): Promise<string[]> {
        return understood(
            "/admin_accounts",
            z.string().array(),
            await getJson("/admin_accounts"),
        );
    }

    public async setAdminAccount(
        account: string,
        admin: boolean,
    ): Promise<void> {
        await postJson("/admin_accounts", { account, admin });
    }

    public async getStatus(): Promise<string[]> {
        return understood(
            "/native/admin/status",
            z.string().array(),
            await getJson("/native/admin/status"),
        );
    }

    public async getConfig(): Promise<PsinodeConfigSelect> {
        const config = await getJson("/config");
        return understood("/config", psinodeConfigSchema, config);
    }

    public async getPackages(fileNames: string[]): Promise<ArrayBuffer[]> {
        return mapPool(fileNames, 6, getPackageBuffer);
    }

    private async mergeConfig(
        config: PsinodeConfigUpdate,
    ): Promise<PsinodeConfigSelect> {
        const existingConfig = await this.getConfig();
        return psinodeConfigSchema.parse({
            ...existingConfig,
            ...config,
        });
    }

    public async addPeer(url: string): Promise<void> {
        const currentConfig = await this.getConfig();
        await this.updateConfigOnNode({
            ...currentConfig,
            peers: [...currentConfig.peers, url],
        });
        await recursiveFetch(async () => {
            const newConfig = await this.getConfig();
            return newConfig.peers.includes(url);
        });
    }

    public async removePeer(peerUrl: string): Promise<void> {
        const currentConfig = await this.getConfig();
        const existingPeer = currentConfig.peers.includes(peerUrl);
        if (!existingPeer) throw new Error(`No peer of ${peerUrl} was found.`);
        const withoutPeer = currentConfig.peers.filter(
            (peer) => peer !== peerUrl,
        );
        await this.updateConfigOnNode({
            ...currentConfig,
            peers: withoutPeer,
        });

        await recursiveFetch(async () => {
            const newConfig = await this.getConfig();
            return !newConfig.peers.includes(peerUrl);
        });
    }

    public async extendConfig(config: PsinodeConfigUpdate): Promise<void> {
        const newConfig = await this.mergeConfig(config);
        await this.updateConfigOnNode(newConfig);
    }

    private async updateConfigOnNode(
        newConfig: PsinodeConfigSelect,
    ): Promise<void> {
        const result = await putJson("/config", newConfig);
        if (!result.ok) {
            throw "Update failed";
        }
    }

    public async disconnectPeer(id: number): Promise<void> {
        const currentPeers = await this.getPeers();
        const foundPeer = currentPeers.find((peer) => peer.id == id);
        if (!foundPeer)
            throw new Error(
                `Failed to find peer with ID ${id} in existing peers`,
            );
        const url = siblingUrl(null, "x-peers", "/disconnect");
        await adminPostJson(url, { id }, { credentials: "include" });
    }

    public pushArrayBufferBoot(buffer: ArrayBufferLike) {
        return postArrayBufferGetJson("/native/admin/push_boot", buffer);
    }

    /**
     * Pushes a packed signed transaction and waits until a block containing
     * it is published (`wait_for=block`): the next transaction of a boot is
     * tried on top of it. Returns the trace as block production saw it,
     * with `error` set, in plain words, when the transaction is not in a
     * block (packages/system/Transact/PUSH-LEVELS.md); for one the node
     * refused, no trace, the words, and the action it named (`refused`).
     */
    public async pushArrayBufferTransactionToBlock(buffer: ArrayBufferLike) {
        const url = siblingUrl(
            null,
            "transact",
            "/push_transaction?wait_for=block",
        );
        const answer = await adminFetch(url, {
            method: "POST",
            headers: {
                "Content-Type": "application/octet-stream",
                Accept: "application/json",
            },
            body: buffer as any,
        });
        // THE NODE REFUSED IT (status 500): who refused, which top-level
        // action, and the words (common-lib push-refusal.ts). There is no
        // trace of a refused transaction; the step shown is that action.
        if (answer.status === 500) {
            const body = await answer.text();
            try {
                const refusal = readPushRefusal(body);
                return refusedTrace(refusal, refusalWords(refusal));
            } catch (e) {
                throw new RPCError(`The node refused the transaction, and its answer could not be read: ${(e as Error).message}`);
            }
        }
        const res = await throwIfError(answer);
        const reply = (await res.json()) as {
            outcome: string;
            trace?: TransactionTrace | null;
            error?: string | null;
            refusal?: unknown;
        };
        // A FAILED TRIAL (status 200): the reply holds the same object as
        // a 500's body. The trace, where the node sent one, is kept with
        // it; the step shown is the action the refusal names.
        const refusal = reply.outcome === "ok" ? undefined : refusalOfReply(reply);
        if (refusal) return { ...refusedTrace(refusal, refusalWords(refusal)), actionTraces: reply.trace?.actionTraces ?? [] };
        const trace: TransactionTrace = {
            ...(reply.trace ?? { actionTraces: [] }),
            error:
                reply.outcome === "ok"
                    ? undefined
                    : reply.error || "The transaction was not applied.",
        };
        return trace;
    }

    public async restart(): Promise<void> {
        await postJson("/shutdown", {
            restart: true,
        });
    }

    public async shutdown(): Promise<void> {
        await postJson("/shutdown", {});
    }

    public async connect(config: {
        url: string;
    }): Promise<z.infer<typeof Peer>> {
        const url = siblingUrl(null, "x-peers", "/connect");
        const result = await (
            await adminPostJson(url, config, { credentials: "include" })
        ).json();
        result.urls = [url];
        return Peer.parse(result);
    }

    public async performance() {
        return understood("/native/admin/perf", Performance, await getJson("/native/admin/perf"));
    }

    public async addServerKey({
        key,
        device,
    }: {
        key?: string;
        device?: string;
    }): Promise<ServerKey[]> {
        // The service names the kind of key. Server keys made here are
        // P-256: that is what security devices hold and what the browser
        // can import (see hexDERPublicKeyToCryptoKey).
        const res = await postJson("/native/admin/keys", {
            service: verifierForKeyType("secp256r1"),
            rawData: key,
            device,
        });
        return await res.json();
    }

    public getKeyDevices(): Promise<KeyDevice[]> {
        return getJson("/native/admin/keys/devices");
    }

    public unlockKeyDevice(device: string, pin?: string) {
        return postJson("/native/admin/keys/unlock", {
            device,
            pin,
        });
    }

    public getServerKeys(): Promise<ServerKey[]> {
        return getJson("/native/admin/keys");
    }

    public async getTransactStats(): Promise<TransactStatsType> {
        const url = siblingUrl(null, "transact", "/stats");
        return understood("transact /stats", TransactStats, await adminGetJson(url));
    }

    public async installNodeLocalPackage(file: File): Promise<{
        success: boolean;
        installed: string[];
        failed?: { name: string; error: string };
        notAttempted: string[];
    }> {
        let installed: string[] = [];
        let allServices: string[] = [];

        try {
            const { zip, services, meta, sha256 } = await extractPackage(file);
            allServices = services;

            await callPreinstall(meta);

            const manifestPayload = await buildManifestPayload(zip, services);
            await installManifest(sha256, manifestPayload);

            installed = await installAllServices(zip, services);
            await installDataFiles(zip);

            await callPostinstall(meta);

            return {
                success: true,
                installed,
                notAttempted: [],
            };
        } catch (error) {
            // Return partial success with failure information
            const notAttempted = allServices.filter(
                (s) => !installed.includes(s),
            );
            return {
                success: false,
                installed,
                failed: {
                    name: notAttempted.length > 0 ? notAttempted[0] : "unknown",
                    error:
                        error instanceof Error ? error.message : String(error),
                },
                notAttempted: notAttempted.slice(1),
            };
        }
    }
}

export const chain = new Chain();
