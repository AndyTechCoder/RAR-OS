//! RAR client vocabulary. No enrollment, authority creation, identity
//! selection, secret import, device or clock control in this interface.
#![forbid(unsafe_code)]
use core::fmt;
pub type Service=[u8;16];

#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub enum Error{
    Denied,Locked,Expired,Exhausted,Offline,Invalid,Unavailable,Clock,
    Background,Busy,Authentication,Stale,Capacity,Cancelled,
}
pub type Result<T>=core::result::Result<T,Error>;
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub enum Scope{Notify,Approximate,Precise,SignIn,Paired}
impl Scope{
    pub const ALL:[Self;5]=[Self::Notify,Self::Approximate,Self::Precise,Self::SignIn,Self::Paired];
    pub fn index(self)->usize{
        match self{Self::Notify=>0,Self::Approximate=>1,Self::Precise=>2,Self::SignIn=>3,Self::Paired=>4}
    }
}
/// An opaque reference. Even a valid reference has no authority for a
/// different calling process. Scope selection is checked at each operation.
#[derive(Clone,Copy,Eq,PartialEq)]
pub struct Ticket(pub(super) [u8;16]);
impl fmt::Debug for Ticket{
    fn fmt(&self,f:&mut fmt::Formatter<'_>)->fmt::Result{f.write_str("Ticket(redacted)")}
}
#[derive(Clone,Copy,Eq,PartialEq)]
pub struct Subject(pub [u8;16]);
impl fmt::Debug for Subject{
    fn fmt(&self,f:&mut fmt::Formatter<'_>)->fmt::Result{f.write_str("Subject(redacted)")}
}
#[derive(Clone,Copy,Eq,PartialEq)]
pub struct Position{
    pub lat_e7:i32,pub lon_e7:i32,pub accuracy_m:u32,pub measured:u64,
}
impl fmt::Debug for Position{
    fn fmt(&self,f:&mut fmt::Formatter<'_>)->fmt::Result{f.write_str("Position(redacted)")}
}

#[derive(Clone,Copy)]
pub struct Notice<'a>{
    pub id:u32,pub title:&'a str,pub body:&'a str,pub at:u64,pub until:u64,
}

/// A capability-checked app-facing view. Service-side metadata determines
/// who called and when. Network requests and consent prompts stay with the
/// trusted UI and transport. A missing provider reports Offline.
pub trait Mobile{
    fn notify(&mut self,access:Ticket,notice:Notice<'_>)->Result<()>;
    fn dismiss(&mut self,id:u32)->Result<()>;
    fn position(&mut self,access:Ticket,precise:bool)->Result<Position>;
    fn subject(&mut self,access:Ticket,service:Service)->Result<Subject>;
}
