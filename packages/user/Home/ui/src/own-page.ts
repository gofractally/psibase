// A PAGE OF THE DOCK'S OWN ON THE STAGE: a `<section hidden>` in index.html, where an app's page would be. It is no
// frame and no drop-down. ONE SHAPE for each such page: something mounts its elements into the section and answers the
// way to take them down; while that way is held the page is up, and the dock's `draw` shows the section (`show`).
// (Settings: settings.ts. "New account" has this same shape: its `mount` answers the way to take it down.)

/** The way to take a mounted page down. */
export type Down = () => void;

export type OwnPage<Root> = {
    /** Whether the page is up. */
    readonly up: boolean;
    /** Puts the page up: `mount` fills the section and answers the way to take it down. One that is up is taken down first. */
    put(mount: (root: Root) => Down): void;
    /** Takes the page down, if it is up. */
    take(): void;
    /** Shows the section while the page is up, and hides it otherwise: called where the dock draws. */
    show(): void;
};

export const ownPage = <Root extends { hidden: boolean }>(root: () => Root): OwnPage<Root> => {
    let down: Down | undefined;
    return {
        get up() {
            return down !== undefined;
        },
        put(mount) {
            this.take();
            down = mount(root());
        },
        take() {
            const was = down;
            down = undefined;
            was?.();
        },
        show() {
            root().hidden = down === undefined;
        },
    };
};
