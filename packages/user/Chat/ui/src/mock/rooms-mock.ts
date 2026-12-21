// MOCK ONLY. PUBLIC ROOMS MADE UP IN MEMORY, for the page on made-up data
// (`yarn mock`, ../mock.tsx) and for nothing else: no node, no plugin and
// no format stands behind any of it. The page a node serves never loads
// this file (main.tsx hands `App` no rooms).
//
// It answers the views as ../rooms.ts says: each read is a subscription
// told at once and again whenever its answer is another, and what a person
// does is an intent that changes what is held here. It also keeps the
// rules a room has (who may delete, pin, remove, change the room), so that
// what the page offers and what a room takes can be told apart.
//
// WHAT OTHERS DO is said from outside (`outside`, which ../mock.tsx puts
// on `window.chatMock.rooms`). NOTHING HAPPENS BY ITSELF but one thing,
// and only where `auto` is on: earlier messages that were asked for arrive
// a little later, a few at a time, as from people who hold them.
import type { SmallPicture } from "@/lib/group-picture";
import { type Earlier, HANDLE_LEAST, type HandleIs, type NewRoom, RIGHTS, type RoomEdit, type RoomInfo, type RoomLine, type RoomMember, type RoomPeople, type RoomPerson, type RoomRight, type RoomStanding, type RoomThread, type Rooms, asHandle, inOrder, tagOf } from "@/rooms";
import { worded } from "@/test/fake-plugin";

const MINUTE = 60_000;
const HOUR = 60 * MINUTE;
const DAY = 24 * HOUR;
/** How many earlier messages come at a time, and how long each lot is on its way (where anything comes by itself). */
const LOT = 12;
const ON_ITS_WAY = 650;

type Who = { account: string; name: string };
type Line = { id: string; kind: "text" | "note"; from: string; at: number; text: string; reply: string | null };
type Room = {
    handle: string;
    name: string;
    about: string;
    picture: string | null;
    created: number;
    /** How many members the room says it has (a large room has more than are held here), and how many are here now. */
    count: number;
    here: number;
    announce: boolean;
    owner: string;
    admins: Map<string, RoomRight[]>;
    /** The members held here, and which of them are here now. */
    people: Who[];
    present: Set<string>;
    removed: Who[];
    standing: RoomStanding;
    why: string;
    /** Removed from it, and taken out of the list since. */
    forgotten: boolean;
    muted: boolean;
    /** The id of the newest message that was on the screen. */
    readTo: string;
    /** The messages held, the oldest first; and those before them that others hold. */
    lines: Line[];
    before: Line[];
    pinned: string | null;
    earlier: Earlier;
    /** Earlier messages cannot be had at every asking: every other one, none can. */
    patchy: boolean;
    asked: number;
};

const FIRST = ["Maria", "Tomas", "Aiko", "Lena", "Omar", "Priya", "Jonas", "Sofia", "Mateo", "Hana", "Felix", "Nora", "Ivan", "Zoe", "Kofi", "Elsa", "Ravi", "Mina", "Hugo", "Ines", "Yuki", "Paul", "Sara", "Noah", "Lucia", "Emil", "Tara", "Luis", "Anya", "Dino", "Greta", "Samir", "Vera", "Otto", "Nia", "Leo"];
const LAST = ["Silva", "Novak", "Tanaka", "Berg", "Haddad", "Nair", "Keller", "Rossi", "Diaz", "Sato", "Braun", "Lind", "Petrov", "Chen", "Mensah", "Holm"];
/** The made-up people: seventy-two with a name, and three whose account's name is hashed (one of them goes by no name). */
const PEOPLE: Who[] = Array.from({ length: 72 }, (_, i) => ({ account: `${FIRST[i % FIRST.length].toLowerCase()}${10 + i}`, name: `${FIRST[i % FIRST.length]} ${LAST[(i * 7 + Math.floor(i / FIRST.length)) % LAST.length]}` }));
const FAR: Who[] = [
    { account: worded("alexandra-longname-4821"), name: "Alexandra" },
    { account: worded("bartholomew-north-77"), name: "" },
    { account: worded("quentin-oakhollow-19"), name: "Quentin O." },
];
const person = (i: number) => PEOPLE[i % PEOPLE.length];
/** A picture as an address the page can draw (made-up rooms keep nothing anywhere). */
const drawn = (picture: SmallPicture) => `data:${picture.mime};base64,${btoa(Array.from(picture.bytes, (byte) => String.fromCharCode(byte)).join(""))}`;

export class MockRooms implements Rooms {
    private rooms = new Map<string, Room>();
    private watches = new Set<() => void>();
    private nextId = 1;
    /** How often each intent was said, by its name: what a walk counts. */
    said: Record<string, number> = {};

    constructor(
        /** The account signed in, as the plugin words it. */
        private me: string,
        private now: number,
        /** Earlier messages that were asked for arrive by themselves. */
        private auto: boolean,
    ) {
        this.sample();
    }

    // ------------------------------------------------------------ the sample

    private line(room: Room, where: Line[], from: string, text: string, at: number, more: Partial<Line> = {}): Line {
        const line: Line = { id: `${room.handle}.${this.nextId++}`, kind: "text", from, at, text, reply: null, ...more };
        where.push(line);
        return line;
    }
    private make(handle: string, name: string, about: string, count: number, here: number, owner: string, more: Partial<Room> = {}): Room {
        const room: Room = { handle, name, about, picture: null, created: this.now - 400 * DAY, count, here, announce: false, owner, admins: new Map(), people: [], present: new Set(), removed: [], standing: "out", why: "", forgotten: false, muted: false, readTo: "", lines: [], before: [], pinned: null, earlier: "more", patchy: false, asked: 0, ...more };
        this.rooms.set(handle, room);
        return room;
    }
    /** Older talk, made of a few sentences said in turn: `count` lines ending `until`, the oldest first. */
    private talk(room: Room, where: Line[], says: string[], count: number, until: number, gap: number) {
        const writers = room.people.filter((p) => p.account !== this.me);
        for (let i = 0; i < count; i++) this.line(room, where, writers[(i * 5 + 3) % writers.length].account, says[(i + 2 * Math.floor(i / says.length)) % says.length], until - (count - i) * gap);
    }
    private sample() {
        const me = this.me;
        const now = this.now;
        const mine: Who = { account: me, name: "" };

        // A large and busy room.
        const travel = this.make("travel", "World Travel", "Routes, visas, night trains and where to eat. Ask anything.", 12_480, 312, person(0).account, { standing: "in" });
        travel.people = [...PEOPLE, ...FAR, mine];
        travel.present = new Set(travel.people.filter((_, i) => i % 3 === 0).map((p) => p.account));
        travel.admins.set(person(1).account, ["delete", "remove", "pin", "info", "admins"]);
        travel.admins.set(person(5).account, ["delete", "remove", "pin"]);
        travel.admins.set(person(9).account, ["delete", "pin"]);
        const roads = ["Anyone been to Tbilisi in spring?", "The bus was faster than the train on that stretch.", "Book the hostel in the old town, not by the station.", "Two days is enough there, three if it rains.", "Cash only at the border kiosk, bring small notes.", "The ferry timetable changed last week.", "Best coffee was at the corner by the tram stop.", "Check the visa thread before you book.", "Rented bikes for the coast road. Worth it.", "Night train was full, reserve early.", "Street food market is closed on Mondays.", "The pass covers the regional trains too."];
        this.talk(travel, travel.before, roads, 60, now - 4 * DAY, 47 * MINUTE);
        this.talk(travel, travel.lines, roads, 40, now - 7 * HOUR, 62 * MINUTE);
        const rules = this.line(travel, travel.lines, person(0).account, "Read first: visa rules change often. Say where you are from and where you are going when you ask.", now - 6 * HOUR);
        travel.pinned = rules.id;
        this.line(travel, travel.lines, person(7).account, "Thanks, that thread saved me a border run.", now - 350 * MINUTE);
        const pass = this.line(travel, travel.lines, person(8).account, "Is the rail pass worth it for two weeks?", now - 340 * MINUTE);
        this.line(travel, travel.lines, person(9).account, "From three long legs up, yes.", now - 330 * MINUTE, { reply: pass.id });
        this.line(travel, travel.lines, person(10).account, "Noted. Booking tonight.", now - 320 * MINUTE);
        const train = this.line(travel, travel.lines, person(2).account, "Is the night train from Vienna to Venice worth it?", now - 5 * HOUR);
        this.line(travel, travel.lines, person(3).account, "Yes. Book the couchette, the seats are a long night.", now - 5 * HOUR + 4 * MINUTE, { reply: train.id });
        this.line(travel, travel.lines, person(4).account, "Lisbon in February: too rainy?", now - 3 * HOUR);
        this.line(travel, travel.lines, FAR[1].account, "Went last year. A few wet days, empty trams, cheap rooms.", now - 3 * HOUR + 6 * MINUTE);
        this.line(travel, travel.lines, person(5).account, "Hotel links go in the Friday thread, please.", now - 2 * HOUR);
        const ferry = this.line(travel, travel.lines, me, "Has anyone taken the ferry from Split to Ancona?", now - 80 * MINUTE);
        travel.readTo = ferry.id;
        this.line(travel, travel.lines, person(6).account, "Twice. Overnight, and the cabins sell out in summer.", now - 70 * MINUTE, { reply: ferry.id });
        this.line(travel, travel.lines, FAR[0].account, "Photos from the Dolomites are in the album now.", now - 25 * MINUTE);
        this.line(travel, travel.lines, person(1).account, "Welcome to everyone who joined this week.", now - 9 * MINUTE);

        // A small one, where the person keeps order: they delete and pin, and do not remove.
        const bread = this.make("sourdough", "Sourdough Circle", "Starters, crumb shots, and failures welcome.", 23, 4, person(10).account, { standing: "in", created: now - 90 * DAY });
        bread.people = [...PEOPLE.slice(10, 31), FAR[2], mine];
        bread.present = new Set([person(10).account, person(12).account, person(13).account, me]);
        bread.admins.set(me, ["delete", "pin"]);
        const loaves = ["Fed mine at eight, bubbling by noon.", "Try a longer autolyse.", "Crumb shot or it did not happen.", "My kitchen is too cold this week.", "Switched to a banneton, big difference.", "Rye starter smells like apples. Normal?"];
        this.line(bread, bread.before, person(10).account, "Welcome to the circle. Say hello and show your starter.", bread.created + HOUR);
        this.talk(bread, bread.before, loaves, 9, now - 3 * DAY, 3 * HOUR);
        this.talk(bread, bread.lines, loaves, 8, now - 20 * HOUR, 2 * HOUR);
        const table = this.line(bread, bread.lines, person(10).account, "Feeding table: 1 part starter, 5 flour, 5 water, 12 hours at 21 degrees.", now - 19 * HOUR);
        bread.pinned = table.id;
        this.line(bread, bread.lines, person(19).account, "My starter doubled in four hours. Too warm?", now - 4 * HOUR);
        this.line(bread, bread.lines, person(10).account, "Right for 26 degrees. Use it at the peak.", now - 4 * HOUR + 9 * MINUTE);
        const rye = this.line(bread, bread.lines, person(11).account, "First loaf with rye. Dense but tasty.", now - 2 * HOUR);
        this.line(bread, bread.lines, me, "Pinned the feeding table again, it had scrolled away.", now - 100 * MINUTE);
        this.line(bread, bread.lines, person(12).account, "CHEAP WATCHES!!! Write me for the list.", now - 50 * MINUTE);
        const water = this.line(bread, bread.lines, person(13).account, "Add 20 g more water next time.", now - 30 * MINUTE, { reply: rye.id });
        bread.readTo = water.id;

        // An announcement room: only those who keep it write.
        const news = this.make("citynews", "City News", "What changes in town this week, from the editors.", 8_902, 120, person(20).account, { standing: "in", announce: true, muted: true });
        news.people = [...PEOPLE.slice(20, 60), mine];
        news.present = new Set(news.people.slice(0, 9).map((p) => p.account));
        news.admins.set(person(21).account, ["delete", "pin", "info"]);
        const town = ["Road works on the ring until the end of the month.", "The library opens an hour later on Thursdays.", "Bulky waste is collected on the first Saturday.", "The swimming hall is closed for cleaning next week."];
        for (let i = 0; i < 30; i++) this.line(news, news.before, person(20 + (i % 2)).account, town[i % town.length], now - 60 * DAY + i * DAY);
        for (let i = 0; i < 12; i++) this.line(news, news.lines, person(20 + (i % 2)).account, town[(i + 1) % town.length], now - 28 * DAY + i * 2 * DAY);
        this.line(news, news.lines, person(20).account, "The river path is closed between the two bridges until Friday.", now - 2 * DAY);
        const tram = this.line(news, news.lines, person(21).account, "Tram line 4 runs every six minutes from Monday.", now - 26 * HOUR);
        news.readTo = tram.id;
        this.line(news, news.lines, person(20).account, "The market hall opens on Sundays from March.", now - 3 * HOUR);

        // The person's own room.
        const balcony = this.make("balcony", "Balcony Growers", "Tomatoes on the fourth floor and other small harvests.", 1_204, 37, me, { standing: "in", created: now - 200 * DAY, patchy: true });
        balcony.people = [mine, ...PEOPLE.slice(30, 72), FAR[0]];
        balcony.present = new Set([me, ...PEOPLE.slice(30, 41).map((p) => p.account)]);
        balcony.admins.set(person(30).account, ["delete", "remove", "pin", "info"]);
        balcony.admins.set(person(31).account, ["delete", "pin"]);
        balcony.removed = [person(8), person(9)];
        const pots = ["Basil bolted in a week.", "Which soil for chillies?", "Snails found the lettuce.", "Self-watering pots saved my holiday.", "First tomato of the year!", "Too windy up here for beans.", "Compost tea every second week."];
        this.line(balcony, balcony.before, me, "This room is for small harvests. Show what you grow.", balcony.created + HOUR);
        this.talk(balcony, balcony.before, pots, 30, now - 5 * DAY, 4 * HOUR);
        this.talk(balcony, balcony.lines, pots, 24, now - 9 * HOUR, 3 * HOUR);
        const kind = this.line(balcony, balcony.lines, me, "Rules: be kind, no selling, pictures welcome.", now - 8 * HOUR);
        balcony.pinned = kind.id;
        this.line(balcony, balcony.lines, person(34).account, "Aphids on the peppers again. Soap water?", now - 5 * HOUR);
        this.line(balcony, balcony.lines, person(30).account, "Soap water in the evening, rinse in the morning.", now - 5 * HOUR + 7 * MINUTE);
        this.line(balcony, balcony.lines, person(36).account, "Selling seeds, best prices, write me!", now - 3 * HOUR);
        const north = this.line(balcony, balcony.lines, person(37).account, "What grows on a north balcony?", now - 2 * HOUR);
        this.line(balcony, balcony.lines, me, "Mint, chard, parsley. Welcome!", now - 110 * MINUTE, { reply: north.id });
        const berries = this.line(balcony, balcony.lines, person(38).account, "Strawberries did fine for me with four hours of light.", now - 40 * MINUTE, { reply: north.id });
        balcony.readTo = berries.id;

        // One the person was removed from.
        const owls = this.make("nightowls", "Night Owls", "For those awake at three.", 640, 51, person(40).account, { standing: "removed", why: "Links that had nothing to do with the room.", earlier: "none" });
        owls.people = PEOPLE.slice(40, 60);
        owls.removed = [mine];
        owls.admins.set(person(41).account, ["delete", "remove", "pin"]);
        this.talk(owls, owls.lines, ["Still up?", "Tea or coffee at this hour?", "The foxes are out again.", "Night shift ends at six.", "Can not sleep, reading instead."], 14, now - 3 * DAY, 35 * MINUTE);
        this.line(owls, owls.lines, person(41).account, "", now - 3 * DAY + MINUTE, { kind: "note", text: "removed you" });
        owls.readTo = owls.lines.at(-1)!.id;

        // Rooms the person is not in.
        const chess = this.make("chess", "Chess Beginners", "Openings, puzzles and friendly games. No engines in the answers.", 3_310, 58, person(50).account);
        chess.people = [...PEOPLE.slice(40, 72), FAR[2]];
        chess.present = new Set(chess.people.slice(0, 7).map((p) => p.account));
        chess.admins.set(person(51).account, ["delete", "remove", "pin"]);
        this.talk(chess, chess.before, ["Mate in two, white to move.", "Learn the endgames first.", "Why is the London so popular?", "Lost on time again.", "Anyone for a slow game tonight?"], 40, now - 2 * DAY, 50 * MINUTE);
        this.talk(chess, chess.lines, ["Castle early.", "Do not move the same piece twice in the opening.", "Puzzle of the day is up.", "That was a fork, not a pin."], 18, now - 6 * HOUR, 70 * MINUTE);
        const start = this.line(chess, chess.lines, person(50).account, "New here? Say your rating, or say that you have none. Both are welcome.", now - 5 * HOUR);
        chess.pinned = start.id;
        const open = this.line(chess, chess.lines, person(52).account, "Which opening should a beginner play with black?", now - 90 * MINUTE);
        this.line(chess, chess.lines, person(51).account, "Answer e4 with e5, and learn why before you learn lines.", now - 80 * MINUTE, { reply: open.id });
        this.line(chess, chess.lines, FAR[2].account, "And play long games. Blitz teaches habits, not chess.", now - 15 * MINUTE);

        const photo = this.make("streetphoto", "Street Photography", "One picture a day, and how it was taken.", 5_120, 74, person(60).account);
        photo.people = PEOPLE.slice(0, 30);
        this.talk(photo, photo.lines, ["Shot at f/8 and waited for the tram.", "Light was better after the rain.", "35 mm or 50 mm for a first prime?", "Ask before you publish a portrait."], 16, now - 50 * MINUTE, 40 * MINUTE);

        const books = this.make("slowreaders", "Slow Readers", "One book a month, no spoilers before the 20th.", 412, 9, person(65).account, { created: now - 30 * DAY });
        books.people = PEOPLE.slice(20, 44);
        this.talk(books, books.lines, ["Chapter four changed my mind about her.", "Is the translation any good?", "Reading it on the train, slowly.", "Vote for next month is open."], 10, now - 8 * HOUR, 5 * HOUR);
    }

    // ------------------------------------------------------------ told

    /** What is held was changed: every open read whose answer is now another is told. */
    told() {
        for (const answer of [...this.watches]) answer();
    }
    private watch<T>(make: () => T, tell: (now: T) => void): () => void {
        let last: string | undefined;
        const answer = () => {
            const now = make();
            const text = JSON.stringify(now);
            if (text === last) return;
            last = text;
            tell(now);
        };
        this.watches.add(answer);
        answer();
        return () => void this.watches.delete(answer);
    }
    private find(handle: string): Room {
        const room = this.rooms.get(handle);
        if (!room) throw new Error("There is no such room.");
        return room;
    }
    private count(intent: string) {
        this.said[intent] = (this.said[intent] ?? 0) + 1;
    }

    // ------------------------------------------------------------ as the views read

    private who(room: Room, account: string): RoomPerson {
        const known = room.people.find((p) => p.account === account) ?? room.removed.find((p) => p.account === account) ?? [...PEOPLE, ...FAR].find((p) => p.account === account);
        return { account, name: known?.name ?? "", tag: tagOf(room.owner === account, room.admins.get(account)) };
    }
    private rights(room: Room, account: string): RoomRight[] {
        return room.owner === account ? RIGHTS.map((r) => r.right) : (room.admins.get(account) ?? []);
    }
    private lineOf(room: Room): RoomLine {
        const last = room.lines.filter((l) => l.kind === "text").at(-1);
        const read = room.lines.findIndex((l) => l.id === room.readTo);
        return {
            handle: room.handle,
            name: room.name,
            about: room.about,
            picture: room.picture,
            members: room.count,
            here: room.here,
            announce: room.announce,
            standing: room.standing,
            muted: room.muted,
            unread: room.standing === "in" ? room.lines.filter((l, i) => i > read && l.kind === "text" && l.from !== this.me).length : 0,
            last: last ? { name: this.who(room, last.from).name || `@${last.from}`, mine: last.from === this.me, text: last.text, at: last.at } : null,
        };
    }
    private infoOf(room: Room): RoomInfo {
        const pinned = room.lines.find((l) => l.id === room.pinned) ?? room.before.find((l) => l.id === room.pinned);
        const mine = room.standing === "in";
        return {
            ...this.lineOf(room),
            tag: mine ? tagOf(room.owner === this.me, room.admins.get(this.me)) : null,
            rights: mine ? this.rights(room, this.me) : [],
            pinned: pinned ? { id: pinned.id, name: this.who(room, pinned.from).name || `@${pinned.from}`, text: pinned.text } : null,
            why: room.standing === "removed" ? room.why : "",
            created: room.created,
        };
    }

    mine(tell: (rooms: RoomLine[]) => void) {
        return this.watch(
            () =>
                [...this.rooms.values()]
                    .filter((room) => room.standing === "in" || (room.standing === "removed" && !room.forgotten))
                    .map((room) => this.lineOf(room))
                    .sort((a, b) => (b.last?.at ?? 0) - (a.last?.at ?? 0)),
            tell,
        );
    }
    found(filter: string, tell: (rooms: RoomLine[]) => void) {
        const text = filter.trim().toLowerCase().replace(/^@/, "");
        return this.watch(
            () =>
                [...this.rooms.values()]
                    .filter((room) => !text || room.name.toLowerCase().includes(text) || room.handle.includes(text))
                    .map((room) => this.lineOf(room))
                    .sort((a, b) => b.members - a.members),
            tell,
        );
    }
    room(handle: string, tell: (room: RoomInfo | null) => void) {
        return this.watch(() => {
            const room = this.rooms.get(handle);
            return room ? this.infoOf(room) : null;
        }, tell);
    }
    thread(handle: string, tell: (thread: RoomThread) => void) {
        return this.watch((): RoomThread => {
            const room = this.rooms.get(handle);
            if (!room) return { messages: [], earlier: "start" };
            const all = [...room.before, ...room.lines];
            return {
                earlier: room.earlier,
                messages: room.lines.map((line) => {
                    const answered = line.reply ? all.find((l) => l.id === line.reply) : undefined;
                    return {
                        id: line.id,
                        kind: line.kind,
                        from: this.who(room, line.from),
                        mine: line.from === this.me,
                        at: line.at,
                        text: line.text,
                        reply: line.reply ? { id: line.reply, name: answered ? this.who(room, answered.from).name || `@${answered.from}` : "", mine: answered?.from === this.me, text: answered?.text ?? "" } : null,
                    };
                }),
            };
        }, tell);
    }
    people(handle: string, filter: string, tell: (people: RoomPeople) => void) {
        const text = filter.trim().toLowerCase().replace(/^@/, "");
        return this.watch((): RoomPeople => {
            const room = this.rooms.get(handle);
            if (!room) return { members: [], removed: [] };
            const rank = (m: RoomMember) => (m.tag === "owner" ? 0 : m.tag === "admin" ? 1 : m.tag === "moderator" ? 2 : 3);
            const members = room.people
                .filter((p) => !text || p.name.toLowerCase().includes(text) || p.account.includes(text))
                .map((p, i): RoomMember & { at: number } => ({ ...this.who(room, p.account), rights: this.rights(room, p.account), here: room.present.has(p.account), at: i }))
                .sort((a, b) => rank(a) - rank(b) || a.at - b.at)
                .map(({ at: _at, ...member }) => member);
            return { members, removed: room.removed.map((p) => this.who(room, p.account)) };
        }, tell);
    }
    handle(handle: string, tell: (is: HandleIs) => void) {
        // (What a handle is made of is the rooms' own rule too: the page makes one of what is typed, and a room takes
        // nothing else, whoever hands it.)
        return this.watch((): HandleIs => (handle.length < HANDLE_LEAST ? { is: "bad", why: `At least ${HANDLE_LEAST} characters` } : handle !== asHandle(handle) ? { is: "bad", why: "Small letters, digits, - and _ only" } : this.rooms.has(handle) ? { is: "taken" } : { is: "free" }), tell);
    }

    // ------------------------------------------------------------ what a person does

    private may(room: Room, right: RoomRight) {
        if (room.standing !== "in" || !this.rights(room, this.me).includes(right)) throw new Error("You may not do that in this room.");
    }
    private note(room: Room, text: string) {
        this.line(room, room.lines, this.me, "", (this.now = Math.max(this.now + 1000, Date.now())), { kind: "note", text });
    }
    private async act(intent: string, run: () => void) {
        this.count(intent);
        run();
        this.told();
    }

    join(handle: string) {
        return this.act("join", () => {
            const room = this.find(handle);
            if (room.standing === "removed") throw new Error("You were removed from this room.");
            if (room.standing === "in") return;
            room.standing = "in";
            room.people.push({ account: this.me, name: "" });
            room.present.add(this.me);
            room.count++;
            room.here++;
            room.readTo = room.lines.at(-1)?.id ?? "";
        });
    }
    leave(handle: string) {
        return this.act("leave", () => {
            const room = this.find(handle);
            if (room.owner === this.me) throw new Error("The owner cannot leave the room.");
            if (room.standing !== "in") return;
            room.standing = "out";
            room.people = room.people.filter((p) => p.account !== this.me);
            room.present.delete(this.me);
            room.admins.delete(this.me);
            room.count--;
            room.here--;
        });
    }
    forget(handle: string) {
        return this.act("forget", () => {
            const room = this.find(handle);
            if (room.standing === "removed") room.forgotten = true;
        });
    }
    mute(handle: string, on: boolean) {
        return this.act("mute", () => void (this.find(handle).muted = on));
    }
    read(handle: string) {
        const room = this.rooms.get(handle);
        const newest = room?.lines.at(-1)?.id ?? "";
        if (!room || room.readTo === newest) return;
        room.readTo = newest;
        this.told();
    }
    send(handle: string, text: string, reply: string | null) {
        return this.act("send", () => {
            const room = this.find(handle);
            if (room.standing !== "in") throw new Error("Join the room to write in it.");
            if (room.announce && !tagOf(room.owner === this.me, room.admins.get(this.me))) throw new Error("Only admins can post here.");
            if (!text.trim()) throw new Error("A message has text.");
            const line = this.line(room, room.lines, this.me, text, (this.now = Math.max(this.now + 1000, Date.now())), { reply });
            room.readTo = line.id;
        });
    }
    erase(handle: string, id: string) {
        return this.act("erase", () => {
            const room = this.find(handle);
            const line = room.lines.find((l) => l.id === id);
            if (!line) return;
            if (line.from !== this.me) this.may(room, "delete");
            room.lines = room.lines.filter((l) => l.id !== id);
            if (room.pinned === id) room.pinned = null;
        });
    }
    pin(handle: string, id: string | null) {
        return this.act("pin", () => {
            const room = this.find(handle);
            this.may(room, "pin");
            room.pinned = id;
            if (id) this.note(room, "pinned a message");
        });
    }
    remove(handle: string, account: string) {
        return this.act("remove", () => {
            const room = this.find(handle);
            this.may(room, "remove");
            if (account === room.owner) throw new Error("The owner cannot be removed.");
            if (room.admins.has(account) && room.owner !== this.me) throw new Error("Only the owner removes an administrator.");
            const gone = room.people.find((p) => p.account === account);
            if (!gone) return;
            room.people = room.people.filter((p) => p.account !== account);
            room.removed = [gone, ...room.removed];
            room.admins.delete(account);
            if (room.present.delete(account)) room.here--;
            room.count--;
            this.note(room, `removed ${gone.name || `@${gone.account}`}`);
        });
    }
    letBack(handle: string, account: string) {
        return this.act("letBack", () => {
            const room = this.find(handle);
            this.may(room, "remove");
            room.removed = room.removed.filter((p) => p.account !== account);
        });
    }
    admin(handle: string, account: string, rights: RoomRight[] | null) {
        return this.act("admin", () => {
            const room = this.find(handle);
            this.may(room, "admins");
            if (account === room.owner) throw new Error("The owner keeps every right.");
            if (!room.people.some((p) => p.account === account)) throw new Error("Only a member can be an administrator.");
            if (rights) room.admins.set(account, inOrder(rights));
            else room.admins.delete(account);
        });
    }
    posting(handle: string, on: boolean) {
        return this.act("posting", () => {
            const room = this.find(handle);
            this.may(room, "info");
            room.announce = !on;
        });
    }
    edit(handle: string, to: RoomEdit) {
        return this.act("edit", () => {
            const room = this.find(handle);
            this.may(room, "info");
            if (!to.name.trim()) throw new Error("A room needs a title.");
            room.name = to.name.trim();
            room.about = to.about.trim();
            if (to.picture !== undefined) room.picture = to.picture && drawn(to.picture);
        });
    }
    async create(made: NewRoom) {
        this.count("create");
        if (!made.name.trim()) throw new Error("A room needs a title.");
        if (made.handle.length < HANDLE_LEAST) throw new Error(`A handle has at least ${HANDLE_LEAST} characters.`);
        if (made.handle !== asHandle(made.handle)) throw new Error("A handle is made of small letters, digits, - and _.");
        if (this.rooms.has(made.handle)) throw new Error("That handle is taken.");
        const at = (this.now = Math.max(this.now + 1000, Date.now()));
        const room = this.make(made.handle, made.name.trim(), made.about.trim(), 1, 1, this.me, { picture: made.picture && drawn(made.picture), created: at, standing: "in", earlier: "start" });
        room.people = [{ account: this.me, name: "" }];
        room.present.add(this.me);
        this.told();
        return room.handle;
    }
    earlier(handle: string) {
        this.count("earlier");
        const room = this.rooms.get(handle);
        if (!room || room.earlier === "arriving" || room.earlier === "start") return;
        room.asked++;
        room.earlier = "arriving";
        this.told();
        if (!this.auto) return;
        // (The made-up network: every other asking of a patchy room finds nobody who has them.)
        if (room.patchy && room.asked % 2 === 1) return void setTimeout(() => this.outside.unreachable(handle), 2 * ON_ITS_WAY);
        setTimeout(() => this.outside.earlierArrive(handle, LOT), ON_ITS_WAY);
        setTimeout(() => this.outside.earlierArrive(handle, LOT, true), 2 * ON_ITS_WAY);
    }

    // ------------------------------------------------------------ what others do, said from outside

    outside = {
        /** How often the page said an intent. */
        said: (intent: string) => this.said[intent] ?? 0,
        /** A message somebody else wrote arrives in a room. */
        arrives: (handle: string, account: string, text: string) => {
            const room = this.find(handle);
            this.line(room, room.lines, account, text, (this.now = Math.max(this.now + 1000, Date.now())));
            this.told();
        },
        /** `count` earlier messages arrive from those who hold them; `done`: no more are on their way after these. */
        earlierArrive: (handle: string, count: number, done = false) => {
            const room = this.find(handle);
            room.lines = [...room.before.splice(Math.max(0, room.before.length - count)), ...room.lines];
            room.earlier = room.before.length === 0 ? "start" : done ? "more" : "arriving";
            this.told();
        },
        /** Nobody who is here now holds earlier messages. */
        unreachable: (handle: string) => {
            const room = this.find(handle);
            room.earlier = room.before.length === 0 ? "start" : "none";
            this.told();
        },
        /** Somebody who keeps the room removes the person signed in. */
        removed: (handle: string, why: string) => {
            const room = this.find(handle);
            room.standing = "removed";
            room.why = why;
            room.people = room.people.filter((p) => p.account !== this.me);
            room.removed = [{ account: this.me, name: "" }, ...room.removed];
            room.admins.delete(this.me);
            this.told();
        },
        /** What the person signed in is in a room they are in and do not own: an administrator with these rights; null: a member. */
        rights: (handle: string, rights: RoomRight[] | null) => {
            const room = this.find(handle);
            if (rights) room.admins.set(this.me, inOrder(rights));
            else room.admins.delete(this.me);
            this.told();
        },
        /** A room's messages before the ones held are put where a look needs them: none held but the newest `keep`. */
        hold: (handle: string, keep: number, earlier: Earlier) => {
            const room = this.find(handle);
            const all = [...room.before, ...room.lines];
            room.before = all.slice(0, Math.max(0, all.length - keep));
            room.lines = all.slice(Math.max(0, all.length - keep));
            room.earlier = earlier;
            if (earlier === "start") room.before = [];
            this.told();
        },
    };
}
