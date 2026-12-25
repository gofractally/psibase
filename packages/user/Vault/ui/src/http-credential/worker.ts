// A private worker created only by the Vault confirmation document. No
// key-store command can approve a request or submit a credential.
import { VaultError } from "../core";
import { credentialDecision } from "../keystore";
import { setPlace } from "../place";

self.onmessage = async ({ data }) => {
    try {
        setPlace(data.place);
        const result = await credentialDecision(data.request, data.epochs);
        self.postMessage({ result });
    } catch (e) {
        const message =
            e instanceof VaultError && e.code === "invalid-input"
                ? e.message
                : e instanceof VaultError && (e.code === "locked" || e.code === "no-key")
                  ? "Unlock your Vault in Home and try again."
                  : "Vault could not save this connection. Retry in Home.";
        self.postMessage({ error: message });
    }
};
