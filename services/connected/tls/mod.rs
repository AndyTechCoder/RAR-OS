//! TLS 1.3 paired service profile. See docs/interfaces/connected-v0.md.
//! The caller owns stream assembly and deadlines. All errors are terminal
//! except insufficient caller output space on application writes.
#![forbid(unsafe_code)]
use super::{aead,agreement,keys,sha256::Sha256};
mod codec;
mod hello;
mod traffic;
mod handshake;
pub use handshake::{Handshake,Pair};
pub use traffic::{Channel,Incoming};

#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub enum Error{Bounds,Invalid,Unsupported,Identity,Authentication,State,Exhausted,Truncated}
type Result<T>=core::result::Result<T,Error>;
pub const PROTOCOL:&[u8]=b"rar-link/1";
pub const MAX_DATA:usize=aead::MAX_DATA-1;
pub const MAX_RECORD:usize=5+aead::MAX_DATA+16;
pub const FLIGHT:usize=2048;
const TLS12:u16=0x0303;
const TLS13:u16=0x0304;
const CHANGE:u8=20;
const ALERT:u8=21;
const HS:u8=22;
const DATA:u8=23;
const FINISHED:u8=20;

fn check(ok:bool)->Result<()>{if ok{Ok(())}else{Err(Error::Invalid)}}

/// Size of one complete record, or None while the header is incomplete.
/// A stream consumer must retain trailing records for subsequent calls.
pub fn record_len(bytes:&[u8])->Result<Option<usize>>{
    if bytes.len()<5{return Ok(None);}
    check(matches!(bytes[0],CHANGE|ALERT|HS|DATA)&&bytes[1]==3&&
        (bytes[2]==3||bytes[0]==HS&&bytes[2]==1))?;
    let size=u16::from_be_bytes([bytes[3],bytes[4]])as usize;
    if size==0||size+5>MAX_RECORD{return Err(Error::Bounds);}
    Ok(Some(size+5))
}

fn header(bytes:&[u8])->Result<u8>{
    if record_len(bytes)?!=Some(bytes.len()){return Err(Error::Truncated);}
    Ok(bytes[0])
}

#[cfg(test)]
mod tests;
