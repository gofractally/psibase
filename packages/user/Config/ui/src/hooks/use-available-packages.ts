import { useQuery } from "@tanstack/react-query";
import { z } from "zod";

import {
    cidFromText,
    getJson,
    postGraphQLGetJson,
    siblingUrl,
} from "@psibase/common-lib";

import { getSources } from "@/lib/get-sources";
import QueryKey from "@/lib/query-keys";
import { PackageSchema } from "@/lib/zod/common-package";

/**
 * A package a source offers: what it is, its file, and the IPFS handle of the file (its 36 bytes), which is what
 * names the file. Bytes here and on the way to the plugin; a source writes them as text (below).
 */
export const zOfferedPackage = PackageSchema.extend({
    file: z.string(),
    handle: z.custom<Uint8Array>(
        (value) => value instanceof Uint8Array && value.length === 36,
        "the handle of a package file is 36 bytes",
    ),
});

export type OfferedPackage = z.infer<typeof zOfferedPackage>;

/** An entry of a package index (index.json): the handle is `ipfs`, a content id as text. */
const zIndexEntry = PackageSchema.extend({
    file: z.string(),
    ipfs: z.string(),
});

/** An entry of the chain's list of published packages: the handle's bytes in hex, as a query writes bytes. */
const zPublishedPackage = PackageSchema.extend({
    file: z.string(),
    handle: z.string().regex(/^[0-9a-fA-F]{72}$/),
});

/** The packages of a package index. An index that states something else than a content id as a handle is refused. */
export function offeredFromIndex(entries: unknown): OfferedPackage[] {
    return zIndexEntry
        .array()
        .parse(entries)
        .map(({ ipfs, ...info }) => {
            const handle = cidFromText(ipfs);
            if (!handle)
                throw new Error(
                    `The package index states "${ipfs}" as the IPFS handle of ${info.file}: that is not a content id`,
                );
            return { ...info, handle };
        });
}

// Package index and package file fetching stay in the UI (rather than the
// packages plugin) because package sources may be repositories hosted on a
// different chain or on a plain HTTP server, which plugins cannot reach.
// Config's CSP allows these connections; see Config/postinstall.json.

async function readPackageIndexGQL(url: string, account: string) {
    let cursorArg = "";
    let done = false;
    const result = [];
    while (!done) {
        const query = `query { packages(owner: "${account}", first: 100${cursorArg}) { pageInfo { hasNextPage endCursor } edges { node { name version scope description depends { name version } accounts services exports { name service } handle file } } } }`;
        // eslint-disable-next-line @typescript-eslint/no-explicit-any
        const page = await postGraphQLGetJson<any>(
            url.replace(/\/?$/, "/graphql"),
            query,
        );
        for (const edge of page.data.packages.edges) {
            if (edge.node.scope != "local") result.push(edge.node);
        }
        cursorArg = `, after: "${page.data.packages.pageInfo.endCursor}"`;
        done = !page.data.packages.pageInfo.hasNextPage;
    }
    return zPublishedPackage
        .array()
        .parse(result)
        .map((info) => ({
            ...info,
            handle: Uint8Array.from(info.handle.match(/../g)!, (pair) =>
                parseInt(pair, 16),
            ),
        }));
}

export const zPackageRepo = z.object({
    baseUrl: z.string().url(),
    index: z.array(zOfferedPackage),
});

export type PackageRepo = z.infer<typeof zPackageRepo>;

export async function getPackageIndex(owner: string) {
    let sources = await getSources(owner);
    if (sources.length == 0) {
        sources = [{ url: siblingUrl(null, "x-admin", "/packages") }];
    }
    const result = [];
    for (const source of sources) {
        if (source.account) {
            const url = source.url || siblingUrl(null, null, "/");
            const packagesUrl = new URL(url);
            packagesUrl.hostname = `packages.${packagesUrl.hostname}`;
            const index = await readPackageIndexGQL(
                packagesUrl.toString(),
                source.account,
            );
            const baseUrl = new URL(url);
            baseUrl.hostname = `${source.account}.${baseUrl.hostname}`;
            result.push({ baseUrl: baseUrl.toString(), index });
        } else if (source.url) {
            const url = source.url.replace(/\/?$/, "/index.json");
            const index = offeredFromIndex(await getJson<unknown>(url));
            result.push({
                baseUrl: url,
                index: index.filter((info) => info.scope != "local"),
            });
        } else {
            console.log("Skipping invalid package source");
        }
    }
    return zPackageRepo.array().parse(result);
}

export const useAvailablePackages = () =>
    useQuery({
        queryKey: QueryKey.availablePackages(),
        queryFn: async () => {
            return (await getPackageIndex("root")).flatMap((x) => x.index);
        },
    });
