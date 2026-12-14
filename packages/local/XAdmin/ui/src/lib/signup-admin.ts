// The sign-up service's settings, as the admin pages ask for them
// (x-signup on this node: GET/PUT /config, GET /inviter, POST
// /inviter/accept; packages/local/XSignup). Requests to another host of
// the node go through `adminFetch` (src/lib/admin-requests.ts).
//
// No secret is in any of this: a provider's client secret is in the node's
// vault under `x-signup.<provider>` and is set at Service secrets. The
// configuration says only whether each one can be read now.
import { siblingUrl } from "@psibase/common-lib";

import { adminFetch } from "./admin-fetch";

export interface SignupProvider {
    name: string;
    label?: string | null;
    client_id?: string | null;
    [setting: string]: unknown;
}

export interface SignupConfig {
    open: boolean;
    inviter: string;
    gift: string;
    fuel?: string | null;
    max_per_day: number;
    max_total?: number | null;
    dev_provider: boolean;
    providers: SignupProvider[];
    /**
     * The address a sign-in provider is to be given as this node's (what an
     * operator registers at the provider), as the sign-up service sends it.
     * Said by the node; not a setting.
     */
    oauth_callback?: string | null;
}

export interface SignupSecrets {
    /** For each provider: the name its secret has in the vault, and whether it can be read now. */
    secrets: { name: string; label: string; secret_set: boolean }[];
    vault_unlocked: boolean;
}

export interface InviterInfo {
    account: string;
    /** The public key this node signs as the account with (PEM); empty while the vault gives none. */
    key: string;
    unavailable?: string | null;
    exists: boolean;
    /** The account's active key on chain (PEM), where it has one. */
    account_key?: string | null;
    /** The token the network bills in and its precision, where it has one. */
    token?: number | null;
    precision?: number | null;
    ready: boolean;
    made_today: number;
    made_total: number | string;
    balance?: string | null;
    fuel?: string | null;
    invite_cost?: string | null;
    unit?: string | null;
    covers?: number | string | null;
}

/** How the account stands with this node's key, in words for the operator. */
export const inviterStanding = (
    info: InviterInfo,
): { ok: boolean; words: string } => {
    if (!info.key)
        return {
            ok: false,
            words:
                info.unavailable ??
                "This node's vault gave no key for the sign-up account.",
        };
    if (!info.exists)
        return {
            ok: false,
            words: `The account ${info.account} does not exist on the chain yet. It must be created with the key above.`,
        };
    if (!info.ready)
        return {
            ok: false,
            words: `The account ${info.account} exists with another key. Until its key is the one above, this node cannot make invitations.`,
        };
    return {
        ok: true,
        words: `The account ${info.account} has this node's key.`,
    };
};

const url = (path: string) => siblingUrl(null, "x-signup", path);

/** The service's own words for a refusal: it says them as `{"error": words}`; anything else short and plain as it came. */
export const refusalWords = (status: number, text: string): string => {
    try {
        const error = (JSON.parse(text) as { error?: unknown } | null)?.error;
        if (typeof error === "string" && error) return error;
    } catch {
        /* not JSON */
    }
    return text && text.length < 300 && !text.includes("<") && !text.trimStart().startsWith("{")
        ? text
        : `The sign-up service refused the request (${status}).`;
};

const said = async (reply: Response): Promise<Error> =>
    new Error(refusalWords(reply.status, await reply.text().catch(() => "")));

export const signupAdmin = (ask: typeof adminFetch = adminFetch) => {
    const get = async <T>(path: string): Promise<T> => {
        const reply = await ask(url(path), {
            method: "GET",
            headers: { Accept: "application/json" },
        });
        if (!reply.ok) throw await said(reply);
        return (await reply.json()) as T;
    };
    return {
        config: () => get<SignupConfig>("/config"),
        secrets: () => get<SignupSecrets>("/secrets"),
        inviter: () => get<InviterInfo>("/inviter"),
        save: async (config: SignupConfig): Promise<void> => {
            // (What the node says of itself is not sent back as a setting.)
            const { oauth_callback: _said, ...settings } = config;
            void _said;
            const reply = await ask(url("/config"), {
                method: "PUT",
                headers: { "Content-Type": "application/json" },
                body: JSON.stringify(settings),
            });
            if (!reply.ok) throw await said(reply);
        },
        /** The account accepts the network's token, so that what it is sent lands in its balance: signed by this node. */
        accept: async (): Promise<void> => {
            const reply = await ask(url("/inviter/accept"), {
                method: "POST",
                headers: { "Content-Type": "application/json" },
                body: "{}",
            });
            if (!reply.ok) throw await said(reply);
        },
    };
};
