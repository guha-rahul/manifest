# Erodoro Manifest + MagicBlock fork

This branch adds an opt-in, deterministic market type to current upstream
Manifest. Existing keypair markets and instruction discriminators `0..=13`
remain unchanged. Erodoro uses the additive instructions `14..=17`.

## Architecture

- One canonical market PDA per `(base mint, quote mint)` pair, seeded with
  `market`, the base mint, and the quote mint.
- The creator is the session authority and the series maturity is stored in
  bytes that were previously reserved in `MarketFixed`; the account remains
  exactly 256 fixed bytes.
- Seats, deposits, withdrawals, and capacity expansion happen on Solana while
  the session is inactive.
- The market account is delegated to one explicit MagicBlock validator.
- Only core `BatchUpdate` order matching runs in the ephemeral rollup. Global
  orders are disabled and the market cannot realloc there.
- Commit and commit-plus-undelegate use MagicBlock intent bundles. The signed
  delegation buffer, not caller-provided seeds, determines the market restored
  by the undelegation callback.

The first milestone deliberately does not delegate SPL custody. Vault tokens
stay on Solana. `ephemeral-spl-token` integration is a later milestone after
market-only delegation has completed live conservation testing.

## Build and test

```sh
cargo check -p manifest-dex --features ephemeral
cargo test -p manifest-dex --features ephemeral --lib
cargo test -p manifest-dex --features ephemeral --test mod create_pda_market
yarn typecheck
TS_NODE_PROJECT=./tsconfig.cjs.json ./node_modules/.bin/mocha \
  -r ts-node/register client/ts/tests/ephemeral.ts
```

Build the SBF artifact and run Erodoro's full two-validator lifecycle test:

```sh
cargo build-sbf --manifest-path programs/manifest/Cargo.toml --features ephemeral
mb-stack --reset --ledger /tmp/erodoro-manifest-ledger \
  --bpf-program MNFSTqtC93rEfYHB6hF82sKdZpUDFWkViLByLd1k1Ms \
  target/deploy/manifest.so

# From the erodoro-protocol repository, while the stack is running:
PROVIDER_ENDPOINT=http://127.0.0.1:8899 \
EPHEMERAL_PROVIDER_ENDPOINT=http://127.0.0.1:7799 \
pnpm rollup:manifest-fork
```

The lifecycle test creates and funds two traders, delegates the canonical
market, matches and cancels orders, commits, undelegates, verifies ownership
returning to Manifest on L1, and checks exact token conservation.

The lockfile pins the Solana 3.x compatibility crates required by
`ephemeral-rollups-sdk 0.13.0`. Newer MagicBlock SDK releases currently require
a Solana pubkey version that conflicts with Manifest's exact Solana 2.2.1 pins.

## Deployment gate

1. Give the fork its own program keypair and replace Manifest's program ID in
   the Rust program and generated TypeScript client.
2. Build the program with the `ephemeral` feature and deploy it to Solana
   devnet.
3. Install the same program on the selected MagicBlock validator. A Solana-only
   deployment is insufficient because core `BatchUpdate` executes on the
   rollup while delegated.
4. Set `NEXT_PUBLIC_MANIFEST_PROGRAM_ID` in Erodoro's web build. If it is unset,
   Erodoro retains its existing Apache-2.0 book; it never falls back to stock
   Manifest because stock Manifest cannot delegate its market account.
5. Run a live lifecycle test: create and preallocate, claim seats, deposit both
   sides, delegate, place/match/cancel, commit, undelegate, withdraw, and assert
   exact vault/balance conservation.

Do not deploy to mainnet until the additive instruction set and undelegation
callback have received an independent security review. This repository remains
GPL-3.0; Erodoro consumes the deployed program across a process/on-chain
boundary instead of copying it into the Apache-2.0 repository.
