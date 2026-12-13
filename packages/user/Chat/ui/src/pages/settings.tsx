// CHAT'S OWN SETTINGS: one screen, reached from the top of the list.
//
// "HIDE MESSAGE LENGTH" (on until the person says otherwise): what this
// account keeps ON THE CHAIN (every message that goes by the mailbox) is
// filled up to one of a few sizes before it is sealed, so that its length
// says nothing; off, it takes only the room it needs, which costs less
// fuel and shows its length (never what it says). What goes device to
// device is always filled up. The label is ChainMail's, for the same
// setting; the plugin does all of it (../plugin.ts `Settings`).
//
// WHERE IT IS KEPT: on this device at once, and as one sealed file in the
// account's Files so that the account's other devices have it. SAVING
// ASKS NOTHING: where Chat has no room in Files the setting holds here and
// the screen says why, with the one button that asks Files (its own
// question) or leads there.
import { ArrowLeft } from "lucide-react";
import { useEffect, useState } from "react";
import { Link } from "react-router-dom";

import { useChat } from "@/hooks/use-chat";
import { REACH_SAID, REACH_TITLE, RING_SAID, useReach } from "@/pages/list";
import { type Settings, type Space, why } from "@/plugin";

export const HIDE_LABEL = "Hide message length";
export const HIDE_ON = "Messages kept on the chain are filled up to a few fixed sizes, so nobody can tell their length. Costs a little more fuel.";
export const HIDE_OFF = "Messages kept on the chain take only the room they need. Their length can be seen; never what they say.";
export const HIDE_ALWAYS = "Messages that go straight from your device to theirs are always filled up: that costs nothing.";

/** A failure of the plugin's own kinds (`files-full`, `files-declined`, `files-asked`): the kind and its sentence. */
export const filesFailure = (error: unknown): { kind: string; sentence: string } => {
    const said = why(error);
    const found = /^(files-full|files-declined|files-asked): (.*)$/s.exec(said);
    return found ? { kind: found[1], sentence: found[2] } : { kind: "", sentence: said };
};

export const SettingsPage = () => {
    const { plugin, openFiles } = useChat();
    const [settings, setSettings] = useState<Settings | null>(null);
    /** Why the settings are on this device only (the plugin's words); "": they are in the account's Files. */
    const [note, setNote] = useState("");
    const [space, setSpace] = useState<Space | null>(null);
    const [error, setError] = useState("");
    const [busy, setBusy] = useState(false);

    const read = () => {
        void plugin.call("settings_note", {}).then(setNote, () => undefined);
        void plugin.call("space", {}).then(setSpace, () => undefined);
    };
    useEffect(() => {
        let shown = true;
        void plugin.call("settings", {}).then(
            (now) => shown && setSettings(now),
            (e) => shown && setError(why(e)),
        );
        read();
        return () => {
            shown = false;
        };
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [plugin]);

    const keep = (next: Settings) => {
        const was = settings;
        setSettings(next);
        setError("");
        setBusy(true);
        void plugin
            .call("set_settings", { settings: next })
            .then(
                () => undefined,
                (e) => {
                    setSettings(was);
                    setError(why(e));
                },
            )
            .then(() => {
                setBusy(false);
                read();
            });
    };
    /** The person asks for the settings to be kept in Files: Files puts its own question where there is no room yet. */
    const giveRoom = () => {
        setError("");
        setBusy(true);
        void plugin
            .call("files_room", {})
            .then(
                () => undefined,
                (e) => setError(filesFailure(e).sentence),
            )
            .then(() => {
                setBusy(false);
                read();
            });
    };

    const on = settings?.hide_length ?? true;
    const reach = useReach();
    return (
        <div className="sheet" data-testid="settings">
            <header className="conv-head">
                <Link to="/" className="icon-btn" aria-label="Back to the chats" data-testid="settings-back">
                    <ArrowLeft aria-hidden />
                </Link>
                <h1>Settings</h1>
            </header>
            <div className="sheet-body">
                <section className="card-section">
                    <h2 className="section">Privacy</h2>
                    <div className="card setting">
                        <span id="hide-length-label" className="setting-label">
                            {HIDE_LABEL}
                        </span>
                        <button
                            type="button"
                            role="switch"
                            className="switch"
                            aria-checked={on}
                            aria-labelledby="hide-length-label"
                            aria-describedby="hide-length-said"
                            data-testid="hide-length"
                            disabled={!settings || busy}
                            onClick={() => settings && keep({ ...settings, hide_length: !settings.hide_length })}
                        >
                            <span className="knob" aria-hidden />
                        </button>
                    </div>
                    <p id="hide-length-said" className="setting-said" data-testid="hide-length-said">
                        {on ? HIDE_ON : HIDE_OFF}
                    </p>
                    <p className="setting-said muted">{HIDE_ALWAYS}</p>
                </section>
                {reach.reached !== undefined && reach.rings !== undefined && (
                    <section className="card-section" data-testid="settings-reach" data-reached={reach.reached ? "1" : "0"} data-rings={reach.rings ? "1" : "0"}>
                        <h2 className="section">While Chat is closed</h2>
                        {reach.rings ? (
                            <p className="setting-said">You allowed Chat to ring you and to reach you while it is closed. You can turn that off in Settings, under “May ring you” and “May reach you when closed”.</p>
                        ) : (
                            <p className="setting-said">
                                {REACH_TITLE}. {reach.reached ? RING_SAID : REACH_SAID}
                            </p>
                        )}
                        <button type="button" className="btn wide" data-testid="settings-reach-open" onClick={reach.open}>
                            Open Settings
                        </button>
                    </section>
                )}
                {error && (
                    <p role="alert" className="error" data-testid="settings-error">
                        {error}
                    </p>
                )}
                {note && (
                    <section className="card-section" data-testid="settings-files">
                        <p role="status" className="setting-said" data-testid="settings-note">
                            {note}
                        </p>
                        {space?.granted ? (
                            <button type="button" className="btn wide" data-testid="files-open" onClick={openFiles}>
                                Open Files
                            </button>
                        ) : (
                            <button type="button" className="btn primary wide" data-testid="files-room" disabled={busy} onClick={giveRoom}>
                                Give Chat room in Files
                            </button>
                        )}
                    </section>
                )}
            </div>
        </div>
    );
};
