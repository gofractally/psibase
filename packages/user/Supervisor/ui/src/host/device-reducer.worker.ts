import { reduce, type Invocation } from "./device-reducer";

self.onmessage = ({ data }: MessageEvent<Invocation>) => {
    try {
        self.postMessage({ value: reduce(data) });
    } catch {
        self.postMessage({ refused: true });
    }
};
