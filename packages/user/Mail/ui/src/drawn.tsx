// THE BOUNDARY AROUND ONE THING THAT IS DRAWN: a row of a list, the letter
// that is open. What is in a letter was chosen by somebody else, and a value
// the page cannot draw would otherwise take the whole page with it (React
// unmounts everything when a render throws and nothing catches it). Inside
// this, the one thing that cannot be drawn says so in its own place and
// everything around it stays (gofractally/psibase#2836).
//
// It is a class because React gives only classes the means to catch what a
// render throws.
import { Component, type ReactNode } from "react";

type Props = {
    /** What is drawn inside: when it is another value, drawing is tried again. */
    of: unknown;
    /** What to show in its place when it cannot be drawn; `details` is what the machinery said. */
    refused: (details: string) => ReactNode;
    children: ReactNode;
};

/** What the machinery said; null: what is inside was drawn. */
type State = { details: string | null };

export class Drawn extends Component<Props, State> {
    state: State = { details: null };

    static getDerivedStateFromError(error: unknown): State {
        return { details: error instanceof Error ? error.message : String(error) };
    }

    componentDidUpdate(before: Props) {
        // (Another value may draw where the last one did not: a refusal is of the value it was made for.)
        if (before.of !== this.props.of && this.state.details !== null) this.setState({ details: null });
    }

    // (React reports what was caught on the console itself; the page keeps it behind "Details".)
    componentDidCatch() {}

    render() {
        return this.state.details === null ? this.props.children : this.props.refused(this.state.details);
    }
}
