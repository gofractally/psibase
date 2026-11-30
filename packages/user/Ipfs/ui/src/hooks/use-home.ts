import { useQuery } from "@tanstack/react-query";
import { z } from "zod";

import { type Link, entriesOf, isNode, parseNode } from "@/lib/dag";
import QueryKey, { type OptionalAccount } from "@/lib/query-keys";
import { fetchBlock } from "@/lib/store";

import { graphqlAuth } from "@shared/lib/graphql/graphql-auth";
import { ipfs } from "@shared/lib/plugins";

// 64-bit numbers arrive as numbers or as text, depending on their size.
const zCount = z.union([z.number(), z.string()]).transform((v) => Number(v));

const zHome = z.object({ root: z.string(), size: zCount });
export type Home = z.infer<typeof zHome>;

const zUsage = z.object({
    bytes: zCount,
    kbSeconds: zCount,
    since: z.number(),
    runMs: zCount,
    jobs: z.number(),
});
export type Usage = z.infer<typeof zUsage>;

const zJob = z.object({
    id: zCount,
    provider: z.string(),
    wasm: z.string(),
    args: z.string().array(),
    root: z.string(),
    state: z.number(),
    status: z.string(),
    exitCode: z.number(),
    outputRoot: z.string(),
    outputSize: zCount,
    runMs: zCount,
    growth: zCount,
    created: z.number(),
    applied: z.boolean(),
    jobHash: z.string(),
    resultHash: z.string(),
});
export type Job = z.infer<typeof zJob>;

const zProvider = z.object({
    account: z.string(),
    domain: z.string(),
    tools: z.string(),
    toolsSize: zCount,
});
export type Provider = z.infer<typeof zProvider>;

export const getHome = async (account: string): Promise<Home> => {
    const res = await graphqlAuth(
        ipfs.authorized.graphql,
        `{ home(account: "${account}") { root size } }`,
    );
    return z.object({ home: zHome.nullable() }).parse(res).home ?? { root: "", size: 0 };
};

export const getUsage = async (account: string) => {
    const res = await graphqlAuth(
        ipfs.authorized.graphql,
        `{ usage(account: "${account}") { bytes kbSeconds since runMs jobs } }`,
    );
    return z.object({ usage: zUsage.nullable() }).parse(res).usage;
};

/** The account's most recent jobs, newest first. */
export const getJobs = async (account: string): Promise<Job[]> => {
    const res = await graphqlAuth(
        ipfs.authorized.graphql,
        `{ jobs(account: "${account}", last: 15) { nodes {
            id provider wasm args root state status exitCode outputRoot outputSize runMs growth
            created applied jobHash resultHash
        } } }`,
    );
    return z
        .object({ jobs: z.object({ nodes: zJob.array() }) })
        .parse(res)
        .jobs.nodes.reverse();
};

/** The first account that runs jobs, if there is one. */
export const getProvider = async (): Promise<Provider | null> => {
    const res = await graphqlAuth(
        ipfs.authorized.graphql,
        `{ providers(first: 1) { nodes { account domain tools toolsSize } } }`,
    );
    return (
        z
            .object({ providers: z.object({ nodes: zProvider.array() }) })
            .parse(res).providers.nodes[0] ?? null
    );
};

export const useHome = (account: OptionalAccount) =>
    useQuery({
        queryKey: QueryKey.home(account),
        queryFn: () => getHome(account!),
        enabled: !!account,
    });

export const useUsage = (account: OptionalAccount) =>
    useQuery({
        queryKey: QueryKey.usage(account),
        queryFn: () => getUsage(account!),
        enabled: !!account,
        refetchInterval: 30000,
    });

export const useJobs = (account: OptionalAccount) =>
    useQuery({
        queryKey: QueryKey.jobs(account),
        queryFn: () => getJobs(account!),
        enabled: !!account,
    });

export const useProvider = (account: OptionalAccount) =>
    useQuery({
        queryKey: QueryKey.provider(),
        queryFn: getProvider,
        enabled: !!account,
        staleTime: 60000,
    });

export interface Entry extends Link {
    directory: boolean;
    /** Bytes of the file itself; for a directory, of everything under it */
    bytes: number;
}

/** The entries of a directory, each known to be a file or a directory. */
export const listDirectory = async (cid: string): Promise<Entry[]> => {
    const links = await entriesOf(cid, fetchBlock);
    const entries = await Promise.all(
        links.map(async (link): Promise<Entry> => {
            if (!isNode(link.cid)) return { ...link, directory: false, bytes: link.size };
            const node = parseNode(await fetchBlock(link.cid));
            return node.kind === "directory"
                ? { ...link, directory: true, bytes: link.size }
                : { ...link, directory: false, bytes: node.fileSize ?? link.size };
        }),
    );
    return entries.sort((a, b) =>
        a.directory !== b.directory ? (a.directory ? -1 : 1) : a.name < b.name ? -1 : 1,
    );
};

/** Walks `path` down from `root`; the content id of that directory, or "" if it is not there. */
export const directoryAt = async (root: string, path: string[]): Promise<string> => {
    let cid = root;
    for (const name of path) {
        if (!cid) return "";
        const next = (await entriesOf(cid, fetchBlock)).find((e) => e.name === name);
        cid = next?.cid ?? "";
    }
    return cid;
};

export const useListing = (root: string | undefined, path: string[]) =>
    useQuery({
        queryKey: [...QueryKey.listing(root ?? ""), ...path],
        queryFn: async () => listDirectory(await directoryAt(root!, path)),
        enabled: root !== undefined,
    });
