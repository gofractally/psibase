import { type ReactNode, useCallback, useEffect, useRef, useState } from "react";
import type { ClientPluginState } from "@psibase/common-lib";

import { Button, Go, Nav, Reading, Unread } from "@/components/parts";
import { decisionsQuery } from "@/generated/decisions.pql";
import { meQuery } from "@/generated/me.pql";
import { networkQuery } from "@/generated/network.pql";
import { useLiveQuery } from "@/hooks/use-live-query";
import type { Ctx, Note } from "@/lib/ctx";
import type { HomeHooks, ProducersPlugin } from "@/lib/plugin";
import { type Route, pathOf, routeOf, sectionOf } from "@/lib/routes";
import { accountOf, nothingChanged, refusalWords, why } from "@/lib/words";
import { DecisionView, Decisions, mine } from "@/views/decisions";
import { NodeView } from "@/views/node";
import { About, Done, Past, Repair } from "@/views/other";
import { Overview } from "@/views/overview";
import { ProducerView, Producers } from "@/views/producers";
import { Propose } from "@/views/propose";
import { ReleaseView, Releases, ServiceView, UpgradeView } from "@/views/releases";
import { SettingsView } from "@/views/settings";

const LINKS: { to: Route; label: string }[] = [
    { to: { view: "overview" }, label: "Overview" },
    { to: { view: "decisions" }, label: "Decisions" },
    { to: { view: "producers" }, label: "Producers" },
    { to: { view: "releases" }, label: "Releases" },
    { to: { view: "settings" }, label: "Settings" },
    { to: { view: "repair" }, label: "Repair" },
    { to: { view: "past" }, label: "Past" },
];

const TAB = "rounded-t-lg px-3 py-2 text-sm font-medium";

export const App = ({ plugin, home }: { plugin: ProducersPlugin; home: HomeHooks }) => {
    const [status, setStatus] = useState<ClientPluginState>(() => plugin.state());
    const user = status.status === "starting" ? undefined : status.user;

    const [route, setRoute] = useState<Route>(() => routeOf(window.location.pathname));
    const [note, setNote] = useState<Note>();
    const [busy, setBusy] = useState(false);
    const sending = useRef(false);

    const go = useCallback((to: Route) => {
        window.history.pushState(null, "", pathOf(to));
        setRoute(to);
        window.scrollTo(0, 0);
    }, []);

    useEffect(() => {
        const off = [
            plugin.onState(setStatus),
            plugin.onSession((state) => {
                setStatus(state);
                setNote(undefined);
            }),
            home.onPlace((path) => {
                window.history.replaceState(null, "", path);
                setRoute(routeOf(window.location.pathname));
            }),
        ];
        const back = () => setRoute(routeOf(window.location.pathname));
        window.addEventListener("popstate", back);
        return () => {
            off.forEach((stop) => stop());
            window.removeEventListener("popstate", back);
        };
    }, [plugin, home]);

    const who = user === undefined ? null : user;
    const signedOut = user === "";
    const me = useLiveQuery(plugin, "me", meQuery, signedOut ? undefined : {}, who);
    const network = useLiveQuery(plugin, "network", networkQuery, signedOut ? undefined : {}, who);
    const am = me.data?.me ?? undefined;
    const open = useLiveQuery(plugin, "decisions", decisionsQuery, am?.producer ? {} : undefined, who);

    const send = useCallback(
        (work: () => Promise<Note>, back: Route) => {
            if (sending.current) return;
            sending.current = true;
            setBusy(true);
            let came: Promise<Note>;
            try {
                came = work();
            } catch (error) {
                came = Promise.reject(error);
            }
            void came
                .catch(
                    (error): Note => ({
                        ok: false,
                        title: "Not done",
                        lines: nothingChanged(error)
                            ? [`It was refused: ${why(error)}.`, "Nothing was changed."]
                            : [`No answer came: ${why(error)}.`, "Whether it was done is not known. Look before you send it again."],
                        next: { label: "Back", to: back },
                    }),
                )
                .then((said) => {
                    sending.current = false;
                    setBusy(false);
                    setNote(said);
                    go({ view: "done" });
                });
        },
        [go],
    );

    let body: ReactNode;
    if (signedOut) {
        body = (
            <section data-testid="view-sign-in" data-view="sign-in" className="mx-auto my-10 max-w-xl text-center">
                <h1 className="text-[22px] font-semibold">Producers</h1>
                <p className="text-muted-foreground mt-2 text-sm">Sign in to see who produces this network's blocks.</p>
                <p className="mt-5">
                    <Button look="main" onPress={() => home.askSignIn()} id="sign-in">
                        Sign in
                    </Button>
                </p>
            </section>
        );
    } else if (!am || user === undefined) {
        body = me.error ? <Unread what="Producers" problem={refusalWords(me.error)} onRetry={me.retry} /> : <Reading />;
    } else {
        const c: Ctx = { plugin, user, me: am, network: network.data?.network ?? undefined, busy, go, send };
        const address = pathOf(route);
        switch (route.view) {
            case "overview":
                body = <Overview c={c} />;
                break;
            case "decisions":
                body = <Decisions c={c} />;
                break;
            case "decision":
                body = <DecisionView key={address} c={c} id={route.id} />;
                break;
            case "propose":
                body = <Propose key={address} c={c} kind={route.kind} what={route.what} />;
                break;
            case "producers":
                body = <Producers c={c} />;
                break;
            case "producer":
                body = <ProducerView key={address} c={c} account={route.account} />;
                break;
            case "node":
                body = <NodeView key={address} c={c} part={route.part} />;
                break;
            case "releases":
                body = <Releases c={c} />;
                break;
            case "release":
                body = <ReleaseView key={address} c={c} place={route.place} />;
                break;
            case "upgrade":
                body = <UpgradeView key={address} c={c} result={route.result} />;
                break;
            case "service":
                body = <ServiceView key={address} c={c} account={route.account} />;
                break;
            case "settings":
                body = <SettingsView c={c} />;
                break;
            case "repair":
                body = <Repair c={c} />;
                break;
            case "past":
                body = <Past c={c} />;
                break;
            case "done":
                body = <Done c={c} note={note} />;
                break;
            case "about":
                body = <About section={route.section} />;
                break;
        }
        if (network.error && !network.data?.network && route.view !== "about" && route.view !== "done")
            body = <Unread what="The producers" problem={refusalWords(network.error)} onRetry={network.retry} />;
    }

    const account = user ? accountOf(user) : null;
    const waiting = open.data?.decisions?.filter((decision) => !mine(decision, account)).length ?? 0;
    const section = sectionOf(route);
    return (
        <Nav.Provider value={go}>
            <div className="bg-background text-foreground flex min-h-svh flex-col">
                <header className="flex h-14 shrink-0 items-center gap-3 border-b px-4" data-dock-hide="">
                    <span className="text-base font-semibold">Producers</span>
                </header>
                {signedOut ? null : (
                    <nav className="flex flex-wrap items-end gap-0.5 border-b px-3 pt-2" data-testid="nav">
                        {LINKS.map((link) => (
                            <Go key={link.label} to={link.to} id={`nav-${link.to.view}`} className={`${TAB} ${section === link.to.view ? "bg-muted text-foreground" : "text-muted-foreground hover:text-foreground"}`}>
                                {link.label}
                                {link.to.view === "decisions" && waiting > 0 ? (
                                    <span className="bg-destructive ml-1.5 inline-block min-w-[18px] rounded-full px-1 text-center text-[11px] leading-[18px] font-bold text-white" data-testid="waiting-count">
                                        {waiting}
                                    </span>
                                ) : null}
                            </Go>
                        ))}
                        <span className="flex-1" />
                        <Go to={{ view: "about" }} id="nav-about" className={`${TAB} ${section === "about" ? "bg-muted text-foreground" : "text-muted-foreground hover:text-foreground"}`}>
                            How this works
                        </Go>
                        {user && am ? (
                            <span className="text-muted-foreground px-2 py-2 text-[13px]" data-testid="whoami">
                                @{user} · {am.producer ? "producer" : am.candidate ? "offered a node" : "signed in"}
                            </span>
                        ) : null}
                    </nav>
                )}
                <main className="min-h-0 flex-1 px-5 pt-4 pb-8" data-testid="main" data-busy={busy ? "yes" : "no"}>
                    {body}
                </main>
            </div>
        </Nav.Provider>
    );
};
