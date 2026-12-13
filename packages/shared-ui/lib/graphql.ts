import { z } from "zod";

import { failedAnswer, siblingUrl } from "@psibase/common-lib";

import { zAccount } from "@shared/lib/schemas/account";

interface GraphQLError {
    message: string;
    locations?: { line: number; column: number }[];
    path?: (string | number)[];
    extensions?: Record<string, unknown>;
}

function extractGraphQLErrorMessage(body: unknown): string | null {
    if (typeof body !== "object" || body === null) return null;
    const obj = body as Record<string, unknown>;
    const errors = obj.errors;
    if (Array.isArray(errors) && errors.length > 0) {
        const first = errors[0];
        if (typeof first === "object" && first !== null) {
            const err = first as GraphQLError;
            if (typeof err.message === "string") return err.message;
            const extMsg = err.extensions as
                | Record<string, unknown>
                | undefined;
            if (extMsg && typeof extMsg.message === "string")
                return extMsg.message;
        }
    }
    if (typeof obj.message === "string") return obj.message;
    if (typeof obj.error === "string") return obj.error;
    return null;
}

export type GraphQLUrlOptions = {
    baseUrl?: string | null;
    service?: z.infer<typeof zAccount> | null;
    path?: string | null;
    headers?: Record<string, string>;
    /** What makes the request, where the page's own `fetch` is not enough (the node's admin pages attach their token in theirs). */
    fetch?: (
        address: string,
        init: { method: string; headers: Record<string, string>; body: string },
    ) => Promise<Response>;
};

interface GraphqlResponse<T> {
    data: T;
    errors?: GraphQLError[];
}

export const graphql = async <T>(
    query: string,
    options: GraphQLUrlOptions = {},
): Promise<T> => {
    const { baseUrl, service, path, headers } = options;
    const host = service ? siblingUrl(baseUrl, service, path) : "";
    const ask = options.fetch ?? ((address, init) => fetch(address, init));
    const res = await ask(`${host}/graphql`, {
        method: "POST",
        headers: { "Content-Type": "application/json", ...headers },
        body: JSON.stringify({ query }),
    });

    const text = await res.text().catch(() => "");
    // A RUN THAT FAILED (status 500): the node's answer is the refusal
    // (doc/consensus/host-api.md, section 16), or from an older node the
    // words as text; common-lib's reader gives the plain words of both. A
    // service's own error, of any status, is read below as before.
    if (!res.ok) {
        const said = failedAnswer(res.status, text);
        if (said.refusal && !said.words.includes("<")) throw new Error(said.words);
    }

    let body: unknown;
    try {
        body = text ? JSON.parse(text) : null;
    } catch {
        if (!res.ok) {
            throw new Error(`Request failed with status ${res.status}`);
        }
        throw new Error("Invalid JSON response");
    }

    const graphqlMessage = extractGraphQLErrorMessage(body);
    if (graphqlMessage) {
        throw new Error(graphqlMessage);
    }

    if (!res.ok) {
        throw new Error(
            typeof body === "object" &&
                body !== null &&
                "message" in body &&
                typeof (body as { message: unknown }).message === "string"
                ? (body as { message: string }).message
                : `Request failed with status ${res.status}`,
        );
    }

    const response = body as GraphqlResponse<T>;
    return response.data;
};
