// What both pages share. The pages ask only this host.
export const $ = (id) => document.getElementById(id);

/** The network's host, with its port: this host without its first label. */
// (`location` is absent only where this file is read by its test: test/words.test.mjs.)
const host = globalThis.location?.host ?? "";
export const root = host.slice(host.indexOf(".") + 1);
export const rootName = root.replace(/:\d+$/, "");

const APP = /^(?=.{1,24}$)[a-z][a-z0-9]*(?:-[a-z0-9]+)*$/;
/** An app's name, or nothing. */
export const appName = (value) => (typeof value === "string" && APP.test(value) && value !== "vault" && value !== "supervisor" ? value : undefined);
/** A page within a host, or "/". */
export const localPath = (value) => (typeof value === "string" && value.startsWith("/") && !value.startsWith("//") && !value.includes("\\") ? value : "/");

// Keep in step with Supervisor/ui/src/host/one-host.ts. Check before the host funds an invite.
export const supportsAccount = (scope = globalThis) => typeof scope.SharedWorker !== "undefined" && !!scope.navigator?.locks?.request;

export const showUnsupported = () => {
    $("signup").hidden = false;
    document.title = $("title").textContent = "This browser can't sign in yet";
    $("lede").textContent = "It cannot keep your open tabs in step. Update your browser. If this page opened inside another app, open it in your browser instead.";
    $("leave").textContent = "Back";
    $("leave").hidden = false;
};

export const TICKET = /^[A-Za-z0-9_-]{16,128}$/;

const PLAIN = "Something went wrong. Try again.";

/**
 * What a failed answer said, from its status and its body's text.
 * - The service's own error, whatever its status: `{"error": words, "code"}`.
 * - Status 500 and THE REFUSAL (doc/consensus/host-api.md, section 16): the
 *   run that was to answer failed, and the node says who failed it and in
 *   what words, `{"cause": "service" | "node", "error": {...}, "text": words}`.
 *   The words are `text`.
 * - Status 500 and words that are not JSON (a node that does not build that
 *   object): the words, unless they are a page.
 * - Anything else: a plain line.
 * These pages are served as they are written and import no library, so this
 * is not common-lib's reader (refusal.ts, `failedAnswer`); the test holds the
 * two to the same words (test/words.test.mjs).
 */
export const failedWords = (status, body) => {
    const text = typeof body === "string" ? body.trim() : "";
    let said;
    try {
        said = JSON.parse(text);
    } catch {
        return status === 500 && text && text.length <= 500 && !text.includes("<") ? { words: text } : { words: PLAIN };
    }
    if (typeof said !== "object" || said === null) return { words: PLAIN };
    if (typeof said.error === "string") return { words: said.error || PLAIN, code: said.code };
    if (status === 500 && (said.cause === "service" || said.cause === "node") && typeof said.text === "string" && said.text.trim()) return { words: said.text };
    return { words: PLAIN, code: said.code };
};

/** A request of this host, answered in JSON. Throws with the service's words (of a run that failed, the refusal's), or plain ones. */
export const api = async (path, body) => {
    let reply;
    try {
        reply = await fetch(path, {
            method: body === undefined ? "GET" : "POST",
            headers: body === undefined ? {} : { "Content-Type": "application/json" },
            body: body === undefined ? undefined : JSON.stringify(body),
            cache: "no-store",
            credentials: "same-origin",
        });
    } catch {
        throw new Error("Could not reach the network. Try again.");
    }
    const answer = await reply.text().catch(() => "");
    if (!reply.ok) {
        const failed = failedWords(reply.status, answer);
        throw Object.assign(new Error(failed.words), { status: reply.status, code: failed.code });
    }
    try {
        return JSON.parse(answer);
    } catch {
        // Not JSON: only the status says anything.
        return {};
    }
};

export const notice = (text) => {
    $("notice").textContent = text ?? "";
    $("notice").hidden = !text;
};

/** Back to the app the visitor came from, without an account. */
export const appAddress = (app, path) => `${location.protocol}//${app}.${root}${path}`;

/** The network's sign-in page, for somebody who has an account: on to the app the visitor came from, where there is one. */
export const signInAddress = (app, path) => `${location.protocol}//supervisor.${root}/sign-in.html${app ? `?${new URLSearchParams({ app, path })}` : ""}`;

// ------------------------------------------------ what the pages say
//
// Nothing below touches the page.

/**
 * WHETHER THIS HOST CREATES ACCOUNTS NOW, from what it answered at `/status`:
 * it says it is inviting (`open`), and it offers at least one way to show
 * that a visitor is a person. A node of the network whose operator has not
 * opened sign-up there says `{"open": false, "providers": []}`: its page
 * offers no account, in the heading as in the buttons. Anything that is not
 * plainly a yes is a no.
 */
export const createsAccounts = (status) =>
    typeof status === "object" &&
    status !== null &&
    status.open === true &&
    Array.isArray(status.providers) &&
    status.providers.some((provider) => typeof provider?.name === "string" && typeof provider.label === "string");

/**
 * The sentence where this host is not making accounts now, whatever its
 * reason. It says what a person can do, and nothing of how accounts are
 * made. `network` is the network's name as the page has it. WORD FOR WORD
 * the sign-in page's (packages/user/Supervisor/ui/src/sign-in/new-here.ts,
 * `closedWords`): these pages import no library, so the test holds the two
 * to the same words (test/words.test.mjs).
 */
const closedWords = (network) => `To get an account on ${network}, ask its administrator.`;

/**
 * What the page says where it creates none: the heading, and under it the
 * sentence that says whom to ask (`closedWords`).
 */
export const noAccountsWords = (network) => ({
    title: "This host does not create accounts",
    lede: closedWords(network),
});

/** The line under the heading: whose sign-up service this is, by the node's host. */
export const hostLine = (host) => `The sign-up service of ${host}`;

/** Why the provider sent the visitor back without a sign-in (`provider_error` in the address). */
export const providerErrorWords = (code) =>
    ({
        cancelled: "The sign-in was cancelled.",
        timeout: "That sign-in took too long. Try again.",
        refused: "The sign-in provider refused this request. The operator's provider settings may be wrong.",
        "has-account": 'That sign-in has an account already. Log in with its username. If its passkey is gone, enter the username and choose "Recover it".',
        "other-browser": "This sign-up was started in another browser; start again here.",
    })[typeof code === "string" && PROVIDER_CODES.includes(code) ? code : ""] ?? "That sign-in did not complete. Try again.";

const PROVIDER_CODES = ["cancelled", "timeout", "refused", "has-account", "other-browser"];

/**
 * Why a sign-up could not be begun, by the status of the answer; the service's own words where it has no plain ones.
 * 403: the host stopped making accounts after this page asked it: the same sentence as where it makes none.
 */
export const beginErrorWords = (status, said, network) =>
    ({
        403: closedWords(network),
        404: "That way of signing up is no longer offered here. Reload this page to see the ways that are.",
    })[[403, 404].includes(status) ? status : 0] ?? (typeof said === "string" && said ? said : "Something went wrong. Try again.");

const INVITE_CODES = ["ticket-unknown", "ticket-expired", "other-browser", "not-verified", "has-account", "closed", "limit-day", "limit-total", "limit-identity", "not-confirmed"];

/**
 * Why the invitation was not made. The service says it in words a page can
 * show (`{"error": words, "code"}`), and they are shown as they are for the
 * codes this page knows: a limit the operator set, an identity that has its
 * account, a network that did not confirm in time. Anything else: a plain line.
 */
export const inviteErrorWords = (code, said, network) => {
    if (code === "other-browser") return providerErrorWords("other-browser");
    if (code === "ticket-unknown" || code === "ticket-expired") return "This sign-up ran out of time. Start again.";
    if (typeof code === "string" && INVITE_CODES.includes(code) && typeof said === "string" && said) return said;
    if (code === undefined && typeof said === "string" && /^Could not reach/.test(said)) return said;
    return `${network} could not make your invitation. Try again.`;
};
