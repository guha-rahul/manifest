import {
  getAssociatedTokenAddressSync,
  TOKEN_2022_PROGRAM_ID,
  TOKEN_PROGRAM_ID,
} from '@solana/spl-token';
import {
  PublicKey,
  SystemProgram,
  TransactionInstruction,
} from '@solana/web3.js';

import { PROGRAM_ID } from './manifest';

export const MAGICBLOCK_DELEGATION_PROGRAM_ID = new PublicKey(
  'DELeGGvXpWV2fqJUhqcF5ZSYMS4JTLjteaAMARRSaeSh',
);
export const MAGICBLOCK_PROGRAM_ID = new PublicKey(
  'Magic11111111111111111111111111111111111111',
);
export const MAGICBLOCK_CONTEXT_ID = new PublicKey(
  'MagicContext1111111111111111111111111111111',
);
export const EPHEMERAL_SPL_TOKEN_PROGRAM_ID = new PublicKey(
  'SPLxh1LVZzEkX99H6rqYizhytLWPZVV296zyYDPagv2',
);

export const MIN_EPHEMERAL_COMMIT_FREQUENCY_MS = 100;
export const MAX_EPHEMERAL_COMMIT_FREQUENCY_MS = 30_000;

const CREATE_MARKET_PDA_DISCRIMINATOR = 14;
const DELEGATE_MARKET_DISCRIMINATOR = 15;
const COMMIT_MARKET_DISCRIMINATOR = 16;
const COMMIT_AND_UNDELEGATE_MARKET_DISCRIMINATOR = 17;
const EPHEMERAL_DEPOSIT_DISCRIMINATOR = 18;
const EPHEMERAL_WITHDRAW_DISCRIMINATOR = 19;
const CLAIM_EPHEMERAL_BALANCE_DISCRIMINATOR = 20;

function i64Le(value: bigint): Buffer {
  const data = Buffer.alloc(8);
  data.writeBigInt64LE(value);
  return data;
}

function u32Le(value: number): Buffer {
  const data = Buffer.alloc(4);
  data.writeUInt32LE(value);
  return data;
}

function balanceParams(amountAtoms: bigint, traderIndexHint?: number): Buffer {
  const amount = Buffer.alloc(8);
  amount.writeBigUInt64LE(amountAtoms);
  return traderIndexHint === undefined
    ? Buffer.concat([amount, Buffer.from([0])])
    : Buffer.concat([amount, Buffer.from([1]), u32Le(traderIndexHint)]);
}

export function getEphemeralAtaAddress(
  owner: PublicKey,
  mint: PublicKey,
): PublicKey {
  return PublicKey.findProgramAddressSync(
    [owner.toBuffer(), mint.toBuffer()],
    EPHEMERAL_SPL_TOKEN_PROGRAM_ID,
  )[0];
}

export function getCanonicalMarketAddress(
  baseMint: PublicKey,
  quoteMint: PublicKey,
  programId = PROGRAM_ID,
): PublicKey {
  return PublicKey.findProgramAddressSync(
    [Buffer.from('market'), baseMint.toBuffer(), quoteMint.toBuffer()],
    programId,
  )[0];
}

function getMarketVaultAddress(
  market: PublicKey,
  mint: PublicKey,
  programId: PublicKey,
): PublicKey {
  return PublicKey.findProgramAddressSync(
    [Buffer.from('vault'), market.toBuffer(), mint.toBuffer()],
    programId,
  )[0];
}

/** Creates the deterministic market required by MagicBlock delegation. */
export function createMarketPdaInstruction({
  payer,
  baseMint,
  quoteMint,
  maturityTimestamp,
  programId = PROGRAM_ID,
}: {
  payer: PublicKey;
  baseMint: PublicKey;
  quoteMint: PublicKey;
  maturityTimestamp: bigint;
  programId?: PublicKey;
}): { market: PublicKey; instruction: TransactionInstruction } {
  const market = getCanonicalMarketAddress(baseMint, quoteMint, programId);
  const baseVault = getMarketVaultAddress(market, baseMint, programId);
  const quoteVault = getMarketVaultAddress(market, quoteMint, programId);

  return {
    market,
    instruction: new TransactionInstruction({
      programId,
      keys: [
        { pubkey: payer, isSigner: true, isWritable: true },
        { pubkey: market, isSigner: false, isWritable: true },
        {
          pubkey: SystemProgram.programId,
          isSigner: false,
          isWritable: false,
        },
        { pubkey: baseMint, isSigner: false, isWritable: false },
        { pubkey: quoteMint, isSigner: false, isWritable: false },
        { pubkey: baseVault, isSigner: false, isWritable: true },
        { pubkey: quoteVault, isSigner: false, isWritable: true },
        { pubkey: TOKEN_PROGRAM_ID, isSigner: false, isWritable: false },
        {
          pubkey: TOKEN_2022_PROGRAM_ID,
          isSigner: false,
          isWritable: false,
        },
      ],
      data: Buffer.concat([
        Buffer.from([CREATE_MARKET_PDA_DISCRIMINATOR]),
        i64Le(maturityTimestamp),
      ]),
    }),
  };
}

/** Delegates a pre-funded, preallocated canonical market to MagicBlock. */
export function delegateMarketInstruction({
  market,
  baseMint,
  quoteMint,
  payer,
  validator,
  commitFrequencyMs,
  programId = PROGRAM_ID,
}: {
  market: PublicKey;
  baseMint: PublicKey;
  quoteMint: PublicKey;
  payer: PublicKey;
  validator: PublicKey;
  commitFrequencyMs: number;
  programId?: PublicKey;
}): TransactionInstruction {
  const canonicalMarket = getCanonicalMarketAddress(
    baseMint,
    quoteMint,
    programId,
  );
  if (!market.equals(canonicalMarket)) {
    throw new Error(`Market must be the canonical PDA ${canonicalMarket}`);
  }
  if (
    !Number.isInteger(commitFrequencyMs) ||
    commitFrequencyMs < MIN_EPHEMERAL_COMMIT_FREQUENCY_MS ||
    commitFrequencyMs > MAX_EPHEMERAL_COMMIT_FREQUENCY_MS
  ) {
    throw new Error(
      `Commit frequency must be between ${MIN_EPHEMERAL_COMMIT_FREQUENCY_MS} and ${MAX_EPHEMERAL_COMMIT_FREQUENCY_MS} ms`,
    );
  }

  const buffer = PublicKey.findProgramAddressSync(
    [Buffer.from('buffer'), market.toBuffer()],
    programId,
  )[0];
  const delegationRecord = PublicKey.findProgramAddressSync(
    [Buffer.from('delegation'), market.toBuffer()],
    MAGICBLOCK_DELEGATION_PROGRAM_ID,
  )[0];
  const delegationMetadata = PublicKey.findProgramAddressSync(
    [Buffer.from('delegation-metadata'), market.toBuffer()],
    MAGICBLOCK_DELEGATION_PROGRAM_ID,
  )[0];

  return new TransactionInstruction({
    programId,
    keys: [
      { pubkey: payer, isSigner: true, isWritable: true },
      { pubkey: market, isSigner: false, isWritable: true },
      { pubkey: programId, isSigner: false, isWritable: false },
      { pubkey: buffer, isSigner: false, isWritable: true },
      { pubkey: delegationRecord, isSigner: false, isWritable: true },
      { pubkey: delegationMetadata, isSigner: false, isWritable: true },
      {
        pubkey: MAGICBLOCK_DELEGATION_PROGRAM_ID,
        isSigner: false,
        isWritable: false,
      },
      {
        pubkey: SystemProgram.programId,
        isSigner: false,
        isWritable: false,
      },
      { pubkey: validator, isSigner: false, isWritable: false },
    ],
    data: Buffer.concat([
      Buffer.from([DELEGATE_MARKET_DISCRIMINATOR]),
      u32Le(commitFrequencyMs),
    ]),
  });
}

function magicIntentInstruction(
  discriminator: number,
  market: PublicKey,
  payer: PublicKey,
  programId: PublicKey,
): TransactionInstruction {
  return new TransactionInstruction({
    programId,
    keys: [
      { pubkey: payer, isSigner: true, isWritable: true },
      { pubkey: market, isSigner: false, isWritable: true },
      { pubkey: MAGICBLOCK_CONTEXT_ID, isSigner: false, isWritable: true },
      { pubkey: MAGICBLOCK_PROGRAM_ID, isSigner: false, isWritable: false },
    ],
    data: Buffer.from([discriminator]),
  });
}

export function commitMarketInstruction(
  market: PublicKey,
  payer: PublicKey,
  programId = PROGRAM_ID,
): TransactionInstruction {
  return magicIntentInstruction(
    COMMIT_MARKET_DISCRIMINATOR,
    market,
    payer,
    programId,
  );
}

export function commitAndUndelegateMarketInstruction(
  market: PublicKey,
  payer: PublicKey,
  baseMint: PublicKey,
  quoteMint: PublicKey,
  validator: PublicKey,
  programId = PROGRAM_ID,
): TransactionInstruction {
  const baseMarketToken = getAssociatedTokenAddressSync(
    baseMint,
    market,
    true,
  );
  const quoteMarketToken = getAssociatedTokenAddressSync(
    quoteMint,
    market,
    true,
  );
  const magicFeeVault = PublicKey.findProgramAddressSync(
    [Buffer.from('magic-fee-vault'), validator.toBuffer()],
    MAGICBLOCK_DELEGATION_PROGRAM_ID,
  )[0];
  return new TransactionInstruction({
    programId,
    keys: [
      { pubkey: payer, isSigner: true, isWritable: true },
      { pubkey: market, isSigner: false, isWritable: true },
      { pubkey: MAGICBLOCK_CONTEXT_ID, isSigner: false, isWritable: true },
      { pubkey: MAGICBLOCK_PROGRAM_ID, isSigner: false, isWritable: false },
      { pubkey: baseMarketToken, isSigner: false, isWritable: true },
      {
        pubkey: getEphemeralAtaAddress(market, baseMint),
        isSigner: false,
        isWritable: false,
      },
      { pubkey: quoteMarketToken, isSigner: false, isWritable: true },
      {
        pubkey: getEphemeralAtaAddress(market, quoteMint),
        isSigner: false,
        isWritable: false,
      },
      {
        pubkey: EPHEMERAL_SPL_TOKEN_PROGRAM_ID,
        isSigner: false,
        isWritable: false,
      },
      { pubkey: magicFeeVault, isSigner: false, isWritable: true },
    ],
    data: Buffer.from([COMMIT_AND_UNDELEGATE_MARKET_DISCRIMINATOR]),
  });
}

function ephemeralBalanceInstruction({
  discriminator,
  market,
  payer,
  mint,
  amountAtoms,
  traderIndexHint,
  programId,
}: {
  discriminator: number;
  market: PublicKey;
  payer: PublicKey;
  mint: PublicKey;
  amountAtoms: bigint;
  traderIndexHint?: number;
  programId: PublicKey;
}): TransactionInstruction {
  return new TransactionInstruction({
    programId,
    keys: [
      { pubkey: payer, isSigner: true, isWritable: true },
      { pubkey: market, isSigner: false, isWritable: true },
      {
        pubkey: getAssociatedTokenAddressSync(mint, payer),
        isSigner: false,
        isWritable: true,
      },
      {
        pubkey: getAssociatedTokenAddressSync(mint, market, true),
        isSigner: false,
        isWritable: true,
      },
      { pubkey: TOKEN_PROGRAM_ID, isSigner: false, isWritable: false },
    ],
    data: Buffer.concat([
      Buffer.from([discriminator]),
      balanceParams(amountAtoms, traderIndexHint),
    ]),
  });
}

export function ephemeralDepositInstruction(args: {
  market: PublicKey;
  payer: PublicKey;
  mint: PublicKey;
  amountAtoms: bigint;
  traderIndexHint?: number;
  programId?: PublicKey;
}): TransactionInstruction {
  return ephemeralBalanceInstruction({
    ...args,
    discriminator: EPHEMERAL_DEPOSIT_DISCRIMINATOR,
    programId: args.programId ?? PROGRAM_ID,
  });
}

export function ephemeralWithdrawInstruction(args: {
  market: PublicKey;
  payer: PublicKey;
  mint: PublicKey;
  amountAtoms: bigint;
  traderIndexHint?: number;
  programId?: PublicKey;
}): TransactionInstruction {
  return ephemeralBalanceInstruction({
    ...args,
    discriminator: EPHEMERAL_WITHDRAW_DISCRIMINATOR,
    programId: args.programId ?? PROGRAM_ID,
  });
}

export function claimEphemeralBalanceInstruction({
  market,
  payer,
  mint,
  amountAtoms,
  traderIndexHint,
  programId = PROGRAM_ID,
}: {
  market: PublicKey;
  payer: PublicKey;
  mint: PublicKey;
  amountAtoms: bigint;
  traderIndexHint?: number;
  programId?: PublicKey;
}): TransactionInstruction {
  const globalVault = PublicKey.findProgramAddressSync(
    [mint.toBuffer()],
    EPHEMERAL_SPL_TOKEN_PROGRAM_ID,
  )[0];
  return new TransactionInstruction({
    programId,
    keys: [
      { pubkey: payer, isSigner: true, isWritable: true },
      { pubkey: market, isSigner: false, isWritable: true },
      {
        pubkey: getEphemeralAtaAddress(market, mint),
        isSigner: false,
        isWritable: true,
      },
      { pubkey: globalVault, isSigner: false, isWritable: false },
      { pubkey: mint, isSigner: false, isWritable: false },
      {
        pubkey: getAssociatedTokenAddressSync(mint, globalVault, true),
        isSigner: false,
        isWritable: true,
      },
      {
        pubkey: getAssociatedTokenAddressSync(mint, payer),
        isSigner: false,
        isWritable: true,
      },
      {
        pubkey: EPHEMERAL_SPL_TOKEN_PROGRAM_ID,
        isSigner: false,
        isWritable: false,
      },
      { pubkey: TOKEN_PROGRAM_ID, isSigner: false, isWritable: false },
    ],
    data: Buffer.concat([
      Buffer.from([CLAIM_EPHEMERAL_BALANCE_DISCRIMINATOR]),
      balanceParams(amountAtoms, traderIndexHint),
    ]),
  });
}
