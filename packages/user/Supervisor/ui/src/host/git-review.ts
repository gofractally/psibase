import type { AppKeySaid } from "./app-keys";

export type GitReview = {
    op: "git-review";
    app: string;
    kind: "tag" | "commit";
    chain: string;
    expected: string;
    payload: string;
    repository: string;
};
export type GitRequest = GitReview | { op: "ks/git-public-key"; chain: string };

// This path requires a live personal page in Home. The browser supplies
// Supervisor's origin. Home checks user + active application and transfers
// port2 to its own trusted Vault modal. Only then do we send the object.
export async function requestGitReview(
    account: string,
    request: GitReview,
    signal?: AbortSignal,
): Promise<AppKeySaid> {
    const refused = { ok: false, code: "declined" };
    if (!account || !signal || signal.aborted || window.parent === window)
        return refused;
    const { siblingUrl } = await import("@psibase/common-lib");
    const home = new URL(siblingUrl(null, "home", "/")).origin;
    if (signal.aborted) return refused;
    return new Promise((resolve) => {
        const { port1, port2 } = new MessageChannel();
        const finish = (result: AppKeySaid) => {
            clearTimeout(timer);
            signal.removeEventListener("abort", abort);
            port1.close();
            resolve(result);
        };
        const abort = () => {
            port1.postMessage({ cancel: true });
            finish(refused);
        };
        let sent = false;
        const timer = setTimeout(abort, 120000);
        signal.addEventListener("abort", abort, { once: true });
        port1.onmessage = ({ data }) => {
            if (!sent && data?.ready === true) {
                sent = true;
                port1.postMessage({ ...request, account });
            } else if (
                sent &&
                !signal.aborted &&
                data?.ok === true &&
                typeof data.value === "string" &&
                data.value.startsWith("-----BEGIN SSH SIGNATURE-----\n")
            ) {
                finish({ ok: true, value: data.value });
            } else {
                finish(
                    data?.code === "git-unavailable"
                        ? { ok: false, code: "git-unavailable" }
                        : refused,
                );
            }
        };
        port1.onmessageerror = abort;
        window.parent.postMessage(
            { type: "psibase-git-review", app: request.app, user: account },
            home,
            [port2],
        );
    });
}
