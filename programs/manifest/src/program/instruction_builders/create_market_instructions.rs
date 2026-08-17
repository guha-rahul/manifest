use crate::{
    program::{create_market_pda::CreateMarketPdaParams, ManifestInstruction},
    state::MarketFixed,
    validation::{get_market_address, get_vault_address},
    ProgramError,
};
use borsh::BorshSerialize;
use solana_program::{
    instruction::{AccountMeta, Instruction},
    pubkey::Pubkey,
    system_instruction, system_program,
    sysvar::rent::Rent,
};

/// Creates the account and populates it with rent.
pub fn create_market_instructions(
    market: &Pubkey,
    base_mint: &Pubkey,
    quote_mint: &Pubkey,
    market_creator: &Pubkey,
) -> Result<Vec<Instruction>, ProgramError> {
    let space: usize = std::mem::size_of::<MarketFixed>();
    Ok(vec![
        system_instruction::create_account(
            market_creator,
            market,
            Rent::default().minimum_balance(space),
            space as u64,
            &crate::id(),
        ),
        create_market_instruction(market, base_mint, quote_mint, market_creator),
    ])
}

/// Create the deterministic market used by the MagicBlock-compatible build.
/// The account itself is initialized by Manifest, so no market keypair or
/// System Program create instruction is required from the client.
pub fn create_market_pda_instruction(
    base_mint: &Pubkey,
    quote_mint: &Pubkey,
    market_creator: &Pubkey,
    maturity_timestamp: i64,
) -> Result<(Pubkey, Instruction), ProgramError> {
    let (market, _) = get_market_address(base_mint, quote_mint);
    let (base_vault, _) = get_vault_address(&market, base_mint);
    let (quote_vault, _) = get_vault_address(&market, quote_mint);
    let instruction = Instruction {
        program_id: crate::id(),
        accounts: vec![
            AccountMeta::new(*market_creator, true),
            AccountMeta::new(market, false),
            AccountMeta::new_readonly(system_program::id(), false),
            AccountMeta::new_readonly(*base_mint, false),
            AccountMeta::new_readonly(*quote_mint, false),
            AccountMeta::new(base_vault, false),
            AccountMeta::new(quote_vault, false),
            AccountMeta::new_readonly(spl_token::id(), false),
            AccountMeta::new_readonly(spl_token_2022::id(), false),
        ],
        data: [
            ManifestInstruction::CreateMarketPda.to_vec(),
            CreateMarketPdaParams { maturity_timestamp }.try_to_vec()?,
        ]
        .concat(),
    };
    Ok((market, instruction))
}

pub fn create_market_instruction(
    market: &Pubkey,
    base_mint: &Pubkey,
    quote_mint: &Pubkey,
    market_creator: &Pubkey,
) -> Instruction {
    let (base_vault, _) = get_vault_address(market, base_mint);
    let (quote_vault, _) = get_vault_address(market, quote_mint);
    Instruction {
        program_id: crate::id(),
        accounts: vec![
            AccountMeta::new(*market_creator, true),
            AccountMeta::new(*market, false),
            AccountMeta::new_readonly(system_program::id(), false),
            AccountMeta::new_readonly(*base_mint, false),
            AccountMeta::new_readonly(*quote_mint, false),
            AccountMeta::new(base_vault, false),
            AccountMeta::new(quote_vault, false),
            AccountMeta::new_readonly(spl_token::id(), false),
            AccountMeta::new_readonly(spl_token_2022::id(), false),
        ],
        data: [ManifestInstruction::CreateMarket.to_vec()].concat(),
    }
}
