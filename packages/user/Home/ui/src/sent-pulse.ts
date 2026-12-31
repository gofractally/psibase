// THE PULSE ON THE ACCOUNT BUTTON: A TRANSACTION WENT OUT AS THE ACCOUNT IN USE.
//
// WHAT IT IS FOR. An app the person allowed sends without a question, and a background send has nobody at the page:
// the one thing that says, each time, that a transaction went out as this account is the button that shows the
// account. It pulses for a second (dock.css, `sent-a` and `sent-b`) and nothing else is drawn: no sentence, no
// count, no element added to the bar.
//
// WHO SAYS SO. The supervisor's frame, as it hands the transaction to the network (sent-heard.ts). Nothing else
// starts a pulse.
//
// ON THE BUTTON ITSELF, never on a child of it: the bar's draw makes the button's children anew (the picture, the
// name, a role's crumbs), and an animation on one of them would be cut or started again by any draw. The button is
// the same element from the page's load.
//
// THE STATE IS ONE ATTRIBUTE, `data-sent`: "a", "b", or absent. THE ATTRIBUTE ALONE DRAWS NOTHING: all that is seen
// is inside the keyframes it names, so an attribute left behind shows nothing.
//
// A SEND DURING A PULSE STARTS IT AGAIN, and style does it: the send sets the OTHER value, the two values name two
// keyframes of one shape, and a change of the animation's name ends the one that runs and starts the new one from
// its beginning. THE OTHER VALUE THAN THE LAST ONE SET, whether or not the attribute is still there: style may not
// have been brought up to date since the attribute came off, and to style the same name again is the animation that
// already ended, which starts nothing.
//
// NO TIMER TAKES IT DOWN, and nothing is polled. One listener hears the animation's own end and its cancel, and its
// rule is: NO ANIMATION NAMED FOR THE CURRENT VALUE IS RUNNING ON THE BUTTON, so the attribute comes off. The same
// rule is asked once right after a send sets the value: a button that is not drawn starts no animation and would
// send no event. (NOT "the event names the current value": after a, b, a the cancel of the FIRST "a" arrives while
// the value is "a" again, and would take the new pulse down.)
//
// THE SPOKEN LINE. For a person who cannot see the bar the pulse is one polite line that is not drawn, holding
// `SENT_WORDS` from the send until the pulse is over, then empty. It names no account: the word names none, and the
// account is what the button itself says. A BACKGROUND SEND PULSES AND DOES NOT SET THE LINE: it has a spoken line
// of its own when the network has answered, and nothing is said twice.
//
// NO PULSE while nobody is signed in or while this device's supervisor is entered as another account than the dock
// shows; and it comes off when the account changes (`clear`).
//
// Nothing here touches the page: the button is handed in as the few things that are done to it, so that it is tested
// without a browser.

/** The attribute on the account button. */
export const SENT_ATTR = "data-sent";
/** What the spoken line holds during a pulse. */
export const SENT_WORDS = "Transaction sent";

export type SentValue = "a" | "b";

/** The value a send sets, from the last one set: the other one, and "a" where none was. */
export const nextSent = (last: string | null | undefined): SentValue => (last === "a" ? "b" : "a");

/** The keyframes a value names (dock.css). */
export const sentKeyframes = (value: string): string => `sent-${value}`;

/** An animation as the rule reads it: its keyframes' name (a CSS animation has one) and whether it still runs. */
export type SentAnimation = { animationName?: string; playState?: string };

/**
 * Whether the pulse is over: a value is there, and no animation named for THAT value is running among `animations`
 * (the button's own, as the browser lists them). An animation that ended or was cancelled does not count.
 */
export const sentOver = (value: string | null | undefined, animations: readonly SentAnimation[]): boolean =>
    typeof value === "string" && !animations.some((a) => a.animationName === sentKeyframes(value) && a.playState !== "finished" && a.playState !== "idle");

/** Whether a send may pulse: somebody is signed in, and this device's supervisor is not entered as somebody else. */
export const mayPulse = (who: string | null | undefined, apart: boolean): boolean => !!who && !apart;

/** The account button, as far as the pulse needs it. */
export type SentOn = {
    getAttribute(name: string): string | null;
    setAttribute(name: string, value: string): void;
    removeAttribute(name: string): void;
    getAnimations(): readonly SentAnimation[];
    addEventListener(type: "animationend" | "animationcancel", listener: () => void): void;
};

export const sentPulse = (deps: {
    on: SentOn;
    /** Who is signed in, once the network has answered; null or undefined: nobody, or not known yet. */
    who(): string | null | undefined;
    /** Whether this device's supervisor is entered as another account than the dock shows. */
    apart(): boolean;
    /** The spoken line is given these words ("": none). */
    say(words: string): void;
}) => {
    const down = () => {
        deps.on.removeAttribute(SENT_ATTR);
        deps.say("");
    };
    /** The one rule, asked at the animation's end, at its cancel, and once after a send. */
    const settle = () => {
        if (sentOver(deps.on.getAttribute(SENT_ATTR), deps.on.getAnimations())) down();
    };
    deps.on.addEventListener("animationend", settle);
    deps.on.addEventListener("animationcancel", settle);
    /** The last value set, on the button still or not. */
    let last: SentValue | undefined;
    return {
        /** A transaction is handed to the network. `background`: nobody is at the page for it. */
        sent: (background = false) => {
            if (!mayPulse(deps.who(), deps.apart())) return;
            last = nextSent(last);
            deps.on.setAttribute(SENT_ATTR, last);
            if (!background) deps.say(SENT_WORDS);
            settle();
        },
        /** The account changes: what pulses is the account's before. */
        clear: down,
    };
};
