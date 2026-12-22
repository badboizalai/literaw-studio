//! Memory budget, ledger and machine facts (REQ-P11-10, `contracts/memory_budget.rs`).

mod budget;
mod degrade;
mod ledger;
mod machine;

pub use budget::{MemoryBudget, compute_budget};
pub use degrade::{DegradeEvent, DegradeLadder, next_step};
pub use ledger::{
    AtomicLedger, Category, DegradeStep, LedgerSnapshot, MemoryLedger, OverBudget, Reservation,
};
pub use machine::MachineInfo;
