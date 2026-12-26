# AI

Opening a connected provider in the model picker requests its model list. These requests count toward any Vault request limit. The list stays in AI. Only models you add and share become visible to other apps.

Sharing lets an app discover the provider and model names you select, including available capabilities, limits and estimated token prices. Your choices persist on this device across sessions. The app needs separate permission to use each model. You can change sharing and revoke permissions in AI.

Only connect providers you trust. Apps you authorize choose what to send within the approved scope. The app supplies its own description of the purpose. AI cannot verify that description or guarantee accurate or safe replies. Review generated content before acting on it.

The selected provider receives submitted data and may process or retain it under its own terms. Vault stores each saved credential on this device. The connection relies on Vault, Supervisor, the AI client plugin and your selected provider. Disconnecting a model ends its sharing and permissions. Replacing a provider key resets sharing for models on that key. Forgetting a key removes it and all its models from this device. Revoke the key at its provider to invalidate it everywhere.

Estimates use standard text rates per million tokens. Rates, limits and capabilities can vary by account or change over time. Cloud requests may incur charges, including for work you cancel. Review billing settings with your provider and restrict your key to a dedicated project. A call or token limit cannot guarantee a spending cap.

AI displays session usage from provider reports. Token limits count reported input and output together. Usage is reported after each call, so the last call can exceed the limit. Missing reports are excluded from the totals and stop further calls under a token-limited permission. Check the provider’s records for billed usage.


## Apple Intelligence

When you choose Apple Intelligence, Supervisor sends the approved text to the Psibase AI Safari Web Extension in this network’s Supervisor frame. Its native handler uses the model installed on your Mac. The result goes back to the calling app, which can use or share it according to that app’s terms. Only grant extension access on trusted networks. This integration does not send a cloud fallback request. If the model is unavailable, the call fails. Limits on calls and time apply. Exact token counts are unavailable.
