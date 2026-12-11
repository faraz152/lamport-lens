# Security policy

Lamport Lens is a read-only diagnostic CLI. It must not request wallet secrets, sign, or broadcast transactions.

Please do not publish an unpatched vulnerability or RPC-data parsing issue as a public issue. Use the repository's **Security → Report a vulnerability** flow on GitHub for private disclosure. Include the affected version, reproduction steps, and any relevant public transaction signature. Do not include private keys, seed phrases, or RPC URLs containing credentials.

Lamport Lens reports data supplied by an RPC provider and is not a wallet safety guarantee. An RPC provider may be incomplete, rate limited, or behind the network.
