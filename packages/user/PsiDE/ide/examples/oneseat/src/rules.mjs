// Each attempt produces a new message. Only a valid attempt changes the owner.
export function attempt(owner, guest, action) {
  if (action === "reserve") {
    if (owner) return { owner, notice: "Already reserved" };
    return { owner: guest, notice: guest + " reserved the seat." };
  }
  if (action === "cancel") {
    if (guest !== owner) return { owner, notice: "Only the holder can cancel" };
    return { owner: null, notice: guest + " released the seat." };
  }
  throw new Error("Unknown action");
}
