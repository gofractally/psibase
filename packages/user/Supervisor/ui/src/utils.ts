import { getJson, postGraphQLGetJson, siblingUrl } from "@psibase/common-lib";

import { loadBasic } from "./component-loading";
import {
    guestBearerFor,
    guestFetchOptions,
    isSignInRequired,
    requestSignIn,
} from "./guest-session";
import { DownloadFailed } from "./errors";
import { keepFile } from "./plugin/file-cache";

export const wasmFromUrl = async (url: string, keep = false) => {
    let headers: [string, string][] = [];
    // An account's token when one is active, otherwise the guest's, so the
    // download is attributed to someone.
    const token = queryToken ?? guestBearerFor(url);
    if (token) {
        headers = [["Authorization", `Bearer ${token}`]];
    }
    const res = await fetch(url, { headers });
    if (res.status === 401) requestSignIn();
    if (!res.ok) throw new DownloadFailed(url);
    const bytes = new Uint8Array(await res.arrayBuffer());
    // Kept for the next page load, under the version this answer named.
    if (keep) void keepFile(url, res.headers.get("ETag"), bytes);
    return bytes;
};

export const serviceFromOrigin = (callerOrigin: string): string | undefined => {
    const extractRootDomain = (origin: string): string => {
        const url = new URL(origin);
        const parts = url.hostname.split(".");
        parts.shift();
        return `${parts.join(".")}${url.port ? ":" + url.port : ""}`;
    };

    const callerRoot = extractRootDomain(callerOrigin);
    const myRoot = extractRootDomain(window.origin);

    return callerRoot === myRoot
        ? new URL(callerOrigin).hostname.split(".")[0]
        : undefined;
};

export interface OriginationData {
    app: string | undefined;
    origin: string;
}

export interface QualifiedOriginationData extends OriginationData {
    app: string;
}

export function assert(
    condition: unknown,
    errorMessage: string,
): asserts condition {
    if (!condition) throw new Error(errorMessage);
}

let modulePromise: Promise<any>;

export const parser = (): Promise<any> => {
    if (!modulePromise) {
        const url = siblingUrl(
            null,
            "supervisor",
            "/common/component_parser.wasm",
        );
        modulePromise = wasmFromUrl(url)
            .then((bytes) => loadBasic(bytes, "component-parser.js"))
            .then(({ exports }) => exports);
    }
    return modulePromise;
};

let queryToken: string | undefined;
export const setQueryToken = (token: string | undefined) =>
    (queryToken = token);

export let chainId: string | undefined;
const getChainId = (): Promise<string> => {
    if (!chainId) {
        return getJson("/common/chainid").then((id: string) => {
            chainId = id;
            return id;
        });
    }
    return Promise.resolve(chainId);
};
export const chainIdPromise: Promise<string> = getChainId();

export let networkName: string | undefined;
const getNetworkName = (): Promise<string> => {
    if (!networkName) {
        const url = siblingUrl(null, "branding", "/graphql");
        return postGraphQLGetJson<{ data: { networkName: string } }>(
            url,
            "query { networkName }",
            guestFetchOptions(url),
        )
            .then((res) => {
                networkName = res.data.networkName;
                return networkName;
            })
            .catch((e) => {
                if (isSignInRequired(e)) requestSignIn();
                throw e;
            });
    }
    return Promise.resolve(networkName);
};
export const networkNamePromise: Promise<string> = getNetworkName();

export const isString = (value: any): value is string => {
    return typeof value === "string";
};

export const isEmbedded: boolean = (() => {
    try {
        return (
            window.top?.location.origin === siblingUrl(null, "supervisor", null)
        );
    } catch {
        return false;
    }
})();
