// An account connection is a closed set of Git data operations. Never
// interpret these placeholders as generic glob syntax or a /repos prefix.
import type { HttpInput, HttpPolicy, Route } from "./http-policy";

const api = "https://api.github.com";
const base = "/repos/:owner/:repo";
const reads: Route[] = [
    { method: "GET", path: "/user/repos" },
    { method: "GET", path: base },
    ...["branches", "commits", "compare", "git/ref/heads", "git/commits", "git/trees", "git/blobs"].map((suffix) => ({
        method: "GET", path: base + "/" + suffix, prefix: true,
    })),
];
const writes: Route[] = [
    ...["commits", "trees", "blobs", "refs"].map((type) => ({ method: "POST", path: base + "/git/" + type })),
    { method: "PATCH", path: base + "/git/refs/heads", prefix: true },
];
const deny = (): never => {
    throw Error("This request is outside the GitHub connection policy.");
};
// Only the final, exact GET can be added to an existing connection.
export function profileEnabled(policy: HttpPolicy): boolean {
    const last = policy.routes.at(-1);
    return last?.method === "GET" && last.path === "/user" && !last.prefix;
}

export function profileRequest(policy: HttpPolicy, input: HttpInput): boolean {
    if (policy.origin !== api || decodeURIComponent(input.path.split("?")[0]) !== "/user") return false;
    if (!profileEnabled(policy) || input.method !== "GET" || input.path !== "/user") return deny();
    return true;
}

export function accountRoutes(policy: HttpPolicy): boolean {
    if (!policy.routes.some((route) => route.path === base || route.path.startsWith(base + "/"))) return false;
    if (policy.origin !== api || policy.auth !== "bearer" || !policy.delegated) return deny();
    const count = policy.routes.length - Number(profileEnabled(policy));
    const expected = count === reads.length ? reads : [...reads, ...writes];
    if (count !== expected.length || !expected.every((r, i) => {
        const actual = policy.routes[i];
        return actual.path === r.path && actual.method === r.method && !!actual.prefix === !!r.prefix;
    })) return deny();
    return true;
}

// Derive the credential format from the broker-stamped app. An untrusted
// policy cannot override the format or make its token available to a peer.
export function scopePolicy(app: string, name: string, policy: HttpPolicy, reuse = false) {
    const account = app === "github" && name === "github-account";
    if (accountRoutes(policy) !== account) return deny();
    if ((app !== "github" && app !== "pside") || !name.startsWith("github-") || policy.origin !== api) return policy;
    const profile = profileEnabled(policy);
    if (profile || reuse || policy.routes.some((route) => route.path === "/user")) {
        if (app !== "github" || !profile || policy.auth !== "bearer" || policy.routes.slice(0, -1).some((r) => r.path === "/user")) return deny();
    }
    const token = { label: "GitHub fine-grained token", prefix: "github_pat_" };
    const extra = profile && !reuse ? " · Read your profile" : "";
    if (!account) return { ...policy, token, label: policy.label + extra };
    const access = policy.routes.length - Number(profile) === reads.length ? "list and fetch" : "list, fetch and push";
    return { ...policy, token, label: "GitHub · " + access + " across all repositories this token can access" + extra };
}

const branch = (path: string) => {
    const name = decodeURIComponent(path);
    return name.length > 0 && name.length <= 1024 && !name.includes("..") && !name.includes("@{") && !name.endsWith(".") &&
        // eslint-disable-next-line no-useless-escape -- Keep the literal [ distinct from the surrounding character class.
        !/[\s~^:?*\[\\#%;\u202a-\u202e\u2066-\u2069]/u.test(name) &&
        name.split("/").every((segment) => segment.length > 0 && !segment.startsWith(".") && !segment.endsWith(".lock"));
};
const hash = /^[0-9a-f]{40}$/;

// Called after canonical URL, decoded traversal, header and size checks in
// both the broker frame and its isolated, credential-bearing network child.
export function checkAccountRequest(policy: HttpPolicy, input: HttpInput) {
    const { path, method, body } = input;
    if (profileRequest(policy, input)) return;
    if (method === "GET" && /^\/user\/repos\?per_page=100&page=[1-9][0-9]{0,9}&sort=full_name&direction=asc$/.test(path)) return;
    const match = /^\/repos\/([a-z0-9](?:[a-z0-9-]{0,37}[a-z0-9])?)\/([a-z0-9._-]{1,100})(.*)$/.exec(path);
    if (!match || /github_pat_/i.test(path)) return deny();
    const suffix = match[3];
    if (method === "GET") {
        if (!suffix || /^\/branches\?per_page=100&page=[1-9][0-9]{0,9}$/.test(suffix) ||
            /^\/commits\?sha=[0-9a-f]{40}&per_page=30&page=[1-9][0-9]{0,9}$/.test(suffix) ||
            /^\/compare\/[0-9a-f]{40}\.\.\.[0-9a-f]{40}\?per_page=1$/.test(suffix) ||
            /^\/git\/(commits|blobs)\/[0-9a-f]{40}$/.test(suffix) ||
            /^\/git\/trees\/[0-9a-f]{40}(?:\?recursive=1)?$/.test(suffix)) return;
        for (const prefix of ["/branches/", "/git/ref/heads/"]) {
            if (suffix.startsWith(prefix) && branch(suffix.slice(prefix.length))) return;
        }
        return deny();
    }
    if (!policy.routes.some((route) => route.method === method) || !body || input.headers?.["content-type"] !== "application/json") return deny();
    if (method === "POST" && /^\/git\/(blobs|trees|commits)$/.test(suffix)) return;
    let ref;
    try {
        ref = JSON.parse(body);
    } catch {
        return deny();
    }
    if (!ref || typeof ref.sha !== "string" || !hash.test(ref.sha) || Object.keys(ref).length !== 2) return deny();
    if (method === "POST" && suffix === "/git/refs" && typeof ref.ref === "string" && ref.ref.startsWith("refs/heads/") &&
        !ref.ref.includes("%") && branch(ref.ref.slice("refs/heads/".length))) return;
    const head = "/git/refs/heads/";
    if (method === "PATCH" && suffix.startsWith(head) && branch(suffix.slice(head.length)) && ref.force === false) return;
    return deny();
}
