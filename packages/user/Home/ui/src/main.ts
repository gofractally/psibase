// `home.<network>` sends the tab on to the dock (./onward.ts) and does nothing else.
import { onward } from "./onward";

window.location.replace(onward(window.location));
