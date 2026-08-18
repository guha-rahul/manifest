import { expect } from 'chai';
import { Keypair, PublicKey } from '@solana/web3.js';

import {
  commitAndUndelegateMarketInstruction,
  commitMarketInstruction,
  createMarketPdaInstruction,
  delegateMarketInstruction,
  getCanonicalMarketAddress,
  MAGICBLOCK_CONTEXT_ID,
  MAGICBLOCK_DELEGATION_PROGRAM_ID,
  MAGICBLOCK_PROGRAM_ID,
  Market,
} from '../src';
import { PROGRAM_ID } from '../src/manifest';

describe('ephemeral market instructions', () => {
  const payer = Keypair.generate().publicKey;
  const baseMint = Keypair.generate().publicKey;
  const quoteMint = Keypair.generate().publicKey;
  const validator = Keypair.generate().publicKey;

  it('builds the canonical PDA market instruction', () => {
    const maturity = 1_900_000_000n;
    const { market, instruction } = createMarketPdaInstruction({
      payer,
      baseMint,
      quoteMint,
      validator,
      maturityTimestamp: maturity,
    });

    expect(market.equals(getCanonicalMarketAddress(baseMint, quoteMint))).to.be
      .true;
    expect(instruction.programId.equals(PROGRAM_ID)).to.be.true;
    expect(instruction.data[0]).to.equal(14);
    expect(instruction.data.readBigInt64LE(1)).to.equal(maturity);
    expect(instruction.keys[1].pubkey.equals(market)).to.be.true;
  });

  it('derives MagicBlock delegation accounts and validates capacity cadence', () => {
    const market = getCanonicalMarketAddress(baseMint, quoteMint);
    const instruction = delegateMarketInstruction({
      market,
      baseMint,
      quoteMint,
      payer,
      validator,
      commitFrequencyMs: 1_000,
    });

    expect(instruction.data[0]).to.equal(15);
    expect(instruction.data.readUInt32LE(1)).to.equal(1_000);
    expect(instruction.keys[6].pubkey.equals(MAGICBLOCK_DELEGATION_PROGRAM_ID))
      .to.be.true;
    expect(instruction.keys[8].pubkey.equals(validator)).to.be.true;
    expect(() =>
      delegateMarketInstruction({
        market: Keypair.generate().publicKey,
        baseMint,
        quoteMint,
        payer,
        validator,
        commitFrequencyMs: 1_000,
      }),
    ).to.throw('canonical PDA');
  });

  it('builds commit intents for the ephemeral rollup', () => {
    const market = getCanonicalMarketAddress(baseMint, quoteMint);
    const commit = commitMarketInstruction(market, payer);
    const exit = commitAndUndelegateMarketInstruction(
      market,
      payer,
      baseMint,
      quoteMint,
      validator,
    );

    expect(commit.data[0]).to.equal(16);
    expect(exit.data[0]).to.equal(17);
    expect(exit.keys).to.have.length(10);
    for (const instruction of [commit, exit]) {
      expect(instruction.keys[2].pubkey.equals(MAGICBLOCK_CONTEXT_ID)).to.be
        .true;
      expect(instruction.keys[3].pubkey.equals(MAGICBLOCK_PROGRAM_ID)).to.be
        .true;
    }
  });

  it('decodes session metadata without changing the fixed market size', () => {
    const data = Buffer.alloc(256);
    data.writeBigUInt64LE(BigInt('4859840929024028656'), 0);
    data.writeUInt8(6, 9);
    data.writeUInt8(6, 10);
    baseMint.toBuffer().copy(data, 16);
    quoteMint.toBuffer().copy(data, 48);
    for (const offset of [156, 160, 164, 168, 172, 176]) {
      data.writeUInt32LE(0xffffffff, offset);
    }
    payer.toBuffer().copy(data, 192);
    data.writeBigInt64LE(BigInt(1_900_000_000), 224);
    data.writeBigUInt64LE(BigInt(1), 232);

    const market = Market.loadFromBuffer({
      address: getCanonicalMarketAddress(baseMint, quoteMint),
      buffer: data,
    });
    expect(market.ephemeralSessionAuthority().equals(payer)).to.be.true;
    expect(market.ephemeralMaturityTimestamp()).to.equal(BigInt(1_900_000_000));
    expect(market.ephemeralSessionActive()).to.be.true;
  });
});
