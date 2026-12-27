// WHOSE A TOKEN IS, AS THE NODE SAYS: the check of the token a shared host holds already. The host's worker hands
// it to the shared host (./worker.ts), which asks it when a frame joins (./remote.ts `check`).
//
// The node is asked at `/common/whoami` of the supervisor's own host on the frame's network, with the token ALONE
// (no cookie goes with it) and never from a cache. The node's own HTTP service answers that address, before any
// app's service: with the account the request is taken for, or with nobody where the token was passed over.
//
// WHAT EACH ANSWER COMES TO. For the shared host, "still taken" and "not known" change nothing; "given up" has the
// frames asked for the token again and, where none states another within the wait, ENDS THE SESSION on every page.
// So nothing is "given up" that does not speak of the token:
//   - 200 that names the frame's user: still taken (true);
//   - 200 that names another account, or nobody: given up (false);
//   - 401: given up (false). It is the node's own "sign in", where nobody else pays for a request it serves as
//     nobody's;
//   - 403: NOT KNOWN (undefined). The only 403 at this address is the node's refusal of a request between two
//     hosts, which says nothing of the token: no session ends by it (gofractally/psibase#3476);
//   - anything else is not known: no answer, another status (a node from before `whoami`: 404), an answer that
//     names no account, one that is no JSON.
import { APP_PLACEHOLDER, type ToHost } from "./remote";

/** Whether the node still takes `token` as `hello.user`'s: false, given up; undefined, not known. */
export const stillTaken = async (hello: Extract<ToHost, { t: "hello" }>, token: string): Promise<boolean | undefined> => {
    try {
        const res = await fetch(hello.siblingTemplate.replace(APP_PLACEHOLDER, "supervisor").replace(/\/$/, "") + "/common/whoami", {
            headers: { Authorization: `Bearer ${token}` },
            credentials: "omit",
            cache: "no-store",
        });
        if (res.status === 401) return false;
        if (!res.ok) return undefined;
        const said = (await res.json()) as { account?: unknown } | null;
        if (!said || !("account" in said)) return undefined;
        return said.account === hello.user;
    } catch {
        return undefined;
    }
};
