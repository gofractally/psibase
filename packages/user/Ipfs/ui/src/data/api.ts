// EVERYTHING THE LOCATIONS VIEW ASKS OF THE WORLD OUTSIDE IT (packages/user/UI-LOOP.md). The places a person's
// files are kept (this device, the network, each of their hosts, and any place by content id), what is in each,
// uploading, copying and moving between them, each file's state, room and asking for more, a host that does not
// answer, and a host outside the network that Home must approve first.
// `dummy.ts` answers with made-up files; `live.ts` is the network (the store library, src/stores, is most of it).
// A method `live.ts` cannot answer yet is a request to the back end: its signature here is what is asked for.
//
// (The page that is live today, src/app.tsx, talks to the client plugin directly and is not changed by this.)

export type LocationKind = "device" | "network" | "host" | "ipfs";

/**
 * How a place stands. Not failures of the person's: the view says each in plain words.
 * ok · unreachable (the host's node does not answer) · not-verified (the node did not prove it is the host that
 * registered the domain: nothing is sent) · needs-approval (outside the network, and Home has not been asked or
 * the person said no) · no-keys (the account has no vault keys, so it cannot seal or prove itself to a host).
 */
export type LocationState = "ok" | "unreachable" | "not-verified" | "needs-approval" | "no-keys";

export type Location = {
    /** "device", "network", "ipfs", "host:<domain>". */
    id: string;
    kind: LocationKind;
    /** What the person sees as its name: "This device", the network's name, the host's name. */
    title: string;
    /** A host's domain; "" otherwise. */
    domain: string;
    state: LocationState;
    /** A host under the network's own domain: contacted without asking Home. */
    inNetwork: boolean;
    /** The first of the person's public list of hosts. */
    first: boolean;
    /** Known on this device only, not in the person's public list. */
    thisDeviceOnly: boolean;
    usedBytes: number;
    /** The most it may hold for the person; 0: no bound is known. */
    quotaBytes: number;
    /** A line of plain words about what keeping files here costs; "": nothing to say. */
    price: string;
    /** The last measured answer time from this device, in ms; null: not measured. */
    ms: number | null;
    /** When the place last answered (milliseconds); 0: never asked. */
    seen: number;
};

/**
 * WHO A PLACE'S SOFTWARE SERVES A FILE TO: the file's read level, one of three. "public": anyone, signed in or not,
 * and the owner pays for their reads. "signed-in": anyone signed in to the network. "listed": the readers the owner
 * listed, and by default nobody but the owner. This is a rule the software keeps. It is not who COULD read the
 * bytes: that is `sealed`.
 */
export type ReadLevel = "public" | "signed-in" | "listed";

/**
 * Who runs the nodes that hold the network's data, for the words about a file that is not sealed. `openToMirror`:
 * anyone may run a mirror of this network, so what is not sealed may leak. Otherwise the nodes are run by a closed
 * set of operators, `nodes` of them where the number is known.
 */
export type NetworkTrust = { openToMirror: boolean; nodes?: number };

export type FileRow = {
    name: string;
    folder: boolean;
    size: number;
    /** The content id of the file's plain bytes: the same wherever the file is kept. */
    cid: string;
    /**
     * Encrypted on the owner's device before it left: nobody but the readers holding the key can read it, not the
     * host and not the people who run the network's nodes. Not sealed: whoever holds the bytes could read them,
     * whatever `read` says. (In the first version a file at a host that is shared, "signed-in" or "listed" with
     * readers, is kept not sealed: the host guards it.)
     */
    sealed: boolean;
    /** Who the place's software serves it to. At "This device" it is served to nobody: "listed", 0. */
    read: ReadLevel;
    /** For "listed": how many readers are listed besides the owner. 0: only the owner. */
    readers: number;
    /** The ids of the OTHER locations that keep the same content. */
    alsoAt: string[];
    /** When it was put there (milliseconds). */
    time: number;
};

export type TransferState = "sending" | "checking" | "paused" | "done" | "failed";

/** An upload, a copy or a move under way. A move is a copy, a check that the copy is the same file, and only then a delete. */
export type Transfer = {
    id: string;
    how: "upload" | "copy" | "move";
    /** What is moving: a file's name, or "3 files". */
    name: string;
    /** Location ids; `from` "" for an upload from this computer. */
    from: string;
    to: string;
    doneBytes: number;
    totalBytes: number;
    state: TransferState;
    /** For `failed`: why, in plain words. */
    words: string;
};

/** What a host offers when its room for the person is used up. */
export type MoreSpace = {
    location: string;
    usedBytes: number;
    quotaBytes: number;
    /** The sizes it offers, each with what it costs a month in all. */
    choices: { quotaBytes: number; monthly: string }[];
    /** What is paid ahead to this host now, in PSI. */
    prepaid: string;
};

/**
 * AN APP'S ROOM IN THE PERSON'S OWN FILES, and what the app says it is short of. The other kind of "more space":
 * here an app asks the PERSON for more of the person's room (ChainMail's way: it says how much more it needs and
 * sends the person to Files, where alone a quota is changed). `MoreSpace` above is the person asking a HOST.
 */
export type AppSpace = {
    app: string;
    name: string;
    /** What the person gave it, and what it uses of that. */
    quotaBytes: number;
    usedBytes: number;
    /** How much more it says it needs, and for what ("this attachment"); 0 and "": it asked for nothing. */
    needBytes: number;
    what: string;
    /** What keeping one more MB on the network costs the person now, in PSI. */
    pricePerMb: string;
};

/** Where a content id is kept, among the person's own locations. */
export type Found = { cid: string; name: string; size: number; at: string[] };

/** Thrown by `upload` and `send` when the place has no room: the view opens the "more space" sheet. */
export class NoRoom extends Error {
    constructor(readonly location: string) {
        super("There is no room left there.");
    }
}

/**
 * How safely this device keeps what is put on it, by where the page is open. Read from the browser alone
 * (keeping.ts): it decides what the note at "This device" says, and whether it says anything.
 */
export interface Keeping {
    /** "installed": the installed app, whatever browser installed it. "tab": a tab of a browser. */
    where: "installed" | "tab";
    /** A tab of Safari, which removes what a site kept after about a week without a visit. Never true in the installed app. */
    safari: boolean;
    /** The browser has said it will not clear what this site keeps on its own (`navigator.storage.persisted()`). */
    persisted: boolean;
}

/**
 * What a press of "Install" came to. "prompt": the browser had offered to install (the dock holds its
 * `beforeinstallprompt`) and its own question was shown; "howto": it had not, and the dock opened Home’s install
 * how-to; "installed": this browser has the app already, and the dock said so.
 */
export interface Install {
    state: "prompt" | "howto" | "installed";
}

export interface Data {
    locations(): Promise<Location[]>;
    files(location: string): Promise<FileRow[]>;
    /** Uploads files of this computer, served to the owner alone. `sealed`: sealed on this device first (the default; no meaning for "This device"). Answers the transfer's id. */
    upload(location: string, files: { name: string; size: number; file?: File }[], options: { sealed: boolean }): Promise<string>;
    /**
     * Copies or moves files of one location to another. The copy is the owner's alone ("listed", no readers);
     * `sealed`: it is sealed on this device before it leaves (no meaning for "This device"). Answers the transfer's id.
     */
    send(how: "copy" | "move", from: string, names: string[], to: string, options: { sealed: boolean }): Promise<string>;
    /** Seals files where they are kept: the copy there is replaced by one encrypted on this device. Only for a file served to the owner alone. */
    seal(location: string, names: string[]): Promise<void>;
    /**
     * Changes who the place's software serves the files to (x-files `POST /permission`: `Permit { cids, read, readers }`).
     * `readers`: for "listed" only, the WHOLE list of accounts besides the owner (at most 64); left out, the list
     * stays as it is. A sealed file stays "listed".
     */
    setRead(location: string, names: string[], read: ReadLevel, readers?: string[]): Promise<void>;
    /** Who runs the nodes that hold the network's data. */
    networkTrust(): Promise<NetworkTrust>;
    /** Deletes here. Copies elsewhere stay. */
    remove(location: string, names: string[]): Promise<void>;
    transfers(): Promise<Transfer[]>;
    /** Told whenever a transfer changes. Answers the way to stop listening. */
    onTransfers(heard: (transfers: Transfer[]) => void): () => void;
    pause(transfer: string): Promise<void>;
    resume(transfer: string): Promise<void>;
    /** Stops it and forgets it. What was already written at the destination is removed. */
    cancel(transfer: string): Promise<void>;
    /** What the host offers beyond the room the person has. */
    moreSpace(location: string): Promise<MoreSpace>;
    /** Asks the host for this much room from now on. One transaction when it costs more. */
    askForSpace(location: string, quotaBytes: number): Promise<void>;
    /** An app's room in the person's own Files, and what it asked for. */
    appSpace(app: string): Promise<AppSpace>;
    /** Sets the room the person gives an app in their own Files: one transaction. Only Files' own page does this. */
    giveAppSpace(app: string, quotaBytes: number): Promise<void>;
    /** Asks a place that did not answer, or did not prove itself, once more. */
    checkAgain(location: string): Promise<Location>;
    /** Forgets a host kept on this device only. */
    forget(location: string): Promise<void>;
    /** Home asks the person whether Files may contact this outside host. The page cannot answer for them. */
    askHomeToAllow(location: string): Promise<boolean>;
    /** How safely this device keeps files, read from the browser. */
    keeping(): Promise<Keeping>;
    /**
     * Installs the dock as an app, as directly as this browser allows. The page never navigates and never draws the
     * steps: it asks the dock, which shows the browser’s own question where it has one and Home’s how-to where it
     * has not. Answers once that is closed; `keeping` is to be read again after it.
     */
    install(): Promise<Install>;
    /** Looks for a content id among the person's own locations. Never on the public IPFS network. */
    find(cid: string): Promise<Found | null>;
}
