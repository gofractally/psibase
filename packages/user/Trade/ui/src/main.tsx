import { createRoot } from "react-dom/client";

const root = createRoot(document.getElementById("root")!);

// `vite build --mode mock` (and `vite --mode mock`) runs the page over
// the test double of the service, with no supervisor and no chain: for
// development and for the measurements. The ordinary build has none of it.
if (import.meta.env.MODE === "mock") {
    void import("./mock/main").then(({ start }) => start(root));
} else {
    void import("./real").then(({ Real }) => root.render(<Real />));
}
