// ASKING HOME TO ALLOW A HOST. An Ethereum node is a host outside the
// network, and this app reaches one only if the person has allowed it
// (the client keeps their list; the plugin's `outside` call is refused for
// a host that is not on it). The page cannot allow a host: Home asks the
// person, in its own sheet, when the page asks Home on a press.
//
// Home's question for a list of hosts is the page library's
// `dock.hosts.allowList(domains, { ask: true })`, which answers
// `{ domain, allowed }` for each. THIS FILE IS ALL THE PAGE KNOWS OF IT:
// where the library has it, `askHome` gives the question; where it has
// not, it gives nothing, and the screen says that this network cannot ask
// yet (`CANNOT_ASK`). Nothing else of Home is guessed at.
//
// Home asks about at most 8 hosts in one question, and an ask that comes
// within a few seconds of an answer gets no sheet: so the page asks once
// on a press, and again only on another press.

/** What Home answered for one host. */
export type HostAnswer = { domain: string; allowed: boolean };
/** Home's question, for the hosts named: what the person said for each. */
export type AskHosts = (domains: readonly string[]) => Promise<HostAnswer[]>;

/** The most hosts of one question. */
export const MOST_HOSTS = 8;
/** What the screen says where there is no such question. */
export const CANNOT_ASK = "This network cannot ask yet.";

const isAnswer = (one: unknown): one is HostAnswer =>
    typeof (one as HostAnswer | null)?.domain === "string" && typeof (one as HostAnswer).allowed === "boolean";

/** Home's question, from the page library's `dock.hosts`; undefined: this library has none. */
export const askHome = (hosts: unknown): AskHosts | undefined => {
    const allowList = (hosts as { allowList?: unknown } | null | undefined)?.allowList;
    if (typeof allowList !== "function") return undefined;
    return async (domains) => {
        const said: unknown = await (allowList as (domains: string[], options: { ask: true }) => unknown).call(hosts, domains.slice(0, MOST_HOSTS), { ask: true });
        return Array.isArray(said) ? said.filter(isAnswer).map(({ domain, allowed }) => ({ domain, allowed })) : [];
    };
};
