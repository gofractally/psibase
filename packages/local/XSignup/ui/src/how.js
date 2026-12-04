// THE FIRST PAGE OF A SIGN-UP: the ways this node offers (gofractally/
// psibase#2390). Reached as `/?app=<app>&path=<page in the app>` from an
// app's entering page or from the sign-in page.
//
// It asks this host two things:
//
//   GET  /status                      which ways there are, and whether the
//                                     node is creating accounts at all
//   POST /begin {provider, app, path} the visitor chose one. The service makes
//                                     the ticket for this sign-up and answers
//                                     { ticket, url }: `url` is the provider's
//                                     page, or null for a provider that has
//                                     none (it answered at once).
//
// The provider sends the visitor back to this host, which sends them to
// `/name?ticket=<ticket>`; a provider with no page is skipped and this page
// goes there itself. The ticket is the service's own name for this sign-up:
// it is in the address of this host's pages and the vault's page only, and
// the pages send no referrer.
import { $, api, appAddress, appName, localPath, notice, rootName } from "./common.js";

const query = new URLSearchParams(location.search);
const app = appName(query.get("app"));
const path = localPath(query.get("path"));

const start = async () => {
    $("host").textContent = `${location.hostname} · the sign-up service of ${rootName}`;
    if (!app) {
        $("lede").textContent = "This page is reached from an app, when you choose to create an account.";
        $("leave").hidden = true;
        return;
    }
    $("leave").href = appAddress(app, path);
    const providerError = query.get("provider_error");
    if (providerError) {
        history.replaceState(null, "", `/?${new URLSearchParams({ app, path })}`);
        notice(providerError === "cancelled" ? "The sign-in was cancelled." : providerError === "has-account" ? "That sign-in has an account already. Log in with its username. If its passkey is gone, enter the username and choose \"Recover it\"." : "That sign-in took too long. Try again.");
    }
    let status;
    try {
        status = await api("/status");
    } catch (e) {
        return notice(e.message);
    }
    if (!status.open || !Array.isArray(status.providers) || status.providers.length === 0) {
        $("lede").textContent = `${rootName} isn't creating new accounts right now.`;
        return;
    }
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
                const begun = await api("/begin", { provider: provider.name, app, path });
                if (typeof begun.ticket !== "string") throw new Error("Something went wrong. Try again.");
                // (In place of this page: Back from the provider or the name is not to begin a second sign-up.)
                location.replace(typeof begun.url === "string" && begun.url ? begun.url : `/name?${new URLSearchParams({ ticket: begun.ticket })}`);
            } catch (e) {
                for (const each of $("providers").querySelectorAll("button")) each.disabled = false;
                notice(e.message);
            }
        };
        $("providers").append(button);
    }
};

void start();
