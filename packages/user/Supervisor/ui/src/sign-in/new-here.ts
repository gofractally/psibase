// "NEW HERE?" ON THE SIGN-IN PAGE: what the page offers somebody who has no account, by what this node's sign-up
// service (`x-signup`) answered at `/status`.
//
// A new account is made by the sign-up service, and only where the node's operator has opened sign-up there. A node
// that has not (one that joined a network, say) answers `{"open": false, "providers": []}`. The page then SAYS what a
// person can do, in one sentence that states nothing of how accounts are made: a visitor with no account is
// not left with a "Log in" form and nothing else. Three things are told apart, and never taken for one another:
//
//   not answered yet      nothing is shown: no button, and not the sentence (the node may well be open);
//   could not be asked    said as that, with a way to ask again: not the sentence of a node that is not open;
//   answered              the button to create an account, or the sentence that says whom to ask.

export interface SignupProvider {
    name: string;
    label: string;
}

/** What `/status` came to: its answer, or that the service could not be asked (no reply, or one that is not its answer). */
export type StatusAnswer = { asked: true; status: unknown } | { asked: false };

export type NewHere =
    | { is: "asking" }
    | { is: "offered"; providers: SignupProvider[] }
    | { is: "closed"; words: string }
    | { is: "unasked"; words: string; again: string };

/**
 * WHETHER THIS HOST CREATES ACCOUNTS NOW, as the sign-up service's own page decides it (`createsAccounts` there):
 * it says it is inviting, and it offers at least one way. Anything that is not plainly a yes is a no.
 */
export const createsAccounts = (status: unknown): boolean => {
    const said = status as { open?: unknown; providers?: unknown } | null;
    return (
        typeof said === "object" &&
        said !== null &&
        said.open === true &&
        Array.isArray(said.providers) &&
        said.providers.some((provider: { name?: unknown; label?: unknown } | null) => typeof provider?.name === "string" && typeof provider.label === "string")
    );
};

/**
 * The sentence where the sign-up service is not making accounts now, whatever its reason (never opened; opened and not
 * able to just now; open with no way offered). It says what a person can do, and nothing of how accounts are made.
 * `network` is the network's name as the page has it.
 */
export const closedWords = (network: string): string => `To get an account on ${network}, ask its administrator.`;

/**
 * The words where the service could not be asked, and the press that asks again. `host` is THIS NODE'S HOST as a
 * person knows it (never a service's address on it: "x-signup.…" is plumbing).
 */
export const unaskedWords = (host: string): string => `${host} could not be asked whether it is making new accounts.`;
export const ASK_AGAIN = "Try again";

/** How a new account is made is the sign-up service's own, on its own pages: one way there, whatever it offers. */
export const CREATE: SignupProvider = { name: "new", label: "Create an account" };

/** What the page shows under "New here?". `answer`: undefined while the service has not answered. */
export const newHereOf = (answer: StatusAnswer | undefined, host: string, network: string): NewHere => {
    if (answer === undefined) return { is: "asking" };
    if (!answer.asked) return { is: "unasked", words: unaskedWords(host), again: ASK_AGAIN };
    return createsAccounts(answer.status) ? { is: "offered", providers: [CREATE] } : { is: "closed", words: closedWords(network) };
};

/** The service's answer, from its reply: a reply that is not its answer (not ok, not JSON, not an object) is "could not be asked". */
export const answerOf = async (reply: Promise<{ ok: boolean; json(): Promise<unknown> }>): Promise<StatusAnswer> => {
    try {
        const res = await reply;
        if (!res.ok) return { asked: false };
        const status = await res.json();
        return typeof status === "object" && status !== null ? { asked: true, status } : { asked: false };
    } catch {
        return { asked: false };
    }
};
