// THE FIRST PAGE OF A SIGN-UP: the ways this node offers (gofractally/
// psibase#2390), and what it gives (gofractally/psibase#2532). Reached as
// `/`, or as `/?app=<app>&path=<page in the app>` from an app's entering
// page or from the sign-in page: the app is where "Not now" goes back to,
// and nothing else.
//
// WHERE THE VISITOR WAS GOING comes as `next=<app>/<page in the app>`, one
// percent-encoded value of this page's query (the app's account name, `/`,
// the page: `next=chat%2Froom%2F5%3Fthread%3D2`). This page reads it out of
// the address once and gives it to `/begin`, which keeps it with the ticket
// or, when it has not that shape, drops it and says nothing. It is what the
// new account's arrival at Home carries on (`&next=`), for Home to open
// after its welcome. This page never goes there.
//
// A NEW ACCOUNT ENTERS BY AN INVITE. This node makes one, as an account its
// operator controls, for a visitor one of these ways vouches for; the
// visitor then accepts it as any invite is accepted.
//
// It asks this host two things:
//
//   GET  /status            which ways there are, whether the node is
//                           inviting at all, who invites and what the
//                           invite carries. A host that is not inviting
//                           (`createsAccounts`, common.js) gets a page that
//                           says it creates no accounts: no heading, step
//                           or button offers one
//   POST /begin {provider, next}
//                           the visitor chose one. The service makes the
//                           ticket for this sign-up and answers
//                           { ticket, url }: `url` is the provider's page,
//                           or null for a provider that has none (it
//                           answered at once).
//
import { $, api, appAddress, appName, beginErrorWords, createsAccounts, hostLine, localPath, noAccountsWords, notice, providerErrorWords, root, rootName, showUnsupported, signInAddress, supportsAccount, TICKET } from "./common.js";
import { finishSignup } from "./ready.js";

const query = new URLSearchParams(location.search);
const app = appName(query.get("app"));
const path = localPath(query.get("path"));
// (Longer than the service takes it is not sent: the request is to be answered whatever a link says.)
const next = ((value) => (typeof value === "string" && value && new TextEncoder().encode(value).length <= 512 ? value : undefined))(query.get("next"));

/** What an invite from this node carries, in words; nothing where the node does not say. */
const offered = (status) => {
    const unit = typeof status.unit === "string" && status.unit ? ` ${status.unit}` : "";
    const amount = (value) => (typeof value === "string" && /^[0-9]+(\.[0-9]+)?$/.test(value) && !/^0+(\.0+)?$/.test(value) ? `${value}${unit}` : "");
    const parts = [amount(status.gift) && `${amount(status.gift)} as a welcome gift`, amount(status.fuel) && `${amount(status.fuel)} of fuel to get started`].filter(Boolean);
    const who = typeof status.inviter === "string" && status.inviter ? `@${status.inviter}` : rootName;
    return parts.length ? `${who} invites you, with ${parts.join(" and ")}.` : `${who} invites you.`;
};

const start = async () => {
    $("host").textContent = hostLine(rootName);
    // Why the provider sent the visitor back, if it did.
    const providerError = query.get("provider_error");
    if (providerError !== null) {
        const kept = new URLSearchParams(app ? { app, path } : {});
        if (next !== undefined) kept.set("next", next);
        history.replaceState(null, "", `/${kept.size ? `?${kept}` : ""}`);
        notice(providerErrorWords(providerError));
    }
    // "Not now": back to the app the visitor came from, or to the network.
    $("leave").href = app ? appAddress(app, path) : `${location.protocol}//${root}/`;
    if (!supportsAccount()) return showUnsupported();
    let status;
    try {
        status = await api("/status");
    } catch (e) {
        document.title = $("title").textContent = "Could not check sign-up";
        $("again").hidden = false;
        $("again").onclick = () => location.reload();
        return notice(e.message);
    }
    if (!createsAccounts(status)) {
        // THIS HOST CREATES NO ACCOUNT, and the whole page says so: its
        // heading and its title, not only the missing buttons, and under
        // them whom to ask, in the sign-in page's own sentence. The
        // network's name in it is this page's own host without its first
        // label and its port (`rootName`), put on the page as text. What
        // is true here is offered: the way to log in, and the way back.
        const words = noAccountsWords(rootName);
        document.title = words.title;
        $("title").textContent = words.title;
        $("lede").textContent = words.lede;
        $("login").href = signInAddress(app, path);
        $("login-row").hidden = false;
        $("leave").textContent = "Back";
        return;
    }
    document.title = "Create an account";
    $("title").textContent = "Create an account";
    $("lede").textContent = `An account on ${rootName} works in every app. ${offered(status)}`;
    for (const provider of status.providers) {
        if (typeof provider?.name !== "string" || typeof provider.label !== "string") continue;
        const button = document.createElement("button");
        button.className = "primary";
        button.textContent = provider.name === "dev" ? provider.label : `Continue with ${provider.label}`;
        button.dataset.provider = provider.name;
        button.onclick = async () => {
            notice();
            for (const each of $("providers").querySelectorAll("button")) each.disabled = true;
            button.setAttribute("aria-busy", "true");
            try {
                const begun = await api("/begin", next === undefined ? { provider: provider.name } : { provider: provider.name, next });
                if (typeof begun.ticket !== "string" || !TICKET.test(begun.ticket)) throw new Error("Could not start sign-up. Try again.");
                if (typeof begun.url === "string" && begun.url) return location.replace(begun.url);
                const resume = `/ready?${new URLSearchParams({ ticket: begun.ticket })}`;
                try {
                    history.replaceState(null, "", resume);
                } catch {
                    return location.replace(resume);
                }
                return finishSignup(begun.ticket);
            } catch (e) {
                button.removeAttribute("aria-busy");
                for (const each of $("providers").querySelectorAll("button")) each.disabled = false;
                notice(beginErrorWords(e.status, e.message, rootName));
            }
        };
        $("providers").append(button);
    }
};

void start().finally(() => {
    $("signup").hidden = false;
});
