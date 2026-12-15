import { QueryClientProvider } from "@tanstack/react-query";
import ReactDOM from "react-dom/client";
import { HashRouter } from "react-router-dom";

import { NewBuildLine } from "@/components/new-build-line";
import { Toaster } from "@/components/ui/toaster";

import { ThemeProvider } from "@shared/components/theme-provider";
import { queryClient } from "@shared/lib/query-client";
import "@shared/styles/globals.css";

import { AdminLoginGate } from "./admin-login/gate";
import { forgetOld, setReturned, takeReturnOnLoad } from "./lib/handover-return";
import { Routing } from "./routing";

// A RETURN FROM THE SIGN-IN PAGE with the person's keys for the producer's
// account (lib/handover-return.ts) is in the fragment, which is also where
// this page keeps its own place: it is read, and taken out of the address,
// before the router sees it.
const tabStore = (() => {
    try {
        return window.sessionStorage;
    } catch {
        return undefined;
    }
})();
if (tabStore) {
    const back = takeReturnOnLoad({ store: tabStore, now: Date.now(), location: window.location, history: window.history });
    // (The node's record of the request stays until the hand-over is
    // finished with it: pages/handover-page.tsx.)
    setReturned(back);
    // (Keys that came back are kept ten minutes at most, whether or not the page is loaded again in that time.)
    window.setInterval(() => forgetOld(tabStore, Date.now()), 30_000);
}

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
    <QueryClientProvider client={queryClient}>
        <ThemeProvider defaultTheme="dark" storageKey="vite-ui-theme">
            <Toaster />
            <NewBuildLine />
            {/* Before any of the admin pages, and so before any of their requests (admin-login/gate.tsx). */}
            <AdminLoginGate>
                <HashRouter>
                    <Routing />
                </HashRouter>
            </AdminLoginGate>
        </ThemeProvider>
    </QueryClientProvider>,
);
