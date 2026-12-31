// Safety: this import stays first. Loading it says the page's hello to Home, which shows a framed page only after it.
import { clientPlugin, dock, onlyInHome } from "@psibase/common-lib";

import { createRoot } from "react-dom/client";

import type { HomeHooks, Methods, ProducersPlugin } from "@/lib/plugin";

import { ThemeProvider } from "@shared/components/theme-provider";
import "@shared/styles/globals.css";

import { App } from "./app";

const start = () => {
    const plugin = clientPlugin<Methods>() as unknown as ProducersPlugin;
    const home: HomeHooks = {
        askSignIn: () => dock.round("sign-in"),
        onPlace: (handler) => {
            dock.onRoute(handler);
            return () => dock.onRoute(() => undefined);
        },
    };
    createRoot(document.getElementById("root")!).render(
        <ThemeProvider defaultTheme="system" storageKey="vite-ui-theme">
            <App plugin={plugin} home={home} />
        </ThemeProvider>,
    );
};

// Safety: outside Home's frame nothing of the page runs.
if (!onlyInHome()) start();
