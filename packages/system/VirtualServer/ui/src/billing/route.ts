import { useEffect, useState } from "react";

/** Where the page is: `#/host/psiber?sheet=add` is parts ["host", "psiber"] and the question `sheet=add`. */
export type Route = { parts: string[]; asked: URLSearchParams };

const read = (): Route => {
    const [place, question = ""] = window.location.hash.replace(/^#\/?/, "").split("?");
    return { parts: place.split("/").filter(Boolean), asked: new URLSearchParams(question) };
};

export const go = (to: string) => {
    window.location.hash = to;
};

export const useRoute = (): Route => {
    const [route, setRoute] = useState(read);
    useEffect(() => {
        const changed = () => setRoute(read());
        window.addEventListener("hashchange", changed);
        return () => window.removeEventListener("hashchange", changed);
    }, []);
    return route;
};
