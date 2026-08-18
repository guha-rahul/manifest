//! SPL-token custody for canonical Manifest markets running on MagicBlock.
//!
//! e-token projects each delegated eATA at its owner's canonical ATA address.
//! During an active session these instructions move projected Tokenkeg balances
//! between trader ATAs and the market PDA's ATA while keeping Manifest's seat
//! balances as the authoritative trading ledger.

use std::cell::RefMut;

use borsh::{BorshDeserialize, BorshSerialize};
use hypertree::DataIndex;
use solana_program::{
    account_info::{next_account_info, AccountInfo},
    entrypoint::ProgramResult,
    instruction::{AccountMeta, Instruction},
    program::{invoke, invoke_signed},
    pubkey::Pubkey,
};

use crate::{
    program::{get_mut_dynamic_account, get_trader_index_with_hint, ManifestError},
    require,
    state::{MarketFixed, MarketRefMut},
    validation::{
        get_market_address, get_market_seeds_with_bump, ManifestAccountInfo, MintAccountInfo,
        Signer, TokenAccountInfo,
    },
};

use super::ephemeral_market::{require_ephemeral_session_inactive, require_ephemeral_trading_open};

pub const EPHEMERAL_SPL_TOKEN_PROGRAM_ID: Pubkey =
    solana_program::pubkey!("SPLxh1LVZzEkX99H6rqYizhytLWPZVV296zyYDPagv2");

#[derive(BorshDeserialize, BorshSerialize)]
pub struct EphemeralBalanceParams {
    pub amount_atoms: u64,
    pub trader_index_hint: Option<DataIndex>,
}

fn canonical_ata(owner: &Pubkey, mint: &Pubkey) -> Pubkey {
    spl_associated_token_account::get_associated_token_address_with_program_id(
        owner,
        mint,
        &spl_token::id(),
    )
}

fn validate_projected_accounts<'a, 'info>(
    payer: &Signer<'a, 'info>,
    market: &ManifestAccountInfo<'a, 'info, MarketFixed>,
    trader_info: &'a AccountInfo<'info>,
    market_token_info: &'a AccountInfo<'info>,
    token_program: &'a AccountInfo<'info>,
) -> Result<
    (
        TokenAccountInfo<'a, 'info>,
        TokenAccountInfo<'a, 'info>,
        Pubkey,
        bool,
    ),
    solana_program::program_error::ProgramError,
> {
    require!(
        token_program.key == &spl_token::id(),
        solana_program::program_error::ProgramError::IncorrectProgramId,
        "Ephemeral custody currently supports Tokenkeg mints only",
    )?;
    let fixed = market.get_fixed()?;
    require!(
        fixed.is_ephemeral_custody_enabled(),
        ManifestError::InvalidCustodyMode,
        "Market is not configured for ephemeral custody",
    )?;
    let trader_data = trader_info.try_borrow_data()?;
    require!(
        trader_data.len() >= 64,
        ManifestError::InvalidEphemeralTokenAccount,
        "Trader projected ATA is malformed",
    )?;
    let mint = Pubkey::new_from_array(trader_data[0..32].try_into().unwrap());
    drop(trader_data);
    let is_base = mint == *fixed.get_base_mint();
    require!(
        is_base || mint == *fixed.get_quote_mint(),
        ManifestError::InvalidMint,
        "Projected ATA mint is not traded by this market",
    )?;
    require!(
        trader_info.key == &canonical_ata(payer.key, &mint)
            && market_token_info.key == &canonical_ata(market.key, &mint),
        ManifestError::InvalidEphemeralTokenAccount,
        "Projected token account is not a canonical ATA",
    )?;
    let trader = TokenAccountInfo::new_with_owner(trader_info, &mint, payer.key)?;
    let market_token = TokenAccountInfo::new_with_owner(market_token_info, &mint, market.key)?;
    Ok((trader, market_token, mint, is_base))
}

pub(crate) fn process_ephemeral_deposit(
    _program_id: &Pubkey,
    accounts: &[AccountInfo],
    data: &[u8],
) -> ProgramResult {
    let params = EphemeralBalanceParams::try_from_slice(data)?;
    let account_iter = &mut accounts.iter();
    let payer = Signer::new_payer(next_account_info(account_iter)?)?;
    let market = ManifestAccountInfo::<MarketFixed>::new(next_account_info(account_iter)?)?;
    let trader_info = next_account_info(account_iter)?;
    let market_token_info = next_account_info(account_iter)?;
    let token_program = next_account_info(account_iter)?;
    require_ephemeral_trading_open(&market)?;
    let (trader, market_token, _mint, is_base) = validate_projected_accounts(
        &payer,
        &market,
        trader_info,
        market_token_info,
        token_program,
    )?;

    invoke(
        &spl_token::instruction::transfer(
            token_program.key,
            trader.key,
            market_token.key,
            payer.key,
            &[],
            params.amount_atoms,
        )?,
        &[
            trader.as_ref().clone(),
            market_token.as_ref().clone(),
            payer.as_ref().clone(),
            token_program.clone(),
        ],
    )?;

    let market_data: &mut RefMut<&mut [u8]> = &mut market.try_borrow_mut_data()?;
    let mut dynamic_account: MarketRefMut = get_mut_dynamic_account(market_data);
    let trader_index =
        get_trader_index_with_hint(params.trader_index_hint, &dynamic_account, &payer)?;
    dynamic_account.deposit(trader_index, params.amount_atoms, is_base)
}

pub(crate) fn process_ephemeral_withdraw(
    _program_id: &Pubkey,
    accounts: &[AccountInfo],
    data: &[u8],
) -> ProgramResult {
    let params = EphemeralBalanceParams::try_from_slice(data)?;
    let account_iter = &mut accounts.iter();
    let payer = Signer::new_payer(next_account_info(account_iter)?)?;
    let market = ManifestAccountInfo::<MarketFixed>::new(next_account_info(account_iter)?)?;
    let trader_info = next_account_info(account_iter)?;
    let market_token_info = next_account_info(account_iter)?;
    let token_program = next_account_info(account_iter)?;
    require_ephemeral_trading_open(&market)?;
    let (trader, market_token, _mint, is_base) = validate_projected_accounts(
        &payer,
        &market,
        trader_info,
        market_token_info,
        token_program,
    )?;

    {
        let market_data: &mut RefMut<&mut [u8]> = &mut market.try_borrow_mut_data()?;
        let mut dynamic_account: MarketRefMut = get_mut_dynamic_account(market_data);
        let trader_index =
            get_trader_index_with_hint(params.trader_index_hint, &dynamic_account, &payer)?;
        dynamic_account.withdraw(trader_index, params.amount_atoms, is_base)?;
    }

    let (expected_market, bump) = {
        let fixed = market.get_fixed()?;
        get_market_address(fixed.get_base_mint(), fixed.get_quote_mint())
    };
    require!(
        expected_market == *market.key,
        ManifestError::InvalidEphemeralMarket,
        "Invalid canonical market"
    )?;
    let fixed = market.get_fixed()?;
    let bump_seed = [bump];
    let signer_seeds =
        get_market_seeds_with_bump(fixed.get_base_mint(), fixed.get_quote_mint(), &bump_seed);
    invoke_signed(
        &spl_token::instruction::transfer(
            token_program.key,
            market_token.key,
            trader.key,
            market.key,
            &[],
            params.amount_atoms,
        )?,
        &[
            market_token.as_ref().clone(),
            trader.as_ref().clone(),
            market.info.clone(),
            token_program.clone(),
        ],
        &[&signer_seeds],
    )
}

pub(crate) fn process_claim_ephemeral_balance(
    _program_id: &Pubkey,
    accounts: &[AccountInfo],
    data: &[u8],
) -> ProgramResult {
    let params = EphemeralBalanceParams::try_from_slice(data)?;
    let account_iter = &mut accounts.iter();
    let payer = Signer::new_payer(next_account_info(account_iter)?)?;
    let market = ManifestAccountInfo::<MarketFixed>::new(next_account_info(account_iter)?)?;
    let market_eata = next_account_info(account_iter)?;
    let global_vault = next_account_info(account_iter)?;
    let mint_info = next_account_info(account_iter)?;
    let global_vault_token = next_account_info(account_iter)?;
    let trader_info = next_account_info(account_iter)?;
    let ephemeral_spl_program = next_account_info(account_iter)?;
    let token_program = next_account_info(account_iter)?;

    require_ephemeral_session_inactive(&market)?;
    require!(
        market.get_fixed()?.is_ephemeral_custody_enabled(),
        ManifestError::InvalidCustodyMode,
        "Market is not configured for ephemeral custody",
    )?;
    require!(
        ephemeral_spl_program.key == &EPHEMERAL_SPL_TOKEN_PROGRAM_ID
            && ephemeral_spl_program.executable
            && token_program.key == &spl_token::id(),
        solana_program::program_error::ProgramError::IncorrectProgramId,
        "Invalid e-token or SPL Token program",
    )?;
    MintAccountInfo::new(mint_info)?;
    require!(
        mint_info.owner == &spl_token::id(),
        ManifestError::InvalidMint,
        "Ephemeral custody currently supports Tokenkeg mints only",
    )?;
    let fixed = market.get_fixed()?;
    let base_mint = *fixed.get_base_mint();
    let quote_mint = *fixed.get_quote_mint();
    let is_base = mint_info.key == &base_mint;
    require!(
        is_base || mint_info.key == &quote_mint,
        ManifestError::InvalidMint,
        "Claim mint is not traded by this market",
    )?;
    let (expected_eata, _) = Pubkey::find_program_address(
        &[market.key.as_ref(), mint_info.key.as_ref()],
        &EPHEMERAL_SPL_TOKEN_PROGRAM_ID,
    );
    let (expected_global_vault, _) =
        Pubkey::find_program_address(&[mint_info.key.as_ref()], &EPHEMERAL_SPL_TOKEN_PROGRAM_ID);
    require!(
        market_eata.key == &expected_eata
            && market_eata.owner == &EPHEMERAL_SPL_TOKEN_PROGRAM_ID
            && global_vault.key == &expected_global_vault
            && global_vault.owner == &EPHEMERAL_SPL_TOKEN_PROGRAM_ID
            && global_vault_token.key == &canonical_ata(global_vault.key, mint_info.key)
            && trader_info.key == &canonical_ata(payer.key, mint_info.key),
        ManifestError::InvalidEphemeralTokenAccount,
        "Invalid e-token claim account derivation",
    )?;
    TokenAccountInfo::new_with_owner(global_vault_token, mint_info.key, global_vault.key)?;
    TokenAccountInfo::new_with_owner(trader_info, mint_info.key, payer.key)?;
    drop(fixed);

    {
        let market_data: &mut RefMut<&mut [u8]> = &mut market.try_borrow_mut_data()?;
        let mut dynamic_account: MarketRefMut = get_mut_dynamic_account(market_data);
        let trader_index =
            get_trader_index_with_hint(params.trader_index_hint, &dynamic_account, &payer)?;
        dynamic_account.withdraw(trader_index, params.amount_atoms, is_base)?;
    }

    let (expected_market, bump) = get_market_address(&base_mint, &quote_mint);
    require!(
        expected_market == *market.key,
        ManifestError::InvalidEphemeralMarket,
        "Invalid canonical market"
    )?;
    let bump_seed = [bump];
    let signer_seeds = get_market_seeds_with_bump(&base_mint, &quote_mint, &bump_seed);
    let mut instruction_data = Vec::with_capacity(9);
    instruction_data.push(3); // e-token WithdrawSplTokens
    instruction_data.extend_from_slice(&params.amount_atoms.to_le_bytes());
    invoke_signed(
        &Instruction {
            program_id: EPHEMERAL_SPL_TOKEN_PROGRAM_ID,
            accounts: vec![
                AccountMeta::new_readonly(*market.key, true),
                AccountMeta::new(*market_eata.key, false),
                AccountMeta::new_readonly(*global_vault.key, false),
                AccountMeta::new_readonly(*mint_info.key, false),
                AccountMeta::new(*global_vault_token.key, false),
                AccountMeta::new(*trader_info.key, false),
                AccountMeta::new_readonly(*token_program.key, false),
            ],
            data: instruction_data,
        },
        &[
            market.info.clone(),
            market_eata.clone(),
            global_vault.clone(),
            mint_info.clone(),
            global_vault_token.clone(),
            trader_info.clone(),
            token_program.clone(),
            ephemeral_spl_program.clone(),
        ],
        &[&signer_seeds],
    )?;
    Ok(())
}
