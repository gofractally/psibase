const I32 = 0x7f;
const I64 = 0x7e;

const leb = (value: number): number[] => {
    const out: number[] = [];
    do {
        const byte = value & 0x7f;
        value >>>= 7;
        out.push(value ? byte | 0x80 : byte);
    } while (value);
    return out;
};

const sleb = (value: bigint): number[] => {
    const out: number[] = [];
    for (;;) {
        const byte = Number(value & 0x7fn);
        value >>= 7n;
        if ((value === 0n && !(byte & 0x40)) || (value === -1n && byte & 0x40)) return [...out, byte];
        out.push(byte | 0x80);
    }
};

const vec = (items: number[][]) => [...leb(items.length), ...items.flat()];
const text = (value: string) => [...leb(value.length), ...Array.from(value, (c) => c.charCodeAt(0))];
const section = (id: number, body: number[]) => [id, ...leb(body.length), ...body];
const fn = (params: number[], results: number[]) => [0x60, ...leb(params.length), ...params, ...leb(results.length), ...results];
const body = (code: number[]) => [...leb(code.length + 2), 0x00, ...code, 0x0b];

const i32 = (value: number) => [0x41, ...sleb(BigInt(value))];
const i64 = (value: bigint) => [0x42, ...sleb(BigInt.asIntN(64, value))];
const local = (index: number) => [0x20, index];
const store32 = [0x36, 0x02, 0x00];
const EXTEND = 0xad;
const SHL64 = 0x86;
const OR64 = 0x84;
const ADD = 0x6a;
const SUB = 0x6b;

const span = (at: number[], length: number[]) => [...at, EXTEND, ...i64(32n), SHL64, ...length, EXTEND, OR64];
export const answerAt = (at: number, length: number) => i64((BigInt(at) << 32n) | BigInt(length));

const METHOD = 0;
const INPUT = 2;
const INPUT_LENGTH = 3;
const before = (bytes: number) => [...local(INPUT), ...i32(bytes), SUB];
const methodBegins = (letter: string) => [...local(METHOD), 0x2d, 0x00, 0x00, ...i32(letter.charCodeAt(0)), 0x46];

const WRAP_REVEAL_OR_ECHO = [
    ...methodBegins("w"),
    ...[0x04, I64],
    ...[...before(8), ...i32(1), ...store32],
    ...[...before(4), ...local(INPUT_LENGTH), ...store32],
    ...span(before(8), [...local(INPUT_LENGTH), ...i32(8), ADD]),
    0x05,
    ...methodBegins("r"),
    ...[0x04, I64],
    ...[...before(4), ...i32(0), ...store32],
    ...span(before(4), [...local(INPUT_LENGTH), ...i32(4), ADD]),
    0x05,
    ...span(local(INPUT), local(INPUT_LENGTH)),
    0x0b,
    0x0b,
];

const SCRATCH = 2040;

export const RUN = {
    wrapRevealOrEcho: WRAP_REVEAL_OR_ECHO,
    declines: (code: number) => i64(BigInt(code)),
    traps: [0x00],
    neverEnds: [0x03, 0x40, 0x0c, 0x00, 0x0b, 0x00],
    answersOutsideItsMemory: answerAt(0x7fff0000, 16),
    answersNoList: answerAt(SCRATCH, 2),
    answersEightRandomBytes: [...i32(SCRATCH + 4), ...i32(8), 0x10, 0x00, ...answerAt(SCRATCH, 12)],
    answersHowOftenItsInstanceRan: [0x23, 0x01, ...i32(1), ADD, 0x24, 0x01, ...i32(SCRATCH + 4), 0x23, 0x01, ...store32, ...answerAt(SCRATCH, 8)],
    answersNoRecordsAndNoResult: answerAt(SCRATCH, 4),
    answersNothingAtAll: answerAt(SCRATCH, 0),
};

const DROP = 0x1a;
const CALL = 0x10;
const asked = [...local(METHOD), ...local(1), ...local(INPUT), ...local(INPUT_LENGTH)];

export const CALLS = {
    andAnswersWhatItSaid: (library: number) => [...asked, CALL, library],
    twiceAndAnswersWhatItSaidLast: (library: number) => [...asked, CALL, library, DROP, ...asked, CALL, library],
    andAnswersNothingOfIt: (library: number) => [...asked, CALL, library, DROP, ...RUN.answersNoRecordsAndNoResult],
    andAnswersTheNumberItGot: (library: number) => [...i32(SCRATCH + 4), ...asked, CALL, library, 0x37, 0x03, 0x00, ...answerAt(SCRATCH, 12)],
    withInputAt: (library: number, at: number, length: number) => [...local(METHOD), ...local(1), ...i32(at), ...i32(length), CALL, library, DROP, ...RUN.answersNoRecordsAndNoResult],
    withMethodAt: (library: number, at: number, length: number) => [...i32(at), ...i32(length), ...local(INPUT), ...local(INPUT_LENGTH), CALL, library, DROP, ...RUN.answersNoRecordsAndNoResult],
    withItsInputAsTheMethod: (library: number) => [...local(INPUT), ...local(INPUT_LENGTH), ...local(INPUT), ...local(INPUT_LENGTH), CALL, library],
};

export const libraryName = (hash: string, from = "tools", module = "prove") => `lib:${from}/${module}@${hash}`;

export interface Shape {
    run?: number[];
    imports?: ("random" | "clock" | "memory" | { library: string; field?: string; table?: true })[];
    start?: boolean;
    memory?: number[] | null;
    without?: string;
    version?: number;
    noRoom?: boolean;
    onlyChangesTheHash?: number;
}

const IMPORT = {
    random: [...text("sealed"), ...text("random"), 0x00, 3],
    clock: [...text("env"), ...text("now"), 0x00, 1],
    memory: [...text("env"), ...text("memory"), 0x02, 0x01, 1, 16],
};

const imported = (one: NonNullable<Shape["imports"]>[number]) =>
    typeof one === "string" ? IMPORT[one] : [...text(one.library), ...text(one.field ?? "run"), ...(one.table ? [0x01, 0x70, 0x00, 0x00] : [0x00, 2])];

export const sealedModule = (shape: Shape = {}): Uint8Array => {
    const imports = shape.imports ?? [];
    const first = imports.filter((one) => (typeof one === "string" ? one !== "memory" : !one.table)).length;
    const [alloc, version, run, nothing] = [first, first + 1, first + 2, first + 3];
    const exported = [
        ["memory", 0x02, 0],
        ["alloc", 0x00, alloc],
        ["version", 0x00, version],
        ["run", 0x00, run],
    ].filter(([name]) => name !== shape.without) as [string, number, number][];
    const memory = shape.memory === undefined ? [0x01, 1, 16] : shape.memory;
    return Uint8Array.from([
        ...[0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00],
        ...section(1, vec([fn([I32], [I32]), fn([], [I32]), fn([I32, I32, I32, I32], [I64]), fn([I32, I32], []), fn([], [])])),
        ...(imports.length ? section(2, vec(imports.map(imported))) : []),
        ...section(3, vec([[0], [1], [2], [4]])),
        ...(memory ? section(5, vec([memory])) : []),
        ...section(6, vec([[I32, 0x01, ...i32(1024), 0x0b], [I32, 0x01, ...i32(0), 0x0b]])),
        ...section(7, vec(exported.map(([name, kind, index]) => [...text(name), kind, index]))),
        ...(shape.start ? section(8, leb(nothing)) : []),
        ...section(
            10,
            vec([
                body(shape.noRoom ? i32(0) : [0x23, 0x00, ...i32(8), ADD, 0x23, 0x00, ...local(0), ADD, ...i32(8), ADD, 0x24, 0x00]),
                body(i32(shape.version ?? 1)),
                body(shape.run ?? WRAP_REVEAL_OR_ECHO),
                body([]),
            ]),
        ),
        ...(shape.onlyChangesTheHash === undefined ? [] : section(0, [...text("mark"), shape.onlyChangesTheHash])),
    ]);
};
