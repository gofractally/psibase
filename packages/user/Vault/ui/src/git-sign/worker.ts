import { gitDecision } from "../keystore";
import { setPlace } from "../place";

// No app-facing messages. The private worker is created on a trusted click.
self.onmessage = async ({ data }) => {
    try {
        setPlace(data.place);
        self.postMessage({
            ok: true,
            value: await gitDecision(data.request, data.epochs),
        });
    } catch {
        self.postMessage({ ok: false, code: "git-unavailable" });
    }
};
