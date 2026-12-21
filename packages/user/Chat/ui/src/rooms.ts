// PUBLIC ROOMS, as the page's views read them: rooms anybody can join, with
// an owner, administrators and moderators.
//
// TODAY ONLY THE MOCK HAS ROOMS (./mock/rooms-mock.ts: made-up rooms kept
// in memory; `yarn mock`). The page a node serves is given none (main.tsx
// hands `App` no `rooms`), and draws nothing of them: no row, no way to
// one, and a room's address is an address it does not know.
//
// THE SHAPE IS THE PAGE'S ONE-WAY FLOW: every read is a subscription that
// hands the view a new picture whenever the answer is another, for as long
// as it is open, and everything a person does is an intent. No view reads
// again after an intent, and none on a clock.
//
// (What a plugin would have to answer for these views is what the types
// below say; nothing else of a room is decided here.)

import type { SmallPicture } from "@/lib/group-picture";

/** What an administrator may do, each a switch of its own. */
export type RoomRight = "delete" | "remove" | "pin" | "info" | "admins";
export const RIGHTS: { right: RoomRight; words: string }[] = [
    { right: "delete", words: "Delete messages" },
    { right: "remove", words: "Remove people" },
    { right: "pin", words: "Pin messages" },
    { right: "info", words: "Change room info" },
    { right: "admins", words: "Add administrators" },
];

/**
 * What is said beside a person who keeps the room: its owner; an administrator who may change the room or add
 * administrators ("admin"); one who keeps order only: deletes, removes, pins ("moderator").
 */
export type RoomTag = "owner" | "admin" | "moderator";
export const tagOf = (owner: boolean, rights: RoomRight[] | undefined): RoomTag | null =>
    owner ? "owner" : !rights ? null : rights.includes("info") || rights.includes("admins") ? "admin" : "moderator";
/** What somebody who is made an administrator may do at first: keep order. */
export const STARTING_RIGHTS: RoomRight[] = ["delete", "remove", "pin"];
/** Rights in the order they are listed, whatever order they were switched on in. */
export const inOrder = (rights: RoomRight[]): RoomRight[] => RIGHTS.map((r) => r.right).filter((right) => rights.includes(right));

/** A person as a room shows one: the account, the name they go by ("": none), what they are in the room. */
export type RoomPerson = { account: string; name: string; tag: RoomTag | null };
export type RoomMember = RoomPerson & { rights: RoomRight[]; here: boolean };

/** How the person signed in stands to a room: not in it, in it, or removed from it by somebody who keeps it. */
export type RoomStanding = "out" | "in" | "removed";

/** A room as a row says it. */
export type RoomLine = {
    /** The room's handle: lower case, its own in the network, what its address is made of. */
    handle: string;
    name: string;
    about: string;
    /** The address of its picture; null: it has none, and is drawn by its letters. */
    picture: string | null;
    members: number;
    /** How many of them are here now. */
    here: number;
    /** Only those who keep the room write in it. */
    announce: boolean;
    standing: RoomStanding;
    muted: boolean;
    unread: number;
    /** Its newest message; null: none is held. */
    last: { name: string; mine: boolean; text: string; at: number } | null;
};

/** A room as its own screen and its sheet say it. */
export type RoomInfo = RoomLine & {
    /** What the person signed in is in the room, and what they may do in it. */
    tag: RoomTag | null;
    rights: RoomRight[];
    pinned: { id: string; name: string; text: string } | null;
    /** For somebody removed: why, in the words of who removed them ("": none were given). */
    why: string;
    created: number;
};

export type RoomMessage = {
    id: string;
    /** "note": a line of the room's own (somebody was removed, a message was pinned). */
    kind: "text" | "note";
    from: RoomPerson;
    mine: boolean;
    at: number;
    text: string;
    /** What it answers (`mine`: the person's own message); `text` "": that message is gone. */
    reply: { id: string; name: string; mine: boolean; text: string } | null;
};

/**
 * WHAT IS BEFORE THE MESSAGES THAT ARE HELD:
 *   "more"      earlier ones may be had: asked for when the person scrolls up to them;
 *   "arriving"  asked for, and coming;
 *   "none"      asked for, and none can be had now: nothing asks again but the person's press;
 *   "start"     nothing: the first message held is the room's first.
 */
export type Earlier = "more" | "arriving" | "none" | "start";
export type RoomThread = { messages: RoomMessage[]; earlier: Earlier };

export type RoomPeople = {
    /**
     * Those who keep the room first (the owner, then the others), then everybody else; where a filter was given,
     * those it finds. (Of a large room not everybody is held: who is told is for whoever answers to decide.)
     */
    members: RoomMember[];
    /** Those who were removed. */
    removed: RoomPerson[];
};

/** Whether a handle can be a new room's: free, taken, or not one a room can have (`why` says which rule). */
export type HandleIs = { is: "free" } | { is: "taken" } | { is: "bad"; why: string };

/** A new room. Its picture is the small one the device made (lib/group-picture.ts); null: none. */
export type NewRoom = { name: string; handle: string; about: string; picture: SmallPicture | null };
/** What is changed of a room; `picture` absent: it stays as it is, null: the room has none any more. */
export type RoomEdit = { name: string; about: string; picture?: SmallPicture | null };

type Stop = () => void;

export interface Rooms {
    // ---- what is shown: each open for as long as it is drawn, told again whenever it is another ----
    /** The rooms the person is in, and those they were removed from. */
    mine(tell: (rooms: RoomLine[]) => void): Stop;
    /** Public rooms a text finds by name or handle (""): all of them), the largest first. */
    found(filter: string, tell: (rooms: RoomLine[]) => void): Stop;
    /** One room; null: there is none of that handle. */
    room(handle: string, tell: (room: RoomInfo | null) => void): Stop;
    thread(handle: string, tell: (thread: RoomThread) => void): Stop;
    people(handle: string, filter: string, tell: (people: RoomPeople) => void): Stop;
    handle(handle: string, tell: (is: HandleIs) => void): Stop;

    // ---- what a person does ----
    join(handle: string): Promise<void>;
    leave(handle: string): Promise<void>;
    /** A room the person was removed from is taken out of their list. */
    forget(handle: string): Promise<void>;
    mute(handle: string, on: boolean): Promise<void>;
    /** The room is on the screen with its newest message: nothing of it is unread. */
    read(handle: string): void;
    send(handle: string, text: string, reply: string | null): Promise<void>;
    erase(handle: string, id: string): Promise<void>;
    /** `id` null: nothing is pinned any more. */
    pin(handle: string, id: string | null): Promise<void>;
    remove(handle: string, account: string): Promise<void>;
    letBack(handle: string, account: string): Promise<void>;
    /** `rights` null: no administrator any more. */
    admin(handle: string, account: string, rights: RoomRight[] | null): Promise<void>;
    /** Whether members write in the room (`false`: only those who keep it do). */
    posting(handle: string, on: boolean): Promise<void>;
    edit(handle: string, to: RoomEdit): Promise<void>;
    /** Answers the new room's handle. */
    create(room: NewRoom): Promise<string>;
    /** Earlier messages are asked for, once. */
    earlier(handle: string): void;
}

/** A handle as it may be typed: lower case, a space a dash, and only what a handle is made of. */
export const asHandle = (typed: string): string =>
    typed
        .toLowerCase()
        .replace(/\s+/g, "-")
        .replace(/[^a-z0-9_-]/g, "")
        .slice(0, HANDLE_MOST);
export const HANDLE_LEAST = 4;
export const HANDLE_MOST = 32;
export const ROOM_TITLE_MOST = 64;
export const ROOM_ABOUT_MOST = 255;

/** "1,204 members, 37 here now" */
export const countsOf = (room: Pick<RoomLine, "members" | "here">): string =>
    `${room.members.toLocaleString("en-US")} ${room.members === 1 ? "member" : "members"}${room.here > 0 ? `, ${room.here.toLocaleString("en-US")} here now` : ""}`;
