// Compiling with the provider's tools.
//
// A provider offers a directory of tools: compilers built for WebAssembly
// and what they need. A job mounts it read-only at /tools. A compiler in
// this sandbox cannot start another program, so building is two jobs: the
// compiler writes object files, then the linker makes the program from the
// compiler's output. Each is an ordinary job, reserved and reported like any
// other, and what each made stays with that job.

import { type Entry, directoryAt, listDirectory } from "@/hooks/use-home";

import { type Job } from "@shared/lib/plugins/ipfs";

import { type Progress, runJob } from "./jobs";

export interface Toolbox {
    provider: string;
    root: string;
    size: number;
    programs: Map<string, Entry>;
    rustLibs: string[];
    /** Whether what a C++ psibase service builds against is offered */
    serviceSdk: boolean;
}

const RUST_LIB = ["rust", "lib", "rustlib", "wasm32-wasip1", "lib"];

/** Reads what a provider offers. */
export const openToolbox = async (provider: string, root: string, size: number): Promise<Toolbox> => {
    const bin = await listDirectory(await directoryAt(root, ["bin"]));
    const rustDir = await directoryAt(root, RUST_LIB);
    const rustLibs = rustDir
        ? (await listDirectory(rustDir)).filter((e) => e.name.endsWith(".rlib")).map((e) => e.name)
        : [];
    const serviceSdk = !!(await directoryAt(root, ["psibase", "lib"]));
    return { provider, root, size, programs: new Map(bin.map((e) => [e.name, e])), rustLibs, serviceSdk };
};

export const canCompile = (name: string, tools: Toolbox | undefined | null): boolean => {
    if (!tools || !tools.programs.has("wasm-ld.wasm")) return false;
    if (/\.(cpp|cc|cxx|c)$/.test(name)) return tools.programs.has("clang.wasm");
    if (/\.rs$/.test(name)) return tools.programs.has("rustc.wasm") && tools.rustLibs.length > 0;
    return false;
};

/** A directory to run over: its content id and the size it is held at. */
export interface Tree {
    root: string;
    size: number;
}

const job = (tools: Toolbox, program: string, tree: Tree, args: string[], keep: string[]): Job => {
    const wasm = tools.programs.get(program)!;
    return {
        wasm: wasm.cid,
        wasmSize: BigInt(wasm.size),
        args,
        env: [],
        root: tree.root,
        rootSize: BigInt(tree.size),
        keep,
        memory: 3n * 1024n * 1024n * 1024n,
        mounts: [{ path: "/tools", root: tools.root, size: BigInt(tools.size) }],
    };
};

const CXX = "/tools/cxx";
const SDK = "/tools/psibase";

/** Whether C++ source is a psibase service: it is built and linked differently from a program. */
export const isServiceSource = (name: string, text: string) =>
    /\.(cpp|cc|cxx)$/.test(name) && /PSIBASE_DISPATCH\s*\(/.test(text);
const RUST = "/tools/" + RUST_LIB.join("/");

/**
 * The command lines of a build. The same ones are used whether the commands
 * run as jobs on a provider or in this browser.
 */
export const commands = {
    clang: (source: string, object: string, cxx: boolean) => [
        cxx ? "clang++" : "clang", ...(cxx ? ["--driver-mode=g++"] : []),
        "--target=wasm32-wasip1", `--sysroot=${CXX}/share/wasi-sysroot`,
        `-resource-dir=${CXX}/lib/clang/22`, "-O1", "-fno-exceptions",
        "-c", source, "-o", object,
    ],
    linkC: (object: string, out: string, cxx: boolean) => [
        "wasm-ld", "-m", "wasm32",
        `-L${CXX}/lib/clang/22/lib/wasm32-unknown-wasip1`,
        `-L${CXX}/share/wasi-sysroot/lib/wasm32-wasip1`,
        `${CXX}/share/wasi-sysroot/lib/wasm32-wasip1/crt1-command.o`,
        object, ...(cxx ? ["-lc++", "-lc++abi"] : []), "-lc",
        `${CXX}/lib/clang/22/lib/wasm32-unknown-wasip1/libclang_rt.builtins.a`,
        "-o", out,
    ],
    // A psibase service: C++23 against the psibase headers, with the
    // options the SDK's own build uses.
    service: (source: string, object: string) => [
        "clang++", "--driver-mode=g++", "--target=wasm32-wasip1", `--sysroot=${SDK}/sysroot`,
        `-resource-dir=${CXX}/lib/clang/22`, "-std=c++23",
        "-DPSIO_CODEC_ABORT_HANDLER=psibase_psio_codec_abort", "-DPSIO_EXCEPTIONS_ENABLED=0",
        "-DPSIO_HAVE_SIMDJSON=0", "-DCOMPILING_SERVICE", "-DCOMPILING_WASM",
        "-msign-ext", "-mnontrapping-fptoint", "-msimd128", "-mbulk-memory", "-mwide-arithmetic",
        "-fno-exceptions", "-mthread-model", "single", "-O3",
        `-I${SDK}/include`, `-I${SDK}/boost`, "-c", source, "-o", object,
    ],
    // Not a command-line program: it is entered at `start` and `called`,
    // and brings its own small C library.
    linkService: (object: string, out: string) => [
        "wasm-ld", "-m", "wasm32", "--stack-first", "--entry", "start", "--export=called",
        "-z", "stack-size=8192", "--no-merge-data-segments", "--strip-all",
        `-L${SDK}/sysroot/lib/wasm32-wasip1`, `-L${SDK}/lib`, object,
        `${SDK}/lib/libpsibase-service-base.a`, `${SDK}/lib/libpsibase.a`,
        `${SDK}/lib/libcrypto.a`, `${SDK}/lib/libz.a`,
        "-lc++", "-lc++abi-replacements", "-lc-simple-malloc",
        `${SDK}/lib/libpsibase-service-wasi-polyfill.a`,
        `${CXX}/lib/clang/22/lib/wasm32-unknown-wasip1/libclang_rt.builtins.a`, "-o", out,
    ],
    rustc: (source: string, objects: string) => [
        "rustc", "--sysroot", "/tools/rust", "--target", "wasm32-wasip1",
        "-C", "save-temps", "-C", "panic=abort", "-C", "opt-level=1",
        "-C", "codegen-units=1", "--out-dir", objects, source,
    ],
    linkRust: (tools: Toolbox, objects: string[], out: string) => [
        "wasm-ld", "-m", "wasm32", "--gc-sections", "-z", "stack-size=1048576",
        "--stack-first", `${RUST}/self-contained/crt1-command.o`, ...objects,
        ...tools.rustLibs.map((n) => `${RUST}/${n}`),
        `${RUST}/self-contained/libc.a`, "-o", out,
    ],
};

/** The names a build of the source at `path` uses. */
export const names = (path: string[]) => {
    const file = path[path.length - 1]!;
    const dir = path.slice(0, -1);
    const base = file.replace(/\.[^.]+$/, "");
    return {
        file,
        dir,
        rust: file.endsWith(".rs"),
        cxx: !file.endsWith(".c"),
        at: (name: string) => "/" + [...dir, name].join("/"),
        rel: (name: string) => [...dir, name].join("/"),
        object: `${base}.o`,
        objects: `${base}.objects`,
        out: `${base}.wasm`,
    };
};

/**
 * Compiles the source file at `path` under `tree` and links it into a
 * program beside it, as two jobs on the provider. Returns the number of the
 * job whose output has the program, and the program's name.
 */
export const compile = async (
    account: string,
    tools: Toolbox,
    tree: Tree,
    path: string[],
    outputs: (id: number) => Promise<Tree>,
    say: Progress,
    service = false,
): Promise<{ job: number; program: string }> => {
    const n = names(path);
    if (service) {
        say(`Compiling ${n.file} as a psibase service`);
        const first = await runJob(
            account,
            tools.provider,
            job(tools, "clang.wasm", tree, commands.service(n.at(n.file), n.at(n.object)), [n.rel(n.object)]),
            say,
        );
        say(`Linking ${n.out}`);
        const second = await runJob(
            account,
            tools.provider,
            job(tools, "wasm-ld.wasm", await outputs(first.id), commands.linkService(n.at(n.object), n.at(n.out)), [
                n.rel(n.out),
            ]),
            say,
        );
        return { job: second.id, program: n.out };
    }
    if (n.rust) {
        say(`Compiling ${n.file} with rustc`);
        const first = await runJob(
            account,
            tools.provider,
            job(tools, "rustc.wasm", tree, commands.rustc(n.at(n.file), n.at(n.objects)), [
                `${n.rel(n.objects)}/*.o`,
            ]),
            say,
        );
        const built = await outputs(first.id);
        const made = await listDirectory(await directoryAt(built.root, [...n.dir, n.objects]));
        const objs = made
            .filter((e) => e.name.endsWith(".o"))
            .map((e) => n.at(`${n.objects}/${e.name}`));
        if (objs.length === 0) throw new Error("rustc made no object files");
        say(`Linking ${n.out}`);
        const second = await runJob(
            account,
            tools.provider,
            job(tools, "wasm-ld.wasm", built, commands.linkRust(tools, objs, n.at(n.out)), [n.rel(n.out)]),
            say,
        );
        return { job: second.id, program: n.out };
    }
    say(`Compiling ${n.file} with clang`);
    const first = await runJob(
        account,
        tools.provider,
        job(tools, "clang.wasm", tree, commands.clang(n.at(n.file), n.at(n.object), n.cxx), [n.rel(n.object)]),
        say,
    );
    say(`Linking ${n.out}`);
    const second = await runJob(
        account,
        tools.provider,
        job(tools, "wasm-ld.wasm", await outputs(first.id), commands.linkC(n.at(n.object), n.at(n.out), n.cxx), [
            n.rel(n.out),
        ]),
        say,
    );
    return { job: second.id, program: n.out };
};

/** Runs a program over a directory; what it writes is kept with the job. */
export const run = async (
    account: string,
    provider: string,
    tree: Tree,
    program: { name: string; cid: string; size: number },
    args: string[],
    say: Progress,
) =>
    runJob(
        account,
        provider,
        {
            wasm: program.cid,
            wasmSize: BigInt(program.size),
            args: [program.name, ...args],
            env: [],
            root: tree.root,
            rootSize: BigInt(tree.size),
            keep: ["**"],
            memory: 1024n * 1024n * 1024n,
            mounts: [],
        },
        say,
    );
