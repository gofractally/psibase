// The settings, drawn: whether a favor you showed somebody is recorded only against a request of yours, and,
// only where it is not so, that this network cannot record favors yet.
//
// Like the drawn screens (screens.tsx), nothing here asks anything of the plugin: the switch leaves through a
// callback, which the page's part hands to the plugin's `set_receiving`.
import { useState } from "react";

import { type Settings } from "./picture";
import { Info, Refused } from "./screens";
import { Switch } from "./ui";
import { NOT_READY, why } from "./words";

/** What "Requests only" means, in one sentence. */
export const REQUESTS_ONLY = "A favor you showed somebody is recorded only against a request of yours.";
/** What a network that cannot record favors yet can do all the same. */
export const STILL_WORKS = "Good will, favors returned and requests work.";

/**
 * THE SETTINGS as the plugin's `settings` gives them. The switch shows the setting as the picture has it: one
 * changed here and not yet said by the chain is `pending`, is marked as waiting, and rests until the chain has
 * said it. A refusal is said in the plugin's words.
 */
export function SettingsDrawn({ settings, onSetReceiving }: { settings: Settings; onSetReceiving: (requestOnly: boolean) => Promise<unknown> }) {
    const [busy, setBusy] = useState(false);
    const [failure, setFailure] = useState("");
    const set = async (on: boolean) => {
        setBusy(true);
        setFailure("");
        try {
            await onSetReceiving(on);
        } catch (error) {
            setFailure(why(error));
        } finally {
            setBusy(false);
        }
    };
    return (
        <div className="fs-settings" data-testid="settings-drawn">
            <Refused text={failure} />
            <div className="card" data-testid="setting-requests-only" data-wait={settings.pending ? "1" : "0"}>
                <Switch on={settings.requestOnly} onChange={set} label="Requests only" hint={REQUESTS_ONLY} disabled={busy || settings.pending} testid="field-requests-only" />
                {settings.pending && <small data-testid="waiting">Waiting for the chain</small>}
            </div>
            {!settings.routingReady && (
                <div className="fs-head" data-testid="not-ready">
                    <span className="quiet">{NOT_READY}.</span>
                    <Info label="What works on this network">{STILL_WORKS}</Info>
                </div>
            )}
        </div>
    );
}
