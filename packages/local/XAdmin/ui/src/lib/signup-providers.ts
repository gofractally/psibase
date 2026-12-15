// SIGNING IN WITH GITHUB, at the Sign-up settings: the one thing of a
// provider an operator types there is its client id. (Its client secret is
// set at Service secrets, into the node's vault, as `x-signup.github`; the
// sign-up service knows GitHub's addresses by the provider's name.)
//
// What Save sends is the list that was read with the github provider's id
// changed, added or taken away, and NOTHING ELSE of it touched: the other
// providers, their order, and whatever else the github provider was set up
// with (a label, the addresses of a GitHub of one's own).
//
// Nothing here reads `window` (test/signup-providers.test.mjs).

export interface Provider {
    name: string;
    client_id?: string | null;
    [setting: string]: unknown;
}

export const GITHUB = "github";
/** The name the provider's secret has in the node's vault. */
export const GITHUB_SECRET = "x-signup.github";

/** The client id of the github provider, or "" where there is none. */
export const githubClientId = (providers: readonly Provider[] | undefined): string => {
    const id = providers?.find((p) => p.name === GITHUB)?.client_id;
    return typeof id === "string" ? id : "";
};

/** The providers with the github provider's client id set to what was typed; typed empty, without the github provider. */
export const withGithubClientId = <P extends Provider>(providers: readonly P[], typed: string): P[] => {
    const id = typed.trim();
    const others = providers.filter((p) => p.name !== GITHUB);
    if (!id) return others;
    const mine = providers.find((p) => p.name === GITHUB);
    if (!mine) return [...others, { name: GITHUB, client_id: id } as P];
    // (In its place: one github provider, whatever was read.)
    let placed = false;
    return providers.flatMap((p) => {
        if (p.name !== GITHUB) return [p];
        if (placed) return [];
        placed = true;
        return [{ ...p, client_id: id }];
    });
};

/** The one notice of Sign-up where it is on and no new person can get through it alone (configuration/signup-settings.tsx). */
export const NOBODY_CAN_SIGN_UP =
    'Sign-up is on and paid for, but nobody new can sign up by themselves yet: this node has no way set up for a new person to show they are a person. Set up "Sign in with GitHub" below. Until then, people join by an invitation made in Home.';

/**
 * Whether sign-up, AS IT IS SAVED, is on with no way for a new person to show they are one: no provider that is
 * offered to visitors (one with a client id whose secret is set: `offered`, the sign-up service's own list), and
 * the development sign-in off. Not known (false) until the service's list is read: the notice is never shown on a
 * guess.
 */
export const nobodyCanSignUp = (
    saved: { open: boolean; dev_provider: boolean; providers?: readonly Provider[] },
    offered: readonly { name: string; secret_set: boolean }[] | undefined,
): boolean => {
    if (!saved.open || saved.dev_provider || !offered) return false;
    return !(saved.providers ?? []).some((p) => typeof p.client_id === "string" && p.client_id !== "" && offered.some((o) => o.name === p.name && o.secret_set));
};
