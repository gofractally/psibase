// THE NAME (gofractally/psibase#2390): the provider has answered, and the
// visitor chooses what the account is called. Reached as
// `/name?ticket=<ticket>`, and again with `&su_error=<code>` when the
// vault's page could not have the account made under the name chosen.
//
// It asks this host:
//
//   POST /ticket/info {ticket}     where this sign-up stands:
//                                  { state: "verified" | "started" | "created",
//                                    handle, provider, app, path, account? }
//   GET  /check_name?name=<name>   { ok, problem }
//
// and then sends the visitor to the vault's own page, with the ticket, the
// name, this service's finalise address and one line for the visitor to
// read while the account is made. The vault makes the passkey and the keys
// and tells `/finalise` the public keys; nothing of keys is on this page.
import { $, TICKET, api, appAddress, appName, localPath, notice, providerErrorWords, root, rootName } from "./common.js";

const query = new URLSearchParams(location.search);
const ticket = query.get("ticket");

/** The provider's handle as a name could be written: lowercase, the allowed characters, a letter first. */
const nameFromHandle = (handle) =>
    String(handle ?? "")
        .toLowerCase()
        .replace(/[^a-z0-9-]/g, "")
        .replace(/^[^a-z]+/, "")
        .slice(0, 10);

/** What is wrong with the shape of a name, in plain words; nothing if it is right. */
const shapeProblem = (name) => {
    if (name.length === 0) return "8 to 10 lowercase letters, digits or hyphens, starting with a letter.";
    if (!/^[a-z]/.test(name)) return "A username starts with a letter.";
    if (!/^[a-z0-9-]+$/.test(name)) return "Use lowercase letters, digits and hyphens.";
    if (name.length < 8) return `A username is 8 to 10 characters: ${8 - name.length} more needed.`;
    if (name.length > 10) return `A username is 8 to 10 characters: ${name.length - 10} too many.`;
    if (name.endsWith("-")) return "A username cannot end with a hyphen.";
    return undefined;
};

const WHY = {
    "name-taken": "That name was taken a moment ago. Choose another.",
    "name-invalid": "That is not a name an account can have. Choose another.",
    "not-confirmed": "The network did not confirm the account in time. Try again, or choose another name.",
    unreachable: "The network could not be reached. Try again.",
    closed: `${rootName} isn't creating new accounts right now.`,
    "no-funds": "The network cannot pay for new accounts right now. Try again later.",
};

const start = async () => {
    $("host").textContent = `${location.hostname} · the sign-up service of ${rootName}`;
    if (!ticket || !TICKET.test(ticket)) {
        $("lede").textContent = "This page is reached from creating an account.";
        $("leave").hidden = true;
        return;
    }
    const why = query.get("su_error");
    if (why) history.replaceState(null, "", `/name?${new URLSearchParams({ ticket })}`);
    let info;
    try {
        info = await api("/ticket/info", { ticket });
    } catch (e) {
        // (A ticket counts only in the browser it was issued to.)
        $("lede").textContent =
            e.code === "other-browser" ? providerErrorWords("other-browser") : e.status === 404 || e.status === 410 ? "This sign-up ran out of time. Start again from the app." : e.message;
        $("leave").hidden = true;
        return;
    }
    const app = appName(info.app);
    const path = localPath(info.path);
    if (!app) {
        $("lede").textContent = "This sign-up ran out of time. Start again from the app.";
        $("leave").hidden = true;
        return;
    }
    $("leave").href = appAddress(app, path);
    // The account was made already (the page was come back to): the app takes the visitor through signing in.
    if (info.state === "created") return location.replace(appAddress(app, path));
    if (info.state !== "verified") return location.replace(`/?${new URLSearchParams({ app, path })}`);

    const from = typeof info.provider === "string" && info.provider ? ` on ${info.provider}` : "";
    $("lede").textContent =
        `You're verified as ${typeof info.handle === "string" ? info.handle : "a person"}${from}. Your username is your account on ${rootName}, in every app. ` +
        "It can't be changed later. A passkey is made for it next.";
    if (why && why !== "cancelled") notice(WHY[why] ?? "The account was not created. Try again.");

    const input = $("name");
    const button = $("create");
    const hint = $("hint");
    let ok = false;
    let seq = 0;
    let timer = 0;
    const say = (text, bad = false) => {
        hint.textContent = text;
        hint.classList.toggle("bad", bad);
    };
    const available = (name) => api(`/check_name?${new URLSearchParams({ name })}`);
    const validate = () => {
        const value = input.value;
        button.textContent = value ? `Create ${value}` : "Create account";
        button.disabled = true;
        ok = false;
        clearTimeout(timer);
        const mine = ++seq;
        const problem = shapeProblem(value);
        if (problem) return say(problem, value.length > 0);
        say("Checking…");
        timer = setTimeout(async () => {
            try {
                const reply = await available(value);
                if (mine !== seq) return;
                ok = reply.ok === true;
                say(ok ? `${value} is available.` : String(reply.problem ?? "That name can't be used."), !ok);
                button.disabled = !ok;
            } catch (e) {
                if (mine === seq) say(e.message, true);
            }
        }, 250);
    };
    input.addEventListener("input", () => {
        const cleaned = input.value.toLowerCase().replace(/[^a-z0-9-]/g, "");
        if (cleaned !== input.value) input.value = cleaned;
        validate();
    });
    $("form").addEventListener("submit", async (event) => {
        event.preventDefault();
        const name = input.value;
        if (!ok || shapeProblem(name)) return;
        button.disabled = true;
        notice();
        try {
            // Asked again now: a passkey is not made for a name somebody took while this page was open.
            const reply = await available(name);
            if (reply.ok !== true) {
                notice(`${name} can't be used: ${reply.problem ?? "choose another name."}`);
                return validate();
            }
        } catch (e) {
            notice(e.message);
            return validate();
        }
        const back = `${location.origin}/name?${new URLSearchParams({ ticket })}`;
        // (In place of this page: Back from the app is not to land in the middle of a sign-up.)
        location.replace(
            `${location.protocol}//vault.${root}/passkey.html?${new URLSearchParams({
                do: "signup",
                account: name,
                app,
                path,
                ticket,
                tell: `${location.origin}/finalise`,
                return: back,
            })}`,
        );
    });
    if (!input.value && why !== "name-taken" && why !== "name-invalid") input.value = nameFromHandle(info.handle);
    $("form").hidden = false;
    validate();
    input.focus();
};

void start();
