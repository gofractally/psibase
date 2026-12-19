// The page of the account in use: see owner.ts. Which hooks it has is the build's choice.
import { hooks } from "#hooks";

import { mountOwner } from "./owner";

mountOwner(document.getElementById("page")!, hooks);
