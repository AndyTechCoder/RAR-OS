//! RFC 8446 sections 5, 6 and 7. A traffic key has exactly one owner.
//! Neither handshakes nor application channels can be cloned.
use super::{aead,check,header,keys::{self,Hash},Error,Result,ALERT,DATA,HS,MAX_DATA};

const MAX_SEQUENCE:u64=1<<20;
const MAX_EPOCH:u16=4095;
const KEY_UPDATE:u8=24;
const CLOSED:[u8;2]=[1,0];

pub(super) struct Traffic{
    secret:Hash,
    key:Hash,
    iv:[u8;12],
    sequence:u64,
    epoch:u16,
}
impl Drop for Traffic{
    fn drop(&mut self){
        keys::clear(&mut self.secret);
        keys::clear(&mut self.key);
        keys::clear(&mut self.iv);
    }
}
impl Traffic{
    pub fn new(secret:Hash)->Self{
        Self{key:keys::label(&secret,b"key",&[]),iv:keys::label(&secret,b"iv",&[]),
             secret,sequence:0,epoch:0}
    }
    pub fn finished(&self,transcript:&Hash)->Hash{
        let mut key=keys::label::<32>(&self.secret,b"finished",&[]);
        let result=keys::hmac(&key,&[transcript]);
        keys::clear(&mut key);
        result
    }
    fn update(&mut self)->Result<()>{
        if self.epoch>=MAX_EPOCH{return Err(Error::Exhausted);}
        let mut next=Self::new(keys::label(&self.secret,b"traffic upd",&[]));
        next.epoch=self.epoch+1;
        *self=next;
        Ok(())
    }
    fn nonce(&self)->Result<[u8;12]>{
        if self.sequence>=MAX_SEQUENCE{return Err(Error::Exhausted);}
        let mut iv=self.iv;
        for (b,n) in iv[4..].iter_mut().zip(self.sequence.to_be_bytes()){*b^=n;}
        Ok(iv)
    }
    pub fn seal(&mut self,kind:u8,content:&[u8],output:&mut[u8])->Result<usize>{
        if content.len()>MAX_DATA||output.len()<content.len()+22{return Err(Error::Bounds);}
        let nonce=self.nonce()?;
        let n=content.len();
        let (outer,body)=output[..n+22].split_at_mut(5);
        outer[..3].copy_from_slice(&[DATA,3,3]);
        outer[3..].copy_from_slice(&((n+17)as u16).to_be_bytes());
        body[..n].copy_from_slice(content);
        body[n]=kind;
        let tag=aead::seal(&self.key,&nonce,outer,&mut body[..=n]).map_err(|_|Error::Bounds)?;
        body[n+1..].copy_from_slice(&tag);
        self.sequence+=1;
        Ok(n+22)
    }
    pub fn open<'a>(&mut self,record:&'a mut[u8])->Result<(u8,&'a[u8])>{
        check(header(record)?==DATA&&record.len()>=22)?;
        let nonce=self.nonce()?;
        let (outer,body)=record.split_at_mut(5);
        let (cipher,tag)=body.split_at_mut(body.len()-16);
        let tag=<&[u8;16]>::try_from(&*tag).map_err(|_|Error::Invalid)?;
        aead::open(&self.key,&nonce,outer,cipher,tag).map_err(|_|Error::Authentication)?;
        self.sequence+=1;
        let i=cipher.iter().rposition(|&b|b!=0).ok_or(Error::Invalid)?;
        Ok((cipher[i],&cipher[..i]))
    }
}

struct Duplex{tx:Traffic,rx:Traffic,send_closed:bool,receive_closed:bool,reply:bool}
pub struct Channel{inner:Option<Duplex>}

#[derive(PartialEq,Eq)]
pub enum Incoming<'a>{
    Data(&'a[u8]),
    KeyUpdate{reply_required:bool},
    Close,
}
impl core::fmt::Debug for Incoming<'_>{
    fn fmt(&self,f:&mut core::fmt::Formatter<'_>)->core::fmt::Result{
        f.write_str(match self{
            Self::Data(_)=>"Data(redacted)",
            Self::KeyUpdate{..}=>"KeyUpdate",
            Self::Close=>"Close",
        })
    }
}
impl Channel{
    pub(super) fn new(tx:Traffic,rx:Traffic)->Self{
        Self{inner:Some(Duplex{tx,rx,send_closed:false,receive_closed:false,reply:false})}
    }
    /// Drop both directions without attempting a new transfer.
    pub fn cancel(&mut self){self.inner=None;}

    pub fn receive<'a>(&mut self,record:&'a mut[u8])->Result<Incoming<'a>>{
        let mut inner=self.inner.take().ok_or(Error::State)?;
        if inner.receive_closed{return Err(Error::State);}
        let (kind,payload)=inner.rx.open(record)?;
        let event=match (kind,payload){
            (DATA,_ )=>Incoming::Data(payload),
            (ALERT,[1,0])=>{
                inner.receive_closed=true;
                Incoming::Close
            }
            (HS,[KEY_UPDATE,0,0,1,flag @ (0|1)])=>{
                inner.rx.update()?;
                if *flag==1&&!inner.send_closed{inner.reply=true;}
                Incoming::KeyUpdate{reply_required:inner.reply}
            }
            _=>return Err(Error::Invalid),
        };
        self.inner=Some(inner);
        Ok(event)
    }
    fn send(&mut self,kind:u8,data:&[u8],out:&mut[u8])->Result<usize>{
        let mut inner=self.inner.take().ok_or(Error::State)?;
        if inner.send_closed||inner.reply&&kind!=HS{return Err(Error::State);}
        if kind==HS&&inner.tx.epoch>=MAX_EPOCH{return Err(Error::Exhausted);}
        if data.len()>MAX_DATA{return Err(Error::Bounds);}
        if out.len()<data.len()+22{
            if kind==DATA{self.inner=Some(inner);}
            return Err(Error::Bounds);
        }
        let n=inner.tx.seal(kind,data,out)?;
        if kind==HS{
            inner.tx.update()?;
            inner.reply=false;
        }else if kind==ALERT{inner.send_closed=true;}
        self.inner=Some(inner);
        Ok(n)
    }
    pub fn write(&mut self,data:&[u8],out:&mut[u8])->Result<usize>{
        self.send(DATA,data,out)
    }
    pub fn key_update(&mut self,request:bool,out:&mut[u8])->Result<usize>{
        if request&&self.inner.as_ref().is_some_and(|inner|inner.reply){
            self.cancel();
            return Err(Error::State);
        }
        self.send(HS,&[KEY_UPDATE,0,0,1,u8::from(request)],out)
    }
    pub fn close(&mut self,out:&mut[u8])->Result<usize>{self.send(ALERT,&CLOSED,out)}
    pub fn finish(self)->Result<()>{
        let inner=self.inner.ok_or(Error::State)?;
        if inner.send_closed&&inner.receive_closed{Ok(())}else{Err(Error::Truncated)}
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    fn peers()->(Channel,Channel){
        (Channel::new(Traffic::new([2;32]),Traffic::new([4;32])),
         Channel::new(Traffic::new([4;32]),Traffic::new([2;32])))
    }
    #[test]
    fn short_output_never_advances_nonce_and_exhaustion_is_sticky(){
        let (mut a,mut b)=peers();
        let mut record=[0;64];
        assert_eq!(a.write(b"hello",&mut record[..10]),Err(Error::Bounds));
        let n=a.write(b"hello",&mut record).unwrap();
        assert_eq!(b.receive(&mut record[..n]),Ok(Incoming::Data(b"hello")));
        a.inner.as_mut().unwrap().tx.sequence=MAX_SEQUENCE;
        assert_eq!(a.write(b"x",&mut record),Err(Error::Exhausted));
        assert_eq!(a.write(b"",&mut record),Err(Error::State));
        b.inner.as_mut().unwrap().tx.epoch=MAX_EPOCH;
        let before=record;
        assert_eq!(b.key_update(false,&mut record),Err(Error::Exhausted));
        assert_eq!(record,before);
        assert_eq!(b.close(&mut record),Err(Error::State));
    }
    #[test]
    fn zero_padding_and_invalid_type(){
        let (mut a,mut b)=peers();
        let mut r=[0;128];
        let n=a.inner.as_mut().unwrap().tx.seal(0,&[b'x',DATA,0,0],&mut r).unwrap();
        assert_eq!(b.receive(&mut r[..n]),Ok(Incoming::Data(b"x")));
        let n=a.inner.as_mut().unwrap().tx.seal(0,&[0,0],&mut r).unwrap();
        assert_eq!(b.receive(&mut r[..n]),Err(Error::Invalid));
        assert_eq!(b.close(&mut r),Err(Error::State));
    }
    #[test]
    fn rekey_requires_reply_before_application_data(){
        let (mut a,mut b)=peers();
        let mut r=[0;128];
        let n=a.key_update(true,&mut r).unwrap();
        assert_eq!(b.receive(&mut r[..n]),Ok(Incoming::KeyUpdate{reply_required:true}));
        assert_eq!(b.write(b"late update",&mut r),Err(Error::State));
        assert_eq!(b.key_update(false,&mut r),Err(Error::State));
    }
}
