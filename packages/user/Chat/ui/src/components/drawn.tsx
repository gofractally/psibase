// WHAT ANOTHER ACCOUNT WROTE MUST NEVER TAKE THE PAGE DOWN. Every row the
// page draws from one item (a conversation, a request, a message, a line of
// the conversation's own, a call) is drawn inside one of these: where
// drawing it throws, the row says that it cannot be shown, and every other
// row stays. (What throws outside a row is the routes' `errorElement`:
// ../pages/shell.tsx `Broken`.)
import { Component, type ReactNode } from "react";

type Props = {
    /** What the row is drawn from. Another one (the plugin said it again) is tried again. */
    of: unknown;
    /** What is drawn in the row's place where it cannot be drawn. */
    instead: ReactNode;
    children: ReactNode;
};
type State = { of: unknown; failed: boolean };

export class Drawn extends Component<Props, State> {
    state: State = { of: this.props.of, failed: false };
    static getDerivedStateFromProps(props: Props, state: State): State | null {
        return props.of === state.of ? null : { of: props.of, failed: false };
    }
    static getDerivedStateFromError(): Partial<State> {
        return { failed: true };
    }
    render() {
        return this.state.failed ? this.props.instead : this.props.children;
    }
}

/** A row of a thread that cannot be drawn. */
export const NoMessage = ({ id }: { id?: string }) => (
    <li className="system" data-testid="unshown" data-mid={id}>
        <span>This message cannot be shown.</span>
    </li>
);

/** A row of a list that cannot be drawn: `words` say what it is. */
export const NoRow = ({ words }: { words: string }) => (
    <li className="unshown muted" data-testid="unshown">
        {words}
    </li>
);
