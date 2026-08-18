use std::{cell::Ref, mem::size_of};

use borsh::{BorshDeserialize, BorshSerialize};
use ephemeral_rollups_sdk::{
    consts::{MAGIC_CONTEXT_ID, MAGIC_PROGRAM_ID},
    cpi::{
        delegate_account, undelegate_account, DelegateAccounts, DelegateConfig,
        DELEGATION_PROGRAM_ID,
    },
    ephem::{FoldableIntentBuilder, MagicIntentBundleBuilder},
};
use hypertree::{get_helper, get_mut_helper};
use solana_program::{
    account_info::{next_account_info, AccountInfo},
    clock::Clock,
    entrypoint::ProgramResult,
    instruction::{AccountMeta, Instruction},
    program::invoke_signed,
    pubkey::Pubkey,
    sysvar::Sysvar,
};

use super::ephemeral_token::EPHEMERAL_SPL_TOKEN_PROGRAM_ID;
use crate::{
    program::ManifestError,
    require,
    state::MarketFixed,
    validation::{get_market_address, ManifestAccount, ManifestAccountInfo, Signer},
};

pub const MIN_COMMIT_FREQUENCY_MS: u32 = 100;
pub const MAX_COMMIT_FREQUENCY_MS: u32 = 30_000;

#[derive(BorshDeserialize, BorshSerialize)]
pub struct DelegateMarketParams {
    pub commit_frequency_ms: u32,
}

fn require_canonical_market(market: &ManifestAccountInfo<MarketFixed>) -> ProgramResult {
    let fixed = market.get_fixed()?;
    let (expected, _) = get_market_address(fixed.get_base_mint(), fixed.get_quote_mint());
    require!(
        expected == *market.key,
        ManifestError::InvalidEphemeralMarket,
        "Market is not the canonical PDA expected:{} actual:{}",
        expected,
        market.key,
    )?;
    Ok(())
}

fn require_session_authority(
    market: &ManifestAccountInfo<MarketFixed>,
    authority: &Signer,
) -> ProgramResult {
    let fixed = market.get_fixed()?;
    require!(
        fixed.get_ephemeral_session_authority() == authority.key,
        ManifestError::UnauthorizedEphemeralSession,
        "Unauthorized ephemeral session signer expected:{} actual:{}",
        fixed.get_ephemeral_session_authority(),
        authority.key,
    )?;
    Ok(())
}

pub(crate) fn is_canonical_ephemeral_market(
    market: &ManifestAccountInfo<MarketFixed>,
) -> Result<bool, solana_program::program_error::ProgramError> {
    let fixed = market.get_fixed()?;
    Ok(get_market_address(fixed.get_base_mint(), fixed.get_quote_mint()).0 == *market.key)
}

pub(crate) fn require_ephemeral_trading_open(
    market: &ManifestAccountInfo<MarketFixed>,
) -> ProgramResult {
    if !is_canonical_ephemeral_market(market)? {
        return Ok(());
    }
    let fixed = market.get_fixed()?;
    require!(
        fixed.is_ephemeral_session_active(),
        ManifestError::InvalidEphemeralSessionState,
        "Canonical market is not delegated for ephemeral trading",
    )?;
    require!(
        Clock::get()?.unix_timestamp < fixed.get_ephemeral_maturity_timestamp(),
        ManifestError::EphemeralMarketMatured,
        "Ephemeral market matured at {}",
        fixed.get_ephemeral_maturity_timestamp(),
    )?;
    Ok(())
}

/// Token movement, account growth, and seat creation remain base-layer-only.
/// Canonical markets may perform those operations before delegation and again
/// after the undelegation callback has restored the market account.
pub(crate) fn require_ephemeral_session_inactive(
    market: &ManifestAccountInfo<MarketFixed>,
) -> ProgramResult {
    if !is_canonical_ephemeral_market(market)? {
        return Ok(());
    }
    require!(
        !market.get_fixed()?.is_ephemeral_session_active(),
        ManifestError::InvalidEphemeralSessionState,
        "Operation is unavailable while the ephemeral session is active",
    )?;
    Ok(())
}

/// Canonical markets use projected ATAs exclusively. Mixing the legacy vault
/// path with e-token accounting would make internal liabilities ambiguous.
pub(crate) fn require_standard_custody(market: &ManifestAccountInfo<MarketFixed>) -> ProgramResult {
    if !is_canonical_ephemeral_market(market)? {
        return Ok(());
    }
    require!(
        !market.get_fixed()?.is_ephemeral_custody_enabled(),
        ManifestError::InvalidCustodyMode,
        "Canonical market requires ephemeral SPL-token custody",
    )?;
    Ok(())
}

pub(crate) fn process_delegate_market(
    _program_id: &Pubkey,
    accounts: &[AccountInfo],
    data: &[u8],
) -> ProgramResult {
    let params = DelegateMarketParams::try_from_slice(data)?;
    require!(
        (MIN_COMMIT_FREQUENCY_MS..=MAX_COMMIT_FREQUENCY_MS).contains(&params.commit_frequency_ms),
        ManifestError::InvalidCommitFrequency,
        "Commit frequency must be between {} and {} ms",
        MIN_COMMIT_FREQUENCY_MS,
        MAX_COMMIT_FREQUENCY_MS,
    )?;

    let account_iter = &mut accounts.iter();
    let payer = Signer::new_payer(next_account_info(account_iter)?)?;
    let market_info = next_account_info(account_iter)?;
    let owner_program = next_account_info(account_iter)?;
    let buffer = next_account_info(account_iter)?;
    let delegation_record = next_account_info(account_iter)?;
    let delegation_metadata = next_account_info(account_iter)?;
    let delegation_program = next_account_info(account_iter)?;
    let system_program = next_account_info(account_iter)?;
    let validator = next_account_info(account_iter)?;

    require!(
        owner_program.key == &crate::ID && owner_program.executable,
        solana_program::program_error::ProgramError::IncorrectProgramId,
        "Invalid Manifest owner program",
    )?;
    require!(
        delegation_program.key == &DELEGATION_PROGRAM_ID,
        solana_program::program_error::ProgramError::IncorrectProgramId,
        "Invalid MagicBlock delegation program",
    )?;
    require!(
        system_program.key == &solana_program::system_program::id(),
        solana_program::program_error::ProgramError::IncorrectProgramId,
        "Invalid System Program",
    )?;

    let market = ManifestAccountInfo::<MarketFixed>::new(market_info)?;
    require_canonical_market(&market)?;
    require_session_authority(&market, &payer)?;
    {
        let fixed = market.get_fixed()?;
        require!(
            !fixed.is_ephemeral_session_active(),
            ManifestError::InvalidEphemeralSessionState,
            "Ephemeral session is already active",
        )?;
        require!(
            Clock::get()?.unix_timestamp < fixed.get_ephemeral_maturity_timestamp(),
            ManifestError::EphemeralMarketMatured,
            "Cannot delegate a matured market",
        )?;
        require!(
            fixed.is_ephemeral_custody_enabled(),
            ManifestError::InvalidCustodyMode,
            "Canonical market is not configured for ephemeral custody",
        )?;
    }

    let (base_mint, quote_mint) = {
        let fixed = market.get_fixed()?;
        (*fixed.get_base_mint(), *fixed.get_quote_mint())
    };
    {
        let mut data = market.try_borrow_mut_data()?;
        get_mut_helper::<MarketFixed>(&mut data, 0_u32).set_ephemeral_session_active(true);
    }
    let seeds: [&[u8]; 3] = [b"market", base_mint.as_ref(), quote_mint.as_ref()];
    delegate_account(
        DelegateAccounts {
            payer: payer.as_ref(),
            pda: market_info,
            owner_program,
            buffer,
            delegation_record,
            delegation_metadata,
            delegation_program,
            system_program,
        },
        &seeds,
        DelegateConfig {
            commit_frequency_ms: params.commit_frequency_ms,
            validator: Some(*validator.key),
        },
    )
}

fn load_commit_accounts<'a, 'info>(
    accounts: &'a [AccountInfo<'info>],
) -> Result<
    (
        Signer<'a, 'info>,
        ManifestAccountInfo<'a, 'info, MarketFixed>,
        &'a AccountInfo<'info>,
        &'a AccountInfo<'info>,
    ),
    solana_program::program_error::ProgramError,
> {
    let account_iter = &mut accounts.iter();
    let payer = Signer::new_payer(next_account_info(account_iter)?)?;
    let market = ManifestAccountInfo::<MarketFixed>::new(next_account_info(account_iter)?)?;
    let magic_context = next_account_info(account_iter)?;
    let magic_program = next_account_info(account_iter)?;
    require!(
        magic_context.key == &MAGIC_CONTEXT_ID,
        solana_program::program_error::ProgramError::IncorrectProgramId,
        "Invalid MagicBlock context",
    )?;
    require!(
        magic_program.key == &MAGIC_PROGRAM_ID,
        solana_program::program_error::ProgramError::IncorrectProgramId,
        "Invalid MagicBlock program",
    )?;
    require_canonical_market(&market)?;
    require_session_authority(&market, &payer)?;
    require!(
        market.get_fixed()?.is_ephemeral_session_active(),
        ManifestError::InvalidEphemeralSessionState,
        "Ephemeral session is not active",
    )?;
    Ok((payer, market, magic_context, magic_program))
}

pub(crate) fn process_commit_market(
    _program_id: &Pubkey,
    accounts: &[AccountInfo],
    _data: &[u8],
) -> ProgramResult {
    let (payer, market, magic_context, magic_program) = load_commit_accounts(accounts)?;

    MagicIntentBundleBuilder::new(
        payer.as_ref().clone(),
        magic_context.clone(),
        magic_program.clone(),
    )
    .commit(&[market.info.clone()])
    .build_and_invoke()
}

pub(crate) fn process_commit_and_undelegate_market(
    _program_id: &Pubkey,
    accounts: &[AccountInfo],
    _data: &[u8],
) -> ProgramResult {
    let (payer, market, magic_context, magic_program) = load_commit_accounts(accounts)?;

    require!(
        !market.get_fixed()?.has_open_orders(),
        ManifestError::EphemeralOpenOrders,
        "Cancel all resting orders before exiting the ephemeral session",
    )?;

    let base_market_token = accounts
        .get(4)
        .ok_or(solana_program::program_error::ProgramError::NotEnoughAccountKeys)?;
    let base_market_eata = accounts
        .get(5)
        .ok_or(solana_program::program_error::ProgramError::NotEnoughAccountKeys)?;
    let quote_market_token = accounts
        .get(6)
        .ok_or(solana_program::program_error::ProgramError::NotEnoughAccountKeys)?;
    let quote_market_eata = accounts
        .get(7)
        .ok_or(solana_program::program_error::ProgramError::NotEnoughAccountKeys)?;
    let ephemeral_spl_program = accounts
        .get(8)
        .ok_or(solana_program::program_error::ProgramError::NotEnoughAccountKeys)?;
    let magic_fee_vault = accounts
        .get(9)
        .ok_or(solana_program::program_error::ProgramError::NotEnoughAccountKeys)?;
    require!(
        magic_fee_vault.is_writable,
        ManifestError::InvalidEphemeralTokenAccount,
        "Magic fee vault must be writable",
    )?;
    require!(
        ephemeral_spl_program.key == &EPHEMERAL_SPL_TOKEN_PROGRAM_ID
            && ephemeral_spl_program.executable,
        solana_program::program_error::ProgramError::IncorrectProgramId,
        "Invalid ephemeral SPL-token program",
    )?;

    let (base_mint, quote_mint, bump) = {
        let fixed = market.get_fixed()?;
        let (expected, bump) = get_market_address(fixed.get_base_mint(), fixed.get_quote_mint());
        require!(
            expected == *market.key,
            ManifestError::InvalidEphemeralMarket,
            "Invalid canonical market"
        )?;
        (*fixed.get_base_mint(), *fixed.get_quote_mint(), bump)
    };
    let bump_seed = [bump];
    let market_seeds: [&[u8]; 4] = [
        b"market",
        base_mint.as_ref(),
        quote_mint.as_ref(),
        &bump_seed,
    ];
    for (mint, projected_ata, eata) in [
        (base_mint, base_market_token, base_market_eata),
        (quote_mint, quote_market_token, quote_market_eata),
    ] {
        let expected_ata =
            spl_associated_token_account::get_associated_token_address_with_program_id(
                market.key,
                &mint,
                &spl_token::id(),
            );
        let (expected_eata, _) = Pubkey::find_program_address(
            &[market.key.as_ref(), mint.as_ref()],
            &EPHEMERAL_SPL_TOKEN_PROGRAM_ID,
        );
        require!(
            projected_ata.key == &expected_ata && eata.key == &expected_eata,
            ManifestError::InvalidEphemeralTokenAccount,
            "Invalid market projected ATA or eATA",
        )?;
        invoke_signed(
            &Instruction {
                program_id: EPHEMERAL_SPL_TOKEN_PROGRAM_ID,
                accounts: vec![
                    AccountMeta::new_readonly(*market.key, true),
                    AccountMeta::new(*projected_ata.key, false),
                    AccountMeta::new_readonly(*eata.key, false),
                    AccountMeta::new(*magic_context.key, false),
                    AccountMeta::new_readonly(*magic_program.key, false),
                    AccountMeta::new(*magic_fee_vault.key, false),
                ],
                data: vec![5],
            },
            &[
                market.info.clone(),
                projected_ata.clone(),
                eata.clone(),
                magic_context.clone(),
                magic_program.clone(),
                magic_fee_vault.clone(),
                ephemeral_spl_program.clone(),
            ],
            &[&market_seeds],
        )?;
    }

    // This transition must be part of the state committed by MagicBlock. The
    // delegation program verifies that the PDA recreated by the callback is
    // byte-for-byte identical to the signed undelegation buffer, so mutating
    // the restored account in the callback is rejected as InvalidAccountDataAfterCPI.
    {
        let mut data = market.try_borrow_mut_data()?;
        get_mut_helper::<MarketFixed>(&mut data, 0_u32).set_ephemeral_session_active(false);
    }

    MagicIntentBundleBuilder::new(
        payer.as_ref().clone(),
        magic_context.clone(),
        magic_program.clone(),
    )
    .commit_and_undelegate(&[market.info.clone()])
    .build_and_invoke()
}

/// Delegation Program callback that recreates the canonical market PDA and
/// restores its committed data on the base layer. The signed delegation-owned
/// buffer is authoritative; caller-supplied seed bytes are never trusted.
pub(crate) fn process_undelegation_callback(
    program_id: &Pubkey,
    accounts: &[AccountInfo],
) -> ProgramResult {
    let account_iter = &mut accounts.iter();
    let market = next_account_info(account_iter)?;
    let buffer = next_account_info(account_iter)?;
    let payer = next_account_info(account_iter)?;
    let system_program = next_account_info(account_iter)?;

    require!(
        buffer.is_signer && buffer.owner == &DELEGATION_PROGRAM_ID,
        solana_program::program_error::ProgramError::InvalidAccountOwner,
        "Undelegation buffer must be signed and owned by the delegation program",
    )?;
    let (base_mint, quote_mint) = {
        let buffer_data: Ref<&mut [u8]> = buffer.try_borrow_data()?;
        require!(
            buffer_data.len() >= size_of::<MarketFixed>(),
            solana_program::program_error::ProgramError::InvalidAccountData,
            "Undelegation buffer is too small",
        )?;
        let fixed = get_helper::<MarketFixed>(&buffer_data, 0_u32);
        fixed.verify_discriminant()?;
        (*fixed.get_base_mint(), *fixed.get_quote_mint())
    };
    let (expected_market, _) = get_market_address(&base_mint, &quote_mint);
    require!(
        expected_market == *market.key,
        ManifestError::InvalidEphemeralMarket,
        "Undelegation target is not the canonical market PDA",
    )?;

    undelegate_account(
        market,
        program_id,
        buffer,
        payer,
        system_program,
        vec![
            b"market".to_vec(),
            base_mint.to_bytes().to_vec(),
            quote_mint.to_bytes().to_vec(),
        ],
    )?;

    Ok(())
}
