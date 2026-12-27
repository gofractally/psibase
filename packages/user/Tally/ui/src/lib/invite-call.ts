import { z } from "zod";

const preparedInvite = z.object({
    token: z.string().min(1),
    data: z.object({
        id: z.number().int().min(0).max(0xffffffff),
        payload: z.string().min(1),
    }),
});

// Supervisor replays the entire signing call after the vault answers. Generate
// randomness in a separate, unsigned call and never pass the claim token back.
export async function inviteCall(
    call: (method: string, params: unknown[]) => Promise<unknown>,
    method: string,
    params: unknown[],
) {
    const batch = method === "createInvitedGroup";
    const count = batch ? z.array(z.string()).max(16).parse(params[2]).length : 1;
    const prepared = z.array(preparedInvite).length(count).parse(
        await call("prepareInvites", [count]),
    );
    const data = prepared.map((invite) => invite.data);
    await call(method, [...params, batch ? data : data[0]]);
    const links = prepared.map(({ token, data }) => ({
        inviteId: data.id,
        inviteToken: token,
    }));
    return batch ? links : links[0];
}
