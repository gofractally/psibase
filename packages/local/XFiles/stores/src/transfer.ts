// COPY AND MOVE between any two places files are kept.
//
// A copy reads the file from one place and puts it at the other; while the
// bytes pass, their content id is computed, and the copy is good only if
// the place it went to answers the same id. A MOVE is a copy, then the file
// is READ BACK from where it went and its id computed again, and only then
// is it deleted where it was: nothing is deleted on a host's or a browser's
// word that it has something.
//
// Every step is written down first (`Journal`: on this device), so a move
// that was cut off (the tab closed, the network went) is picked up where it
// was: a copy that did not finish is made again from the start of that file
// (what a host already holds of it is not kept twice); a file that was
// verified is never copied again; a delete that was due is done.
import { FileId } from "@psibase/common-lib/cid";
import { type Bytes, type FileInfo, type PutResume, type Store, StoreState } from "./types";

export type Conflict = "ask" | "replace" | "keep-both" | "skip";

export type Job = {
    id: string;
    kind: "copy" | "move";
    from: string;
    to: string;
    path: string;
    toPath: string;
    /** "copying" | "verifying" | "deleting" | "done" | "skipped" */
    phase: string;
    size: number;
    /** The file's content id, once known. */
    cid: string;
    /** A host: keep it sealed. */
    sealed: boolean;
    error: string;
    /** A copy to a host that was cut off: how far it got (the next run stores only what is missing). */
    resume?: PutResume;
};

export interface Journal {
    load(): Job[];
    save(jobs: Job[]): void;
}

/** The journal in the browser's storage for this site. */
export const localJournal = (storage: Pick<Storage, "getItem" | "setItem">, key = "files.transfers.v1"): Journal => ({
    load() {
        try {
            const jobs = JSON.parse(storage.getItem(key) ?? "[]") as Job[];
            return Array.isArray(jobs) ? jobs : [];
        } catch {
            return [];
        }
    },
    save(jobs) {
        storage.setItem(key, JSON.stringify(jobs));
    },
});

export const memoryJournal = (): Journal & { jobs: Job[] } => {
    const journal = {
        jobs: [] as Job[],
        load: () => journal.jobs.map((job) => ({ ...job })),
        save: (jobs: Job[]) => {
            journal.jobs = jobs.map((job) => ({ ...job }));
        },
    };
    return journal;
};

/** There is another file of that name where this one is going: the person decides. */
export class NameTaken extends Error {
    constructor(
        readonly path: string,
        readonly there: FileInfo,
    ) {
        super(`${path} is already there, and it is another file`);
    }
}

export type Progress = (job: Job, done: number) => void;

/** `name (2).ext`, `name (3).ext`, …: the first that is free. */
export const freeName = async (store: Store, path: string): Promise<string> => {
    const slash = path.lastIndexOf("/");
    const [folder, name] = [path.slice(0, slash + 1), path.slice(slash + 1)];
    const dot = name.lastIndexOf(".");
    const [stem, ending] = dot > 0 ? [name.slice(0, dot), name.slice(dot)] : [name, ""];
    for (let n = 2; n < 1000; n++) {
        const candidate = `${folder}${stem} (${n})${ending}`;
        if (!(await store.stat(candidate))) return candidate;
    }
    throw new Error("no free name");
};

/** The content id of what a place holds at a path, computed from the bytes it hands out. */
export const readBack = async (store: Store, path: string): Promise<{ cid: string; size: number }> => {
    const id = new FileId();
    for await (const piece of store.get(path)) await id.add(piece);
    return { cid: await id.finish(), size: id.size };
};

export class Transfers {
    constructor(
        private stores: () => Store[],
        private journal: Journal,
        private onProgress: Progress = () => {},
    ) {}

    private store(id: string): Store {
        const store = this.stores().find((s) => s.id === id);
        if (!store) throw new StoreState("gone", `${id} is not one of your places now`);
        return store;
    }

    private update(job: Job): void {
        const jobs = this.journal.load();
        const at = jobs.findIndex((j) => j.id === job.id);
        if (at < 0) jobs.push(job);
        else jobs[at] = job;
        this.journal.save(jobs);
    }

    /** What was begun and is not done: for "Continue" after the page comes back. */
    pending(): Job[] {
        return this.journal.load().filter((job) => job.phase !== "done" && job.phase !== "skipped");
    }

    /** Forgets what is done. */
    tidy(): void {
        this.journal.save(this.pending());
    }

    async copy(from: Store, path: string, to: Store, toPath = path, conflict: Conflict = "ask", sealed = true): Promise<Job> {
        return this.begin("copy", from, path, to, toPath, conflict, sealed);
    }

    async move(from: Store, path: string, to: Store, toPath = path, conflict: Conflict = "ask", sealed = true): Promise<Job> {
        return this.begin("move", from, path, to, toPath, conflict, sealed);
    }

    private async begin(kind: "copy" | "move", from: Store, path: string, to: Store, toPath: string, conflict: Conflict, sealed: boolean): Promise<Job> {
        if (from.id === to.id && path === toPath) throw new Error("that is where it is");
        const source = await from.stat(path);
        if (!source) throw new Error(`${path} is not at ${from.name}`);
        // A place that cannot say a file's id without reading it (the chain, of a file stored compressed): read once to know.
        if (!source.cid) Object.assign(source, await readBack(from, path));
        const job: Job = { id: `${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 8)}`, kind, from: from.id, to: to.id, path, toPath, phase: "copying", size: source.size, cid: source.cid, sealed, error: "" };
        // A NAME THAT IS TAKEN. The same file (the same content id): there is nothing to copy. Another file: the person's choice.
        const there = await to.stat(toPath);
        if (there) {
            if (source.cid && there.cid === source.cid) {
                job.phase = kind === "move" ? "verifying" : "done";
            } else if (conflict === "skip") {
                job.phase = "skipped";
                this.update(job);
                return job;
            } else if (conflict === "keep-both") {
                job.toPath = await freeName(to, toPath);
            } else if (conflict !== "replace") {
                throw new NameTaken(toPath, there);
            }
        }
        this.update(job);
        return this.run(job);
    }

    /** Takes a job from where it was. */
    async run(job: Job): Promise<Job> {
        const from = this.store(job.from);
        const to = this.store(job.to);
        try {
            if (job.phase === "copying") {
                const id = new FileId();
                const passing: Bytes = (async function* () {
                    for await (const piece of from.get(job.path)) {
                        await id.add(piece);
                        yield piece;
                    }
                })();
                const put = await to.put(job.toPath, job.size, passing, {
                    sealed: job.sealed,
                    expect: job.cid || undefined,
                    onProgress: (done) => this.onProgress(job, done),
                    // To a host: each part is written down before it is stored, so a cut is gone on from.
                    ...(to.kind === "host"
                        ? {
                              resume: job.resume,
                              onPart: (state: PutResume) => {
                                  job.resume = state.parts.length ? state : undefined;
                                  this.update(job);
                              },
                          }
                        : {}),
                });
                job.resume = undefined;
                const read = await id.finish();
                // What left one place is what arrived at the other.
                if (put.cid !== read || (job.cid && job.cid !== read)) {
                    await to.delete(job.toPath).catch(() => undefined);
                    throw new Error(`${job.path}: the copy at ${to.name} is not the file that was read`);
                }
                job.cid = read;
                job.size = put.size;
                job.phase = job.kind === "move" ? "verifying" : "done";
                this.update(job);
            }
            if (job.phase === "verifying") {
                // A MOVE: read back from where it went, whole, before anything is deleted.
                const back = await readBack(to, job.toPath);
                const source = job.cid || (await readBack(from, job.path)).cid;
                if (back.cid !== source) throw new Error(`${job.toPath} at ${to.name} did not read back as the file: nothing was deleted`);
                job.cid = source;
                job.phase = "deleting";
                this.update(job);
            }
            if (job.phase === "deleting") {
                await from.delete(job.path);
                job.phase = "done";
                this.update(job);
            }
            job.error = "";
        } catch (error) {
            job.error = error instanceof Error ? error.message : String(error);
            this.update(job);
            throw error;
        }
        return job;
    }

    /** Stops a job for good and forgets it: what a cut-off copy stored at a host is taken away there. */
    async cancel(id: string): Promise<void> {
        const job = this.journal.load().find((j) => j.id === id);
        if (!job) return;
        if (job.resume) {
            const to = this.stores().find((s) => s.id === job.to) as (Store & { abandon?: (resume: PutResume) => Promise<void> }) | undefined;
            await to?.abandon?.(job.resume);
        }
        this.journal.save(this.journal.load().filter((j) => j.id !== id));
    }

    /** Continues everything that was cut off. What cannot be continued stays, with its reason. */
    async resume(): Promise<Job[]> {
        const done: Job[] = [];
        for (const job of this.pending()) done.push(await this.run(job).catch(() => job));
        return done;
    }
}

/** The other places that hold the same file (the same content id), by name: "also kept at …". */
export const alsoAt = (lists: { store: Store; files: FileInfo[] }[], here: string, cid: string): string[] =>
    cid ? lists.filter((l) => l.store.id !== here && l.files.some((f) => f.cid === cid)).map((l) => l.store.name) : [];
