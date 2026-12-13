// SETTINGS: where the mail is kept, what is added under what the person writes, the two timers, the rules.
import { ArrowLeft, Trash2 } from "lucide-react";
import { useEffect, useState } from "react";

import { BodyField, LineField, Tick } from "@/components/fields";
import { sizeOf, span } from "@/lib/format";
import { askLeave, browserDevice } from "@/lib/notify";
import { ms, type RuleView, type Settings as Kept, type Space } from "@/plugin";
import { useMail } from "@/use-mail";

const SPANS = [3600, 86400, 7 * 86400, 30 * 86400, 90 * 86400, 365 * 86400];
const FIELDS: [string, string][] = [
    ["from", "is from"],
    ["to", "is to"],
    ["subject", "has in its subject"],
    ["body", "has in its text"],
    ["has-attachment", "has a file"],
];
const ACTIONS: [string, string][] = [
    ["label", "give it the label"],
    ["star", "star it"],
    ["archive", "skip the inbox"],
    ["read", "mark it as read"],
    ["trash", "move it to the trash"],
    ["spam", "treat it as spam"],
];

export const Settings = ({ onSaved }: { onSaved: (settings: Kept) => void }) => {
    const { plugin, go, run, settings, folders, ownTab, openFiles } = useMail();
    const [space, setSpace] = useState<Space | null>(null);
    useEffect(() => void plugin.call("space", {}).then(setSpace, () => undefined), [plugin]);
    const [draft, setDraft] = useState<Kept>(settings);
    const [rules, setRules] = useState<RuleView[]>([]);
    const [rule, setRule] = useState<RuleView>({ n: 0, field: "from", contains: "", action: "label", label: "" });
    useEffect(() => setDraft(settings), [settings]);
    const readRules = () => void plugin.call("rules", {}).then(setRules, () => undefined);
    useEffect(readRules, [plugin]);

    /** Why the settings are on this device only (the plugin's words); empty: they are in the account's Files. */
    const [note, setNote] = useState("");
    const readNote = () => void plugin.call("settings_note", {}).then(setNote, () => undefined);
    useEffect(readNote, [plugin]);
    const keep = (part: Partial<Kept>) => {
        const next = { ...draft, ...part };
        setDraft(next);
        void run(plugin.call("set_settings", { settings: next }), "Saved").then((ok) => (ok && onSaved(next), readNote()));
    };
    /** Whether this device may show notices of its own (a tab or window of ChainMail's own; a framed page has none to give). */
    const [leave, setLeave] = useState(() => browserDevice(ownTab).leave());
    const labels = folders.filter((f) => f.label);
    /** A browser tab that is not an installed app: the browser may clear what it keeps. */
    const plainTab = ownTab && typeof window.matchMedia === "function" && !window.matchMedia("(display-mode: standalone)").matches;

    return (
        <section className="settings" aria-label="Settings">
            <header className="tools">
                <button type="button" className="icon" aria-label="Back to the mail" onClick={() => go({ at: "list", folder: "inbox", query: "" })}>
                    <ArrowLeft size={20} />
                </button>
                <h1>Settings</h1>
            </header>
            <div className="sheet">
                {note !== "" && (
                    <p className="hint" role="status" data-settings-note>
                        {note}
                    </p>
                )}
                <h2>Where your mail is kept</h2>
                <label className="choice">
                    <Tick words="Leave mail on the network until it disappears" checked={draft.keep_network} onChange={(event) => keep({ keep_network: event.target.checked })} />
                    <span>
                        <b>Leave it on the network until it disappears</b>
                        <small>Every device you sign in on can fetch it until the date its sender gave it. Off: it is removed from the network as soon as this device has it, which costs you one small transaction each time.</small>
                    </span>
                </label>
                <label className="choice">
                    <Tick words="Download mail to this device" checked={draft.keep_device} onChange={(event) => keep({ keep_device: event.target.checked })} />
                    <span>
                        <b>Download to this device</b>
                        <small>
                            Kept sealed on this device, so it opens at once and can be searched.
                            {plainTab && " A browser may clear what a page keeps when space runs low: add ChainMail to your home screen or dock, and the browser keeps its data like an app's."}
                        </small>
                    </span>
                </label>

                <h2>Room for files you attach</h2>
                <div className="space">
                    {space === null ? (
                        <p className="hint">Looking…</p>
                    ) : space.granted ? (
                        <>
                            <p>
                                <b>{sizeOf(ms(space.used))}</b> used of the <b>{sizeOf(ms(space.quota))}</b> of your Files that you let ChainMail use.
                            </p>
                            <progress max={Math.max(1, ms(space.quota))} value={Math.min(ms(space.used), ms(space.quota))} aria-label="How much of that room is used" />
                        </>
                    ) : (
                        <p>ChainMail keeps nothing in your Files yet. The first time you attach a file, Files asks you how much room it may use.</p>
                    )}
                    <p className="hint">Files you attach are sealed and kept in your own Files until the message disappears. You decide how much room they may take.</p>
                    <button type="button" className="quiet" onClick={openFiles}>
                        Change it in Files
                    </button>
                </div>
                <h2>What you send</h2>
                <label className="pick">
                    <span>Messages you send disappear after</span>
                    <select value={draft.ttl_s} onChange={(event) => keep({ ttl_s: Number(event.target.value) })}>
                        {SPANS.map((s) => (
                            <option key={s} value={s}>
                                {span(s)}
                            </option>
                        ))}
                    </select>
                </label>
                <p className="hint">You can choose another time for any one message as you write it. After that date nobody keeps a copy: not the network, not the people you wrote to.</p>
                <label className="choice">
                    <Tick words="Hide message length" checked={draft.hide_length} onChange={(event) => keep({ hide_length: event.target.checked })} />
                    <span>
                        <b>Hide message length</b>
                        <small>
                            What you send is sealed, and then filled out to one of a few lengths, so nobody reading the network can tell a short note from a longer one. The filling is kept on the network and you pay for it: up to about 500 units of fuel on an ordinary message (a short note cost 2,136 units instead
                            of 1,857 when we measured), and at most 6% more on a long message or on the last megabyte of a file you attach. Off: nothing is added, and anyone reading the network can see how long each message and file is once compressed. Never what it says. Mail that goes straight from your
                            device to theirs is always filled out: that costs nothing.
                        </small>
                    </span>
                </label>
                <h3>Signature</h3>
                <BodyField words="Added under what you write" className="signature" value={draft.signature} maxLength={2000} onChange={(event) => setDraft({ ...draft, signature: event.target.value })} onBlur={() => draft.signature !== settings.signature && keep({})} />

                <h2>What you receive</h2>
                <label className="pick">
                    <span>Delete a message after I have read it</span>
                    <select value={draft.read_timer_s} onChange={(event) => keep({ read_timer_s: Number(event.target.value) })}>
                        <option value={0}>Never</option>
                        {SPANS.map((s) => (
                            <option key={s} value={s}>
                                {span(s)} later
                            </option>
                        ))}
                    </select>
                </label>
                <p className="hint">This is yours alone: the people who write to you are not told, and their copies are not touched.</p>
                <label className="pick">
                    <span>Tell me about new mail</span>
                    <select value={draft.notify} onChange={(event) => keep({ notify: event.target.value as Kept["notify"] })}>
                        <option value="inbox">That reaches the inbox</option>
                        <option value="all">All of it</option>
                        <option value="none">Never</option>
                    </select>
                </label>
                {draft.notify !== "none" && (
                    <p className="hint" data-notices={leave}>
                        {leave === "granted" && "While ChainMail is open you are told in the page; when its window is behind another, this device shows a notice."}
                        {leave === "denied" && "While ChainMail is open you are told in the page. This device's notices are turned off for ChainMail in the browser's own settings."}
                        {leave === "default" && (
                            <>
                                While ChainMail is open you are told in the page.{" "}
                                <button type="button" className="quiet" onClick={() => void askLeave().then(setLeave)}>
                                    Let this device show a notice too
                                </button>
                            </>
                        )}
                        {leave === "no" && "You are told in the page while ChainMail is the app shown. A notice while another app is in front is the dock's to give, and it has none yet."}
                    </p>
                )}

                <h2>Rules</h2>
                <p className="hint">A rule looks at each new message as it arrives.</p>
                <ul className="rules">
                    {rules.map((r) => (
                        <li key={r.n} data-rule={r.n}>
                            <span>
                                Mail that {FIELDS.find(([id]) => id === r.field)?.[1]} {r.field !== "has-attachment" && <b>“{r.contains}”</b>}: {ACTIONS.find(([id]) => id === r.action)?.[1]} {r.action === "label" && <i className="label">{r.label}</i>}
                            </span>
                            <button type="button" className="icon" aria-label="Remove this rule" onClick={() => void run(plugin.call("rule_remove", { n: r.n })).then(readRules)}>
                                <Trash2 size={16} />
                            </button>
                        </li>
                    ))}
                </ul>
                <div className="rule-new">
                    <span>Mail that</span>
                    <select value={rule.field} onChange={(event) => setRule({ ...rule, field: event.target.value })} aria-label="What the rule looks at">
                        {FIELDS.map(([id, words]) => (
                            <option key={id} value={id}>
                                {words}
                            </option>
                        ))}
                    </select>
                    {rule.field !== "has-attachment" && <LineField words="these words" value={rule.contains} maxLength={120} onChange={(event) => setRule({ ...rule, contains: event.target.value })} />}
                    <select value={rule.action} onChange={(event) => setRule({ ...rule, action: event.target.value })} aria-label="What the rule does">
                        {ACTIONS.map(([id, words]) => (
                            <option key={id} value={id}>
                                {words}
                            </option>
                        ))}
                    </select>
                    {rule.action === "label" && <LineField words="label" value={rule.label} maxLength={48} onChange={(event) => setRule({ ...rule, label: event.target.value })} />}
                    <button type="button" className="primary" onClick={() => void run(plugin.call("rule_add", { rule }), "Rule added").then((ok) => ok && (readRules(), setRule({ ...rule, contains: "", label: "" })))}>
                        Add the rule
                    </button>
                </div>

                <h2>Labels</h2>
                {labels.length === 0 && <p className="hint">No labels yet. Make one from the list of folders.</p>}
                <ul className="rules">
                    {labels.map((f) => (
                        <li key={f.id}>
                            <span>
                                <i className="label">{f.name}</i> {f.total} {f.total === 1 ? "thread" : "threads"}
                            </span>
                            <button type="button" className="icon" aria-label={`Remove the label ${f.name}`} onClick={() => void run(plugin.call("label_delete", { name: f.name }), "Label removed: the mail that had it is untouched")}>
                                <Trash2 size={16} />
                            </button>
                        </li>
                    ))}
                </ul>

                <h2>Keys on the keyboard</h2>
                <p className="keys">
                    <kbd>c</kbd> write · <kbd>/</kbd> search · <kbd>j</kbd> <kbd>k</kbd> down and up · <kbd>o</kbd> open · <kbd>u</kbd> back to the list · <kbd>x</kbd> choose · <kbd>s</kbd> star · <kbd>e</kbd> archive · <kbd>#</kbd> trash · <kbd>!</kbd> spam · <kbd>r</kbd> reply · <kbd>a</kbd> reply to all · <kbd>f</kbd> forward ·{" "}
                    <kbd>g</kbd> then <kbd>i</kbd> inbox, <kbd>s</kbd> starred, <kbd>t</kbd> sent, <kbd>d</kbd> drafts
                </p>
            </div>
        </section>
    );
};
