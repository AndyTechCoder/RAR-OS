//! Fixed TLS 1.3 paired endpoint negotiation. No tickets or early data.
use super::{check,codec::{Reader,Writer},keys::{self,Hash},Error,Pair,Result,PROTOCOL,TLS12,TLS13};

const SUITE:u16=0x1303;
const GROUP:u16=29;
const GROUPS:u16=10;
const SIGNATURES:u16=13;
const ALPN:u16=16;
const PSK:u16=41;
const EARLY:u16=42;
const VERSIONS:u16=43;
const MODES:u16=45;
const SHARE:u16=51;
const HRR:Hash=[
    0xcf,0x21,0xad,0x74,0xe5,0x9a,0x61,0x11,0xbe,0x1d,0x8c,0x02,0x1e,0x65,0xb8,0x91,
    0xc2,0xa2,0x11,0x16,0x7a,0xbb,0x8c,0x5e,0x07,0x9e,0x09,0xe2,0xc8,0xa8,0x33,0x9c,
];
pub(super) const CH:u8=1;
pub(super) const SH:u8=2;
pub(super) const EE:u8=8;

fn binder(early:&Hash,prefix:&[u8])->Hash{
    let mut secret=keys::derive(early,b"ext binder",&keys::digest(&[]));
    let mut finished=keys::label::<32>(&secret,b"finished",b"");
    keys::clear(&mut secret);
    let value=keys::hmac(&finished,&[&keys::digest(&[prefix])]);
    keys::clear(&mut finished);
    value
}

fn protocol(w:&mut Writer<'_>)->Result<()>{
    let a=w.start(ALPN)?;
    let b=w.mark()?;
    w.short(PROTOCOL)?;
    w.end(b)?;
    w.end(a)
}
fn selected(payload:&[u8])->Result<()>{
    let mut r=Reader(payload);
    let mut names=Reader(r.long()?);r.end()?;
    if names.short()?!=PROTOCOL{return Err(Error::Unsupported);}
    names.end()
}

pub(super) fn client(pair:&Pair,early:&Hash,random:&Hash,key:&Hash,out:&mut[u8])->Result<usize>{
    let mut w=Writer::new(out);
    let start=w.message(CH)?;
    w.word(TLS12)?;
    w.put(random)?;
    w.byte(0)?; // No legacy session identifier.
    w.long(&SUITE.to_be_bytes())?;
    w.short(&[0])?;
    let extensions=w.mark()?;
    w.field(VERSIONS,&[2,3,4])?;
    w.field(GROUPS,&[0,2,0,29])?;
    w.field(SIGNATURES,&[0,2,8,7])?;
    let share=w.start(SHARE)?;
    w.word(36)?;
    w.field(GROUP,key)?;
    w.end(share)?;
    protocol(&mut w)?;
    w.field(MODES,&[1,1])?;
    let psk=w.start(PSK)?;
    let ids=w.mark()?;
    w.long(&pair.identity)?;
    w.put(&[0;4])?;
    w.end(ids)?;
    let trunc=w.len();
    w.word(33)?;
    w.short(&[0;32])?;
    w.end(psk)?;
    w.end(extensions)?;
    w.end(start)?;
    let mac=binder(early,&w.filled()[..trunc]);
    w.patch(trunc+3,&mac)?;
    Ok(w.len())
}

pub(super) fn server(random:&Hash,key:&Hash,session_id:&[u8],out:&mut[u8])->Result<usize>{
    let mut w=Writer::new(out);
    let start=w.message(SH)?;
    w.word(TLS12)?;
    w.put(random)?;
    w.short(session_id)?;
    w.word(SUITE)?;
    w.byte(0)?;
    let extensions=w.mark()?;
    w.field(VERSIONS,&TLS13.to_be_bytes())?;
    let share=w.start(SHARE)?;
    w.field(GROUP,key)?;
    w.end(share)?;
    w.field(PSK,&[0,0])?;
    w.end(extensions)?;
    w.end(start)?;
    Ok(w.len())
}

pub(super) fn encrypted(out:&mut[u8])->Result<usize>{
    let mut w=Writer::new(out);
    let start=w.message(EE)?;
    let extensions=w.mark()?;
    protocol(&mut w)?;
    w.end(extensions)?;
    w.end(start)?;
    Ok(w.len())
}

fn list(bytes:&[u8],value:u16)->Result<()>{
    check(bytes.len()%2==0)?;
    if bytes.chunks_exact(2).any(|p|p==value.to_be_bytes()){Ok(())}
    else{Err(Error::Unsupported)}
}

/// Track every extension ID, including unrecognized or private ones.
fn visit<'a>(mut r:Reader<'a>,mut accept:impl FnMut(u16,&'a[u8],bool)->Result<()>)->Result<()>{
    let mut ext=Reader(r.long()?);
    r.end()?;
    let mut seen=[0u16;32];
    let mut count=0;
    while !ext.0.is_empty(){
        let id=ext.word()?;
        let payload=ext.long()?;
        check(count<seen.len()&&!seen[..count].contains(&id))?;
        seen[count]=id;
        count+=1;
        accept(id,payload,ext.0.is_empty())?;
    }
    Ok(())
}

pub(super) fn parse_client<'a>(frame:&'a[u8],pair:&Pair,early:&Hash)->Result<(Hash,&'a[u8])>{
    let mut r=Reader(frame.get(4..).ok_or(Error::Truncated)?);
    check(r.word()?==TLS12)?;
    r.take(32)?;
    let session_id=r.short()?;
    check(session_id.len()<=32)?;
    list(r.long()?,SUITE)?;
    check(r.short()?==[0])?;
    let mut key=None;
    let mut flags=0u8;
    visit(r,|id,payload,last|{
        let mut v=Reader(payload);
        match id{
            GROUPS=>{list(v.long()?,GROUP)?;flags|=1;}
            VERSIONS=>{list(v.short()?,TLS13)?;flags|=2;}
            MODES=>{check(v.short()?.contains(&1))?;flags|=4;}
            SHARE=>{
                let mut shares=Reader(v.long()?);
                while !shares.0.is_empty(){
                    let group=shares.word()?;
                    let bytes=shares.long()?;
                    check(!bytes.is_empty())?;
                    if group==GROUP{
                        check(key.is_none())?;
                        key=Some(bytes.try_into().map_err(|_|Error::Invalid)?);
                    }
                }
            }
            ALPN=>{flags|=8;return selected(payload);}
            EARLY=>return Err(Error::Unsupported),
            PSK=>{
                check(last)?;
                let mut ids=Reader(v.long()?);
                let name=ids.long()?;
                ids.take(4)?; // External identities ignore obfuscated ticket age.
                ids.end()?;
                let prefix=frame.len()-v.0.len();
                let mut binders=Reader(v.long()?);
                let proof=binders.short()?;
                binders.end()?;
                let mac=binder(early,&frame[..prefix]);
                if !(keys::equal(name,&pair.identity)&keys::equal(proof,&mac)){
                    return Err(Error::Authentication);
                }
                flags|=16;
            }
            _=>return Ok(()),
        }
        v.end()
    })?;
    if flags!=31{return Err(Error::Unsupported);}
    Ok((key.ok_or(Error::Unsupported)?,session_id))
}

pub(super) fn parse_server(body:&[u8])->Result<Hash>{
    let mut r=Reader(body);
    check(r.word()?==TLS12)?;
    if r.array::<32>()?==&HRR{return Err(Error::Unsupported);}
    check(r.short()?.is_empty()&&r.word()?==SUITE&&r.byte()?==0)?;
    let mut key=None;
    let mut flags=0;
    visit(r,|id,bytes,_|{
        let mut v=Reader(bytes);
        match id{
            VERSIONS=>{check(v.word()?==TLS13)?;flags|=1;}
            PSK=>{check(v.word()?==0)?;flags|=2;}
            SHARE=>{
                check(v.word()?==GROUP)?;
                key=Some(v.long()?.try_into().map_err(|_|Error::Invalid)?);
            }
            _=>return Err(Error::Unsupported),
        }
        v.end()
    })?;
    if flags!=3{return Err(Error::Unsupported);}
    key.ok_or(Error::Unsupported)
}

pub(super) fn parse_encrypted(body:&[u8])->Result<()>{
    let mut alpn=false;
    visit(Reader(body),|id,bytes,_|match id{
        ALPN=>{alpn=true;selected(bytes)}
        GROUPS=>{
            let mut r=Reader(bytes);
            list(r.long()?,GROUP)?;
            r.end()
        }
        _=>Err(Error::Unsupported),
    })?;
    if alpn{Ok(())}else{Err(Error::Unsupported)}
}
