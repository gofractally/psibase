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
