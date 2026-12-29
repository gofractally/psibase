import { fillRandom, serveRunner } from "./runner-core";

self.onmessage = (event: MessageEvent<{ port: MessagePort }>) => {
    self.onmessage = null;
    serveRunner(event.data.port, fillRandom);
};
