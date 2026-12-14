// Bytes as something an `<img>` or a download can be pointed at: an object
// URL of the page's own, made when asked for and REVOKED when the part of
// the screen that showed it goes (or shows other bytes).
import { useEffect, useState } from "react";

export const blobUrl = (bytes: Uint8Array, mime: string): string => URL.createObjectURL(new Blob([bytes as BlobPart], { type: mime }));

/** The address of what `load` answers, for as long as the component is shown; "" until it has come; null where it did not. */
export const useBlobUrl = (load: (() => Promise<Uint8Array>) | null, mime: string, key: string): string | null => {
    const [url, setUrl] = useState<string | null>("");
    useEffect(() => {
        if (!load) return;
        let made = "";
        let shown = true;
        load().then(
            (bytes) => {
                if (!shown) return;
                made = blobUrl(bytes, mime);
                setUrl(made);
            },
            () => shown && setUrl(null),
        );
        return () => {
            shown = false;
            if (made) URL.revokeObjectURL(made);
        };
        // (`load` is made anew at each draw: `key` says which bytes.)
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [key, mime]);
    return url;
};
