# Contributing

Thanks for helping make transaction diagnostics clearer. Keep changes narrow and make sure they preserve the project's central rule: report what the RPC record proves, label uncertainty, and never ask for keys or send a transaction.

## Local development

1. Install stable Rust and Cargo.
2. Clone the repository and run `cargo fmt --all`.
3. Run `cargo check --all-targets` before opening a pull request.
4. For live RPC work, use a public address/signature or a local test validator. Never include seed phrases, private keys, or provider API tokens in issues or logs.

Pull requests should explain the user problem, include an example of the output change, and note any limits on the diagnosis. New program-specific error labels should cite the matching program version and keep the raw error visible.
