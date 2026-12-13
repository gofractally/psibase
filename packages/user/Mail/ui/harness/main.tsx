// The page over a played plugin. `?dark` : the dark palette; `?own` : as the top of a tab; `?keys=no-roots|other-passkey`.
// The place is the hash's (`#/t/<thread>`), copied to the address before the page reads it.
import { createRoot } from "react-dom/client";

import { App } from "../src/app";
import "../src/mail.css";
import { fakePlugin } from "../src/test/fake-plugin";

const params = new URLSearchParams(window.location.search);
if (params.has("dark")) document.documentElement.classList.add("dark");
const keys = params.get("keys");
if (window.location.hash.length > 1) window.history.replaceState(null, "", window.location.hash.slice(1));

createRoot(document.getElementById("root")!).render(
    <App plugin={fakePlugin("dana", keys === "no-roots" || keys === "other-passkey" ? keys : "ready")} ownTab={params.has("own")} openFiles={() => void (document.body.dataset.files = "opened")} onSignIn={() => undefined} every={() => () => undefined} />,
);
