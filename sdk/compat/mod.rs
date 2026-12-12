//! Native side of the optional channel. No foreign readers or engines.
#![forbid(unsafe_code)]
pub mod bridge;
pub mod protocol;
pub mod storage;
pub mod types;
pub mod view;
