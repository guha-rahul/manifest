use bytemuck::{Pod, Zeroable};
use hypertree::PodBool;
use shank::ShankAccount;
use solana_program::{program_error::ProgramError, pubkey::Pubkey};

use crate::{
    quantities::{BaseAtoms, GlobalAtoms, QuoteAtoms, QuoteAtomsPerBaseAtom},
    state::OrderType,
};

/// Serialize and log an event
///
/// Note that this is done instead of a self-CPI, which would be more reliable
/// as explained here
/// <https://github.com/coral-xyz/anchor/blob/59ee310cfa18524e7449db73604db21b0e04780c/lang/attribute/event/src/lib.rs#L104>
/// because the goal of this program is to minimize the number of input
/// accounts, so including the signer for the self CPI is not worth it.
/// Also, be compatible with anchor parsing clients.
#[cfg(not(feature = "certora"))]
#[inline(never)] // ensure fresh stack frame
pub fn emit_stack<T: bytemuck::Pod + Discriminant>(e: T) -> Result<(), ProgramError> {
    // stack buffer, stack frames are 4kb
    let mut buffer: [u8; 3000] = [0u8; 3000];
    buffer[..8].copy_from_slice(&T::discriminant());
    *bytemuck::from_bytes_mut::<T>(&mut buffer[8..8 + std::mem::size_of::<T>()]) = e;

    solana_program::log::sol_log_data(&[&buffer[..(std::mem::size_of::<T>() + 8)]]);
    Ok(())
}

// Do not emit logs for formal verification.
#[cfg(feature = "certora")]
pub fn emit_stack<T: bytemuck::Pod + Discriminant>(_e: T) -> Result<(), ProgramError> {
    Ok(())
}

#[repr(C)]
#[derive(Clone, Copy, Zeroable, Pod, ShankAccount)]
pub struct CreateMarketLog {
    pub market: Pubkey,
    pub creator: Pubkey,
    pub base_mint: Pubkey,
    pub quote_mint: Pubkey,
}

#[repr(C)]
#[derive(Clone, Copy, Zeroable, Pod, ShankAccount)]
pub struct ClaimSeatLog {
    pub market: Pubkey,
    pub trader: Pubkey,
}

#[repr(C)]
#[derive(Clone, Copy, Zeroable, Pod, ShankAccount)]
pub struct DepositLog {
    pub market: Pubkey,
    pub trader: Pubkey,
    pub mint: Pubkey,
    pub amount_atoms: u64,
}

#[repr(C)]
#[derive(Clone, Copy, Zeroable, Pod, ShankAccount)]
pub struct WithdrawLog {
    pub market: Pubkey,
    pub trader: Pubkey,
    pub mint: Pubkey,
    pub amount_atoms: u64,
}

#[repr(C)]
#[derive(Clone, Copy, Zeroable, Pod, ShankAccount)]
pub struct FillLog {
    pub market: Pubkey,
    pub maker: Pubkey,
    pub taker: Pubkey,
    pub base_mint: Pubkey,
    pub quote_mint: Pubkey,
    pub price: QuoteAtomsPerBaseAtom,
    pub base_atoms: BaseAtoms,
    pub quote_atoms: QuoteAtoms,
    pub maker_sequence_number: u64,
    pub taker_sequence_number: u64,
    pub taker_is_buy: PodBool,
    pub is_maker_global: PodBool,
    pub _padding: [u8; 14],
}

#[repr(C)]
#[derive(Clone, Copy, Zeroable, Pod, ShankAccount)]
pub struct PlaceOrderLog {
    pub market: Pubkey,
    pub trader: Pubkey,
    pub price: QuoteAtomsPerBaseAtom,
    pub base_atoms: BaseAtoms,
    pub order_sequence_number: u64,
    pub order_index: u32,
    pub last_valid_slot: u32,
    pub order_type: OrderType,
    pub is_bid: PodBool,
    pub _padding: [u8; 6],
}

#[repr(C)]
#[derive(Clone, Copy, Zeroable, Pod, ShankAccount)]
pub struct PlaceOrderLogV2 {
    pub market: Pubkey,
    pub trader: Pubkey,
    pub payer: Pubkey,
    pub price: QuoteAtomsPerBaseAtom,
    pub base_atoms: BaseAtoms,
    pub order_sequence_number: u64,
    pub order_index: u32,
    pub last_valid_slot: u32,
    pub order_type: OrderType,
    pub is_bid: PodBool,
    pub _padding: [u8; 6],
}

#[repr(C)]
#[derive(Clone, Copy, Zeroable, Pod, ShankAccount)]
pub struct CancelOrderLog {
    pub market: Pubkey,
    pub trader: Pubkey,
    pub order_sequence_number: u64,
}

#[repr(C)]
#[derive(Clone, Copy, Zeroable, Pod, ShankAccount)]
pub struct GlobalCreateLog {
    pub global: Pubkey,
    pub creator: Pubkey,
}

#[repr(C)]
#[derive(Clone, Copy, Zeroable, Pod, ShankAccount)]
pub struct GlobalAddTraderLog {
    pub global: Pubkey,
    pub trader: Pubkey,
}

#[repr(C)]
#[derive(Clone, Copy, Zeroable, Pod, ShankAccount)]
pub struct GlobalClaimSeatLog {
    pub global: Pubkey,
    pub market: Pubkey,
    pub trader: Pubkey,
}

#[repr(C)]
#[derive(Clone, Copy, Zeroable, Pod, ShankAccount)]
pub struct GlobalDepositLog {
    pub global: Pubkey,
    pub trader: Pubkey,
    pub global_atoms: GlobalAtoms,
}

#[repr(C)]
#[derive(Clone, Copy, Zeroable, Pod, ShankAccount)]
pub struct GlobalWithdrawLog {
    pub global: Pubkey,
    pub trader: Pubkey,
    pub global_atoms: GlobalAtoms,
}

#[repr(C)]
#[derive(Clone, Copy, Zeroable, Pod, ShankAccount)]
pub struct GlobalEvictLog {
    pub evictor: Pubkey,
    pub evictee: Pubkey,
    pub evictor_atoms: GlobalAtoms,
    pub evictee_atoms: GlobalAtoms,
}

#[repr(C)]
#[derive(Clone, Copy, Zeroable, Pod, ShankAccount)]
pub struct GlobalCleanupLog {
    pub cleaner: Pubkey,
    pub maker: Pubkey,
    pub amount_desired: GlobalAtoms,
    pub amount_deposited: GlobalAtoms,
}

pub trait Discriminant {
    fn discriminant() -> [u8; 8];
}

macro_rules! discriminant {
    ($type_name:ident, $value:ident, $test_name:ident) => {
        impl Discriminant for $type_name {
            fn discriminant() -> [u8; 8] {
                $value
            }
        }

        #[test]
        fn $test_name() {
            let mut buffer: [u8; 8] = [0u8; 8];
            let discriminant: u64 = crate::utils::get_discriminant::<$type_name>().unwrap();
            buffer[..8].copy_from_slice(&u64::to_le_bytes(discriminant));
            assert_eq!(buffer, $type_name::discriminant());
        }
    };
}

const CREATE_MARKET_LOG_DISCRIMINANT: [u8; 8] = [218, 105, 93, 188, 122, 234, 92, 184];
const CLAIM_SEAT_LOG_DISCRIMINANT: [u8; 8] = [127, 64, 188, 103, 188, 199, 207, 186];
const DEPOSIT_LOG_DISCRIMINANT: [u8; 8] = [213, 244, 153, 248, 73, 32, 29, 15];
const WITHDRAW_LOG_DISCRIMINANT: [u8; 8] = [145, 157, 11, 163, 68, 185, 202, 214];
const FILL_LOG_DISCRIMINANT: [u8; 8] = [122, 182, 209, 102, 248, 217, 248, 210];
const PLACE_ORDER_LOG_DISCRIMINANT: [u8; 8] = [25, 194, 158, 250, 117, 249, 171, 232];
const PLACE_ORDER_LOG_V2_DISCRIMINANT: [u8; 8] = [171, 149, 229, 103, 114, 185, 236, 88];
const CANCEL_ORDER_LOG_DISCRIMINANT: [u8; 8] = [234, 102, 18, 31, 8, 199, 43, 15];
const GLOBAL_CREATE_LOG_DISCRIMINANT: [u8; 8] = [54, 120, 227, 212, 32, 157, 189, 206];
const GLOBAL_ADD_TRADER_LOG_DISCRIMINANT: [u8; 8] = [186, 219, 66, 61, 236, 208, 94, 53];
const GLOBAL_CLAIM_SEAT_LOG_DISCRIMINANT: [u8; 8] = [222, 251, 115, 254, 105, 188, 170, 182];
const GLOBAL_DEPOSIT_LOG_DISCRIMINANT: [u8; 8] = [7, 32, 195, 235, 114, 46, 112, 233];
const GLOBAL_WITHDRAW_LOG_DISCRIMINANT: [u8; 8] = [49, 190, 251, 88, 255, 19, 201, 35];
const GLOBAL_EVICT_LOG_DISCRIMINANT: [u8; 8] = [215, 196, 70, 164, 208, 105, 147, 43];
const GLOBAL_CLEANUP_LOG_DISCRIMINANT: [u8; 8] = [116, 91, 123, 125, 198, 91, 101, 111];

discriminant!(
    CreateMarketLog,
    CREATE_MARKET_LOG_DISCRIMINANT,
    test_create_market_log
);
discriminant!(
    ClaimSeatLog,
    CLAIM_SEAT_LOG_DISCRIMINANT,
    test_claim_seat_log
);
discriminant!(DepositLog, DEPOSIT_LOG_DISCRIMINANT, test_deposit_log);
discriminant!(WithdrawLog, WITHDRAW_LOG_DISCRIMINANT, test_withdraw_log);
discriminant!(FillLog, FILL_LOG_DISCRIMINANT, test_fill_log);
discriminant!(
    PlaceOrderLog,
    PLACE_ORDER_LOG_DISCRIMINANT,
    test_place_order
);
discriminant!(
    PlaceOrderLogV2,
    PLACE_ORDER_LOG_V2_DISCRIMINANT,
    test_place_order_v2
);
discriminant!(
    CancelOrderLog,
    CANCEL_ORDER_LOG_DISCRIMINANT,
    test_cancel_order
);
discriminant!(
    GlobalCreateLog,
    GLOBAL_CREATE_LOG_DISCRIMINANT,
    test_global_create_log
);
discriminant!(
    GlobalAddTraderLog,
    GLOBAL_ADD_TRADER_LOG_DISCRIMINANT,
    test_global_add_trader_log
);
discriminant!(
    GlobalClaimSeatLog,
    GLOBAL_CLAIM_SEAT_LOG_DISCRIMINANT,
    test_global_claim_seat_log
);
discriminant!(
    GlobalDepositLog,
    GLOBAL_DEPOSIT_LOG_DISCRIMINANT,
    test_global_deposit_log
);
discriminant!(
    GlobalWithdrawLog,
    GLOBAL_WITHDRAW_LOG_DISCRIMINANT,
    test_global_withdraw_log
);
discriminant!(
    GlobalEvictLog,
    GLOBAL_EVICT_LOG_DISCRIMINANT,
    test_global_evict_log
);
discriminant!(
    GlobalCleanupLog,
    GLOBAL_CLEANUP_LOG_DISCRIMINANT,
    test_global_cleanup_log
);
