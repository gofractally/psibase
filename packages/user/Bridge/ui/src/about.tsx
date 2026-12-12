// WHAT THE BRIDGE SAYS OF A TOKEN: the page the wallet links as "the
// issuer's terms for this token" (`/token/<number or symbol>/terms` on the
// issuer's own site; for a bridge token the issuer is the bridge).
//
// It says only what this chain holds or has proven, as the plugin's
// `about` answers it; what is not known here is said as "not known here".
// A chain is shown as everywhere on the bridge's pages: the name it has
// proven and the provider it is reached at, never its id.
import { useEffect, useState } from "react";

import { ChainName } from "@/components/chain-name";

import type { About, BridgePlugin } from "@/lib/plugin";
import {
    ABOUT_COULD_NOT_BE_READ,
    ABOUT_OPEN,
    BRIDGE_TITLE,
    NO_SUCH_TOKEN,
    aboutBack,
    aboutHere,
    aboutIssuerThere,
    aboutNotBridged,
    aboutPowers,
    aboutSameName,
    aboutStandsFor,
    aboutSymbolThere,
    aboutTitle,
} from "@/lib/words";

/** The token the address names: `/token/<name>/terms`. Null: another address. */
export const aboutToken = (pathname: string): string | null => {
    const found = /^\/token\/([A-Za-z0-9%#-]{1,40})\/terms\/?$/.exec(pathname);
    if (!found) return null;
    try {
        return decodeURIComponent(found[1]);
    } catch {
        return null;
    }
};

export const AboutPage = ({ plugin, token }: { plugin: BridgePlugin; token: string }) => {
    const [about, setAbout] = useState<About | null>(null);
    const [failed, setFailed] = useState("");
    const [status, setStatus] = useState(plugin.state().status);
    useEffect(() => plugin.onState((state) => setStatus(state.status)), [plugin]);
    useEffect(() => {
        if (status === "starting") return;
        let gone = false;
        plugin
            .call("about", { token })
            .then((answer) => !gone && setAbout(answer))
            .catch((error) => !gone && setFailed(String((error as Error)?.message ?? error)));
        return () => {
            gone = true;
        };
    }, [plugin, token, status]);

    return (
        <div className="min-h-dvh">
            {/* (Hidden in the dock, whose bar names the app: DOCK-APPS.md, section 10.) */}
            <header className="flex items-center gap-3 border-b px-4 py-3" data-dock-hide>
                <a href="/" className="font-semibold" data-testid="about-home">{BRIDGE_TITLE}</a>
            </header>
            <main className="mx-auto w-full max-w-3xl space-y-3 p-3 [overflow-wrap:anywhere] sm:p-6" data-testid="about" data-loaded={about || failed ? "true" : "false"}>
                {failed && <p role="alert" className="text-destructive text-sm" data-testid="about-failed">{ABOUT_COULD_NOT_BE_READ}</p>}
                {about && !about.exists && <p className="text-sm" data-testid="about-none">{NO_SUCH_TOKEN}</p>}
                {about && about.exists && !about.bridged && (
                    <>
                        <h1 className="text-xl font-semibold" data-testid="about-title">{aboutTitle(about)}</h1>
                        <p className="text-sm" data-testid="about-not-bridged">{aboutNotBridged(about)}</p>
                    </>
                )}
                {about && about.bridged && (
                    <>
                        <h1 className="text-xl font-semibold" data-testid="about-title">{aboutTitle(about)}</h1>
                        <p className="flex flex-wrap items-baseline gap-x-2 text-sm" data-testid="about-stands-for">
                            <span>{aboutStandsFor(about)}</span>
                            <ChainName chain={about.home.chain} seen={about.home} />
                        </p>
                        <p className="text-sm" data-testid="about-symbol-there">{aboutSymbolThere(about)}</p>
                        <p className="text-sm" data-testid="about-issuer-there">{aboutIssuerThere(about)}</p>
                        {aboutSameName(about) && <p className="text-sm font-medium" data-testid="about-same-name">{aboutSameName(about)}</p>}
                        <p className="text-sm" data-testid="about-here">{aboutHere(about)}</p>
                        <p className="text-sm" data-testid="about-back">{aboutBack(about)}</p>
                        <p className="text-sm" data-testid="about-powers">{aboutPowers(about)}</p>
                    </>
                )}
                {about && (
                    <p className="text-sm">
                        <a href="/" className="underline underline-offset-2" data-testid="about-open">{ABOUT_OPEN}</a>
                    </p>
                )}
            </main>
        </div>
    );
};
