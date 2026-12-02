//! nAIce interoperability bridges.
//!
//! - **C ABI** (`use c.math`, `use c.stdio`) — declare/call direto no LLVM
//! - **Python** (`use python.math`) — CPython embutido via PyO3 + API C `naice_py_call_nf64`

pub mod c_abi;
pub mod python;

pub use c_abi::{lookup_c_function, BridgeType, CFunction, C_FUNCTIONS};
pub use python::{call_float, probe_module};
