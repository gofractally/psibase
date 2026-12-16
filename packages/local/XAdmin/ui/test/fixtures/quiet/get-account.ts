// The chain as the field's check sees it in the test: alice has an account, nobody else has.
export const getAccount = async (who: string) => (who === "alice" ? { accountNum: "alice", authService: "auth-sig" } : undefined);
