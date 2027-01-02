// THE FIRST PAGE OF A SIGN-UP: the ways this host offers
// (gofractally/psibase#2390). Reached as `/`, or as
// `/?app=<app>&path=<page in the app>` from an app's entering page or from
// the sign-in page: the app is where "Not now" goes back to, and nothing
// else.
//
// A NEW ACCOUNT ENTERS BY AN INVITATION (gofractally/psibase#2532). This
// host signs one, of the invite service its operator named, for a visitor
// one of these ways vouches for; the visitor redeems it in that service's
// app.
//
// It asks this host two things:
//
//   GET  /status            which ways there are, and whether the host is
//                           letting people in at all, with its reason where
//                           it is not (`why`). A host that is not
//                           (`createsAccounts`, common.js) gets a page that
//                           says it creates no accounts: no heading, step
//                           or button offers one
//   POST /begin {provider}  the visitor chose one. The service makes the
//                           ticket for this sign-up and answers
//                           { ticket, url }: `url` is the provider's page,
//                           or null for a provider that has none (it
//                           answered at once).
//
// The provider sends the visitor back to this host, which sends them to
// `/ready?ticket=<ticket>`; a provider with no page is skipped and this page
// goes there itself. `/ready` is no page: it sends the browser on to the
// invite service's app, or back here with `provider_error=<code>`, which
// this page says in words (`providerErrorWords`, common.js). The ticket is
// the service's own name for this sign-up: it is in the address of this
// host only, and the page sends no referrer.
import { $, api, appAddress, appName, beginErrorWords, createsAccounts, hostLine, localPath, noAccountsWords, notice, providerErrorWords, root, rootName, signInAddress, whyClosedWords } from "./common.js";

const query = new URLSearchParams(location.search);
const app = appName(query.get("app"));
const path = localPath(query.get("path"));

const start = async () => {
    $("host").textContent = hostLine(rootName);
    // Why the provider sent the visitor back, if it did.
    const providerError = query.get("provider_error");
    if (providerError !== null) {
        const kept = new URLSearchParams(app ? { app, path } : {});
        history.replaceState(null, "", `/${kept.size ? `?${kept}` : ""}`);
        notice(providerErrorWords(providerError));
    }
    // "Not now": back to the app the visitor came from, or to the network.
    $("leave").href = app ? appAddress(app, path) : `${location.protocol}//${root}/`;
    let status;
    try {
        status = await api("/status");
    } catch (e) {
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
        const why = whyClosedWords(status);
        if (why) notice(why);
        return;
    }
    document.title = "Create an account";
    $("title").textContent = "Create an account";
    $("steps").hidden = false;
    $("lede").textContent = `An account on ${rootName} works in every app. First, show that you are a person, one of these ways:`;
    for (const provider of status.providers) {
        if (typeof provider?.name !== "string" || typeof provider.label !== "string") continue;
        const button = document.createElement("button");
        button.className = "primary";
        button.textContent = provider.name === "dev" ? provider.label : `Continue with ${provider.label}`;
        button.dataset.provider = provider.name;
        button.onclick = async () => {
            notice();
            for (const each of $("providers").querySelectorAll("button")) each.disabled = true;
            try {
                const begun = await api("/begin", { provider: provider.name });
                if (typeof begun.ticket !== "string") throw new Error("Something went wrong. Try again.");
                // (In place of this page: Back from the provider or the invitation is not to begin a second sign-up.)
                location.replace(typeof begun.url === "string" && begun.url ? begun.url : `/ready?${new URLSearchParams({ ticket: begun.ticket })}`);
            } catch (e) {
                for (const each of $("providers").querySelectorAll("button")) each.disabled = false;
                notice(beginErrorWords(e.status, e.message, rootName));
            }
        };
        $("providers").append(button);
    }
};

void start();
