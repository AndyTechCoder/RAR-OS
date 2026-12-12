//! Synthetic paired RAR identity provider. The service and broker derive
//! independent request, response and pseudonym keys for a single pairing.
//! There is no password, local account ID, or reusable bearer token on wire.
use super::{keys::{self,Hash},mobile::{Error,Result,Service,Subject}};

pub const REQUEST:usize=112;
pub const RESPONSE:usize=88;
pub struct Provider{
    pub(super) id:Service,
    client:Hash,server:Hash,alias:Hash,
    last:u64,
}
impl Drop for Provider{
    fn drop(&mut self){
        keys::clear(&mut self.client);
        keys::clear(&mut self.server);
        keys::clear(&mut self.alias);
    }
}
impl Provider{
    /// This authority is bound to one service and one enrollment. No
    /// persisted replay state across power cycles. Use a fresh key per pair.
    pub fn new(id:Service,mut key:Hash)->Result<Self>{
        if id==[0;16]||keys::equal(&key,&[0;32]){
            keys::clear(&mut key);return Err(Error::Invalid);
        }
        let make=|purpose:&[u8]|keys::hmac(&key,&[b"RAR mobile service v0",&id,purpose]);
        let result=Self{id,client:make(b"challenge"),server:make(b"proof"),
            alias:make(b"subject"),last:0};
        keys::clear(&mut key);
        Ok(result)
    }
    pub(super) fn challenge(&self,alias:&[u8;16],app:&Hash,serial:u64,nonce:&[u8;16])->[u8;REQUEST]{
        let mut r=[0;REQUEST];
        r[..8].copy_from_slice(b"RARSIGN0");
        r[8..24].copy_from_slice(&self.id);
        r[24..40].copy_from_slice(alias);
        r[40..56].copy_from_slice(&app[..16]);
        r[56..64].copy_from_slice(&serial.to_be_bytes());
        r[64..80].copy_from_slice(nonce);
        let tag=keys::hmac(&self.client,&[&r[..80]]);
        r[80..].copy_from_slice(&tag);
        r
    }
    pub fn answer(&mut self,request:&[u8])->Result<[u8;RESPONSE]>{
        if request.len()!=REQUEST||&request[..8]!=b"RARSIGN0"||request[8..24]!=self.id||
            !keys::equal(&keys::hmac(&self.client,&[&request[..80]]),&request[80..]){
            return Err(Error::Authentication);
        }
        let serial=u64::from_be_bytes(request[56..64].try_into().unwrap());
        if serial<=self.last{return Err(Error::Stale);}
        self.last=serial;
        let mut r=[0;RESPONSE];
        r[..8].copy_from_slice(b"RARAUTH0");
        r[8..40].copy_from_slice(&keys::digest(&[request]));
        let subject=keys::hmac(&self.alias,&[&request[24..56]]);
        r[40..56].copy_from_slice(&subject[..16]);
        let tag=keys::hmac(&self.server,&[&r[..56]]);
        r[56..].copy_from_slice(&tag);
        Ok(r)
    }
    pub(super) fn verify(&self,expected:&Hash,reply:&[u8])->Result<Subject>{
        if reply.len()!=RESPONSE||&reply[..8]!=b"RARAUTH0"||
            !(keys::equal(&reply[8..40],expected)&
              keys::equal(&keys::hmac(&self.server,&[&reply[..56]]),&reply[56..])){
            return Err(Error::Authentication);
        }
        Ok(Subject(reply[40..56].try_into().unwrap()))
    }
}
