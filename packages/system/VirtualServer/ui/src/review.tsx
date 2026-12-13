// `yarn dev` (vite --mode dummy; packages/user/UI-LOOP.md): the screens under review, drawn from dummy data.
// The dummy server draws this in place of main.tsx (vite.config.mts: `review`); nothing of it is in a live build.
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { createRoot } from "react-dom/client";

import { Billing } from "./billing/billing";
import "./billing/billing.css";

const queries = new QueryClient({ defaultOptions: { queries: { retry: false, refetchOnWindowFocus: false } } });

createRoot(document.getElementById("root")!).render(
    <QueryClientProvider client={queries}>
        <Billing />
    </QueryClientProvider>,
);
