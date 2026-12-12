
# Escrow

A buyer's payment, held for a seller until both are content.

## What you can do

- **Open a deal.** As the buyer you name the seller, an agent, a token,
  an amount and a term. The amount leaves your balance and is held for
  the deal: neither side can spend it meanwhile.
- **Release or refund.** The buyer releases what is held to the seller;
  the seller refunds it to the buyer. Either may do so in part.
- **Settle.** Either side proposes how to divide what is held, and the
  other accepts.
- **Call the agent.** If the two cannot agree, either files a dispute,
  and the agent named in the deal divides what is held. An agent sees
  nothing of a deal before that.
- **Be an agent.** Any account may register as one, with a line about
  itself; buyers choose among the registered agents.

## What it keeps

What is held is kept by the token service in an account of the escrow's
for that one deal. A deal that is over leaves the chain's state; its
steps stay in the history of the accounts it named.

Development software: not audited.
