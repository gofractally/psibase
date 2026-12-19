// The "New shared account" page: see page.ts. Which hooks it has is the build's choice.
import { hooks } from "#hooks";

import { mount } from "./page";

mount(document.getElementById("page")!, hooks);
