import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { createRoot } from "react-dom/client";

import { App } from "./app";
import "./app.css";

// (A failed answer is shown, with a way to ask again: it is not asked again behind the person's back.)
const queries = new QueryClient({ defaultOptions: { queries: { retry: false, refetchOnWindowFocus: false } } });

createRoot(document.getElementById("root")!).render(
    <QueryClientProvider client={queries}>
        <App />
    </QueryClientProvider>,
);
