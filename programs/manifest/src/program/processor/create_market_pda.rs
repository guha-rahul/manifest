use std::mem::size_of;

use borsh::{BorshDeserialize, BorshSerialize};
use hypertree::get_mut_helper;
use solana_program::{
    account_info::{next_account_info, AccountInfo},
    entrypoint::ProgramResult,
    pubkey::Pubkey,
    rent::Rent,
    sysvar::Sysvar,
};

#[derive(BorshDeserialize, BorshSerialize)]
pub struct CreateMarketPdaParams {
    pub maturity_timestamp: i64,
}

use crate::{
    program::create_market::process_create_market,
    require,
    state::MarketFixed,
    utils::create_account,
    validation::{get_market_address, EmptyAccount, MintAccountInfo, Program, Signer},
};

/// Create the deterministic market account before running Manifest's unchanged
/// market/vault initialization. Keeping this as an additive instruction leaves
/// the audited keypair-market ABI intact while giving MagicBlock a PDA that the
/// owning Manifest program can delegate.
pub(crate) fn process_create_market_pda(
    program_id: &Pubkey,
    accounts: &[AccountInfo],
    data: &[u8],
) -> ProgramResult {
    let params = CreateMarketPdaParams::try_from_slice(data)?;
    let account_iter = &mut accounts.iter();
    let payer = Signer::new_payer(next_account_info(account_iter)?)?;
    let market = EmptyAccount::new(next_account_info(account_iter)?)?;
    let system_program = Program::new(
        next_account_info(account_iter)?,
        &solana_program::system_program::id(),
    )?;
    let base_mint = MintAccountInfo::new(next_account_info(account_iter)?)?;
    let quote_mint = MintAccountInfo::new(next_account_info(account_iter)?)?;

    require!(
        base_mint.info.key != quote_mint.info.key,
        crate::program::ManifestError::InvalidMarketParameters,
        "Base and quote must be different",
    )?;

    let (expected_market, bump) = get_market_address(base_mint.info.key, quote_mint.info.key);
    require!(
        expected_market == *market.info.key,
        crate::program::ManifestError::IncorrectAccount,
        "Incorrect PDA market account expected:{} actual:{}",
        expected_market,
        market.info.key,
    )?;

    create_account(
        payer.as_ref(),
        market.as_ref(),
        system_program.as_ref(),
        program_id,
        &Rent::get()?,
        size_of::<MarketFixed>() as u64,
        vec![
            b"market".to_vec(),
            base_mint.info.key.to_bytes().to_vec(),
            quote_mint.info.key.to_bytes().to_vec(),
            vec![bump],
        ],
    )?;

    // The CPI above assigns and allocates the same AccountInfo, so the normal
    // loader now sees a zeroed Manifest-owned market and retains every existing
    // mint, vault, and Token-2022 safety check.
    process_create_market(program_id, accounts, &[])?;

    let mut market_data = market.info.try_borrow_mut_data()?;
    let market_fixed = get_mut_helper::<MarketFixed>(&mut market_data, 0_u32);
    market_fixed.configure_ephemeral_session(*payer.key, params.maturity_timestamp);
    market_fixed.set_ephemeral_custody_enabled(true);
    Ok(())
}
