# Erodoro Manifest + MagicBlock fork

This branch adds an opt-in, deterministic market type to current upstream
Manifest. Existing keypair markets and instruction discriminators `0..=13`
remain unchanged. Erodoro uses the additive instructions `14..=20`.

## Architecture

- One canonical market PDA per `(base mint, quote mint)` pair, seeded with
  `market`, the base mint, and the quote mint.
- The creator is the session authority and the series maturity is stored in
  bytes that were previously reserved in `MarketFixed`; the account remains
  exactly 256 fixed bytes.
- Seats and capacity expansion happen on Solana while the session is inactive.
- `ephemeral-spl-token` holds real Tokenkeg balances in its L1 global vault and
  projects each trader and market eATA at the corresponding canonical ATA.
- Traders prepare and delegate assets on L1 before the session, then use
  instructions `18` and `19` to move projected balances into and out of their
  Manifest seats while the session is active.
- The market account is delegated to one explicit MagicBlock validator.
- Only core `BatchUpdate` order matching and projected token movement run in
  the ephemeral rollup. Global orders are disabled and the market cannot realloc
  there.
- Exit requires an empty order book, undelegates both market eATAs with the
  selected validator's fee vault, then commits and undelegates the market.
- After restoration on L1, instruction `20` atomically debits a trader's seat
  and claims the same amount from the e-token global vault.
- The signed delegation buffer, not caller-provided seeds, determines the
  market restored by the undelegation callback.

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
cargo build-sbf --tools-version v1.54 \
  --manifest-path programs/manifest/Cargo.toml --features ephemeral

# Build the Erodoro ephemeral-spl-token fork separately with platform-tools
# v1.54, then start both patched programs:
mb-stack --reset \
  --upgradeable-program MNFSTqtC93rEfYHB6hF82sKdZpUDFWkViLByLd1k1Ms \
  target/deploy/manifest.so \
  9CQVNjVLwajpv8pnGsQTP82fBcRji4wnooDCpSTGDs2q \
  --bpf-program SPLxh1LVZzEkX99H6rqYizhytLWPZVV296zyYDPagv2 \
  ../ephemeral-spl-token/target/deploy/ephemeral_token_program.so

# From the erodoro-protocol repository, while the stack is running:
PROVIDER_ENDPOINT=http://127.0.0.1:8899 \
EPHEMERAL_PROVIDER_ENDPOINT=http://127.0.0.1:7799 \
pnpm rollup:manifest-fork
```

The lifecycle test creates and funds two traders, delegates their SPL balances
and both market eATAs, deposits projected balances, delegates the canonical
market, matches and cancels orders, rejects exit with a resting order, exits,
claims on L1, rejects a replayed claim, and checks exact token conservation.

The integration uses `ephemeral-rollups-sdk 0.17.0` with its
`backward-compat` feature. Manifest keeps its legacy Solana program API at the
boundary, while MagicBlock's current Solana 3.x implementation remains inside
the SDK. Host builds use Rust 1.93.1 and deployable builds use platform-tools
v1.54.

## Deployment gate

1. Land the optional Magic fee-vault account in `ephemeral-spl-token`, or deploy
   the patched Erodoro fork under an agreed program ID. The published upstream
   program cannot undelegate an eATA whose owner is the delegated market PDA.
2. Give the Manifest fork its own program keypair and replace Manifest's program ID in
   the Rust program and generated TypeScript client.
3. Build the program with the `ephemeral` feature and deploy it to Solana
   devnet.
4. Install the same program on the selected MagicBlock validator. A Solana-only
   deployment is insufficient because core `BatchUpdate` executes on the
   rollup while delegated.
5. Set `NEXT_PUBLIC_MANIFEST_PROGRAM_ID` in Erodoro's web build. If it is unset,
   Erodoro retains its existing Apache-2.0 book; it never falls back to stock
   Manifest because stock Manifest cannot delegate its market account.
6. Run the full lifecycle test against the exact deployed binaries and selected
   public validator.

Do not deploy to mainnet until the additive instruction set and undelegation
callback have received an independent security review. This repository remains
GPL-3.0; Erodoro consumes the deployed program across a process/on-chain
boundary instead of copying it into the Apache-2.0 repository.
