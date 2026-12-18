// The shared query client's defaults (@shared/lib/query-client.ts,
// gofractally/psibase#2583), held by what the library does with them: a
// query watched as a mounted component watches it, and the reads counted.
// shared-ui has no test runner of its own, so the cases live with the page
// that has the most queries on the client.
import {
    QueryObserver,
    focusManager,
    onlineManager,
} from "@tanstack/react-query";
import { afterAll, afterEach, beforeAll, describe, expect, it } from "vitest";

import { queryClient } from "@shared/lib/query-client";

let n = 0;
const reads = (answer: () => unknown = () => "answer") => {
    const key = ["query-client.test", n++];
    const made = { count: 0 };
    const options = {
        queryKey: key,
        queryFn: async () => {
            made.count++;
            return answer();
        },
    };
    return { key, made, options };
};
/** Mounts a watcher, as a component that shows the query does; the answer is what unmounts it. */
const mount = (options: ConstructorParameters<typeof QueryObserver>[1]) =>
    new QueryObserver(queryClient, options).subscribe(() => {});
/** Lets every started read finish (none here waits on a timer). */
const settled = async () => {
    for (let i = 0; i < 5; i++) await new Promise((done) => setTimeout(done, 0));
};

// As the page's provider does: this is what makes the client hear of the window and the network at all.
beforeAll(() => queryClient.mount());
afterAll(() => queryClient.unmount());
afterEach(() => {
    queryClient.clear();
    focusManager.setFocused(undefined);
    onlineManager.setOnline(true);
});

describe("the shared query client reads only when asked", () => {
    it("says its defaults", () => {
        const { staleTime, ...rest } =
            queryClient.getDefaultOptions().queries ?? {};
        expect(rest).toEqual({
            refetchOnWindowFocus: false,
            refetchOnReconnect: false,
            refetchOnMount: true,
            retry: 1,
            retryDelay: 0,
        });
        expect(typeof staleTime).toBe("function");
    });

    // (A query that calls its answer stale at once, as many pages' do:
    // the one the library's own default would read again here.)
    it("does not read again when the window is focused", async () => {
        const { made, options } = reads();
        const unmount = mount({ ...options, staleTime: 0 });
        await settled();
        expect(made.count).toBe(1);
        focusManager.setFocused(false);
        focusManager.setFocused(true);
        await settled();
        expect(made.count).toBe(1);
        unmount();
    });

    it("does not read again when the network comes back", async () => {
        const { made, options } = reads();
        const unmount = mount({ ...options, staleTime: 0 });
        await settled();
        onlineManager.setOnline(false);
        onlineManager.setOnline(true);
        await settled();
        expect(made.count).toBe(1);
        unmount();
    });

    it("does not read again because a component mounted", async () => {
        const { made, options } = reads();
        mount(options)();
        await settled();
        const second = mount(options);
        const third = mount(options);
        await settled();
        expect(made.count).toBe(1);
        second();
        third();
    });

    it("reads on mount what was invalidated while nothing showed it", async () => {
        const { key, made, options } = reads();
        mount(options)();
        await settled();
        await queryClient.invalidateQueries({ queryKey: key });
        expect(made.count).toBe(1);
        const unmount = mount(options);
        await settled();
        expect(made.count).toBe(2);
        unmount();
    });

    it("reads at once what is invalidated while it is shown", async () => {
        const { key, made, options } = reads();
        const unmount = mount(options);
        await settled();
        await queryClient.invalidateQueries({ queryKey: key });
        expect(made.count).toBe(2);
        unmount();
    });

    it("reads a query that holds only its initial data", async () => {
        const { key, made, options } = reads(() => ["read"]);
        const unmount = mount({ ...options, initialData: [] });
        await settled();
        expect(made.count).toBe(1);
        expect(queryClient.getQueryData(key)).toEqual(["read"]);
        unmount();
        // And, read once, it is an answer like any other.
        mount({ ...options, initialData: [] })();
        await settled();
        expect(made.count).toBe(1);
    });

    it("reads a query with initial data when it is enabled later", async () => {
        const { made, options } = reads(() => ["read"]);
        const watcher = new QueryObserver(queryClient, {
            ...options,
            initialData: [],
            enabled: false,
        });
        const unmount = watcher.subscribe(() => {});
        await settled();
        expect(made.count).toBe(0);
        watcher.setOptions({ ...options, initialData: [], enabled: true });
        await settled();
        expect(made.count).toBe(1);
        unmount();
    });

    it("asks a failed read once more, at once, then says the error, and asks again on the next mount", async () => {
        let fail = true;
        const { key, made, options } = reads(() => {
            if (fail) throw new Error("refused");
            return "answer";
        });
        const unmount = mount(options);
        await settled();
        // Two, and no third: not a loop, and nothing left waiting on a clock.
        expect(made.count).toBe(2);
        expect(queryClient.getQueryState(key)?.status).toBe("error");
        expect(queryClient.getQueryState(key)?.fetchStatus).toBe("idle");
        unmount();
        fail = false;
        const again = mount(options);
        await settled();
        expect(made.count).toBe(3);
        expect(queryClient.getQueryData(key)).toBe("answer");
        again();
    });

    it("shows the answer when only the first attempt failed", async () => {
        const { key, made, options } = reads(() => {
            if (made.count === 1) throw new Error("refused once");
            return "answer";
        });
        const unmount = mount(options);
        await settled();
        expect(made.count).toBe(2);
        expect(queryClient.getQueryState(key)?.status).toBe("success");
        expect(queryClient.getQueryData(key)).toBe("answer");
        unmount();
    });

    it("leaves a query's own choice alone", async () => {
        const { made, options } = reads();
        mount({ ...options, staleTime: 0 })();
        await settled();
        const unmount = mount({ ...options, staleTime: 0 });
        await settled();
        expect(made.count).toBe(2);
        unmount();
    });
});
