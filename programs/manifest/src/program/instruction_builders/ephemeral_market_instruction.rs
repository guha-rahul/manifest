use borsh::BorshSerialize;
use ephemeral_rollups_sdk::{
    consts::{MAGIC_CONTEXT_ID, MAGIC_PROGRAM_ID},
    cpi::DELEGATION_PROGRAM_ID,
    pda::{
        delegate_buffer_pda_from_delegated_account_and_owner_program,
        delegation_metadata_pda_from_delegated_account,
        delegation_record_pda_from_delegated_account,
    },
};
use solana_program::{
    instruction::{AccountMeta, Instruction},
    program_error::ProgramError,
    pubkey::Pubkey,
    system_program,
};

use crate::{
    program::{ephemeral_market::DelegateMarketParams, ManifestInstruction},
    validation::get_market_address,
};

pub fn delegate_market_instruction(
    market: &Pubkey,
    base_mint: &Pubkey,
    quote_mint: &Pubkey,
    payer: &Pubkey,
    validator: &Pubkey,
    commit_frequency_ms: u32,
) -> Result<Instruction, ProgramError> {
    if get_market_address(base_mint, quote_mint).0 != *market {
        return Err(ProgramError::InvalidArgument);
    }
    let buffer = delegate_buffer_pda_from_delegated_account_and_owner_program(market, &crate::ID);
    let delegation_record = delegation_record_pda_from_delegated_account(market);
    let delegation_metadata = delegation_metadata_pda_from_delegated_account(market);
    Ok(Instruction {
        program_id: crate::ID,
        accounts: vec![
            AccountMeta::new(*payer, true),
            AccountMeta::new(*market, false),
            AccountMeta::new_readonly(crate::ID, false),
            AccountMeta::new(buffer, false),
            AccountMeta::new(delegation_record, false),
            AccountMeta::new(delegation_metadata, false),
            AccountMeta::new_readonly(DELEGATION_PROGRAM_ID, false),
            AccountMeta::new_readonly(system_program::ID, false),
            AccountMeta::new_readonly(*validator, false),
        ],
        data: [
            ManifestInstruction::DelegateMarket.to_vec(),
            DelegateMarketParams {
                commit_frequency_ms,
            }
            .try_to_vec()?,
        ]
        .concat(),
    })
}

pub fn commit_market_instruction(market: &Pubkey, payer: &Pubkey) -> Instruction {
    Instruction {
        program_id: crate::ID,
        accounts: vec![
            AccountMeta::new(*payer, true),
            AccountMeta::new(*market, false),
            AccountMeta::new(MAGIC_CONTEXT_ID, false),
            AccountMeta::new_readonly(MAGIC_PROGRAM_ID, false),
        ],
        data: ManifestInstruction::CommitMarket.to_vec(),
    }
}

pub fn commit_and_undelegate_market_instruction(market: &Pubkey, payer: &Pubkey) -> Instruction {
    Instruction {
        program_id: crate::ID,
        accounts: vec![
            AccountMeta::new(*payer, true),
            AccountMeta::new(*market, false),
            AccountMeta::new(MAGIC_CONTEXT_ID, false),
            AccountMeta::new_readonly(MAGIC_PROGRAM_ID, false),
        ],
        data: ManifestInstruction::CommitAndUndelegateMarket.to_vec(),
    }
}
