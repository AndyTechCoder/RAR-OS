//! Incremental TLS record assembly over the bounded TCP queues. Record
//! boundaries need not match either segment or application read boundaries.
//! The caller retires the entire stream on error.
use super::{keys::{self,Hash},tcp::Connection,tls::{self,Handshake,Pair,Channel,Incoming}};
use core::ops::Range;

#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub enum Error{Transport,Protocol(tls::Error),Truncated,Closed}
impl From<tls::Error> for Error{fn from(e:tls::Error)->Self{Self::Protocol(e)}}
pub(super) type Result<T>=core::result::Result<T,Error>;

pub(super) struct Stream{
    handshake:Option<Handshake>,channel:Option<Channel>,
    input:[u8;tls::MAX_RECORD],used:usize,needed:usize,
    out:[u8;tls::MAX_RECORD],pending:usize,
    app:[u8;tls::MAX_DATA],ready:Range<usize>,
    sent_close:bool,received_close:bool,finished:bool,
    records:u32,
}
impl Drop for Stream{
    fn drop(&mut self){
        keys::clear(&mut self.app);keys::clear(&mut self.input);keys::clear(&mut self.out);
    }
}
impl Stream{
    pub fn new(server:bool,pair:Pair,seed:Hash)->Result<Self>{
        let mut out=[0;tls::MAX_RECORD];
        let (handshake,pending)=if server{(Handshake::server(pair,seed)?,0)}
            else{Handshake::client(pair,seed,&mut out)?};
        Ok(Self{handshake:Some(handshake),channel:None,input:[0;tls::MAX_RECORD],used:0,needed:5,
            out,pending,app:[0;tls::MAX_DATA],ready:0..0,sent_close:false,received_close:false,
            finished:false,records:0})
    }
    pub fn authenticated(&self)->bool{self.channel.is_some()||self.finished}
    pub fn readable(&self)->usize{self.ready.len()}
    pub(super) fn idle_input(&self)->bool{self.used==0 && self.ready.is_empty() && !self.received_close}
    pub fn records(&self)->u32{self.records}
    pub fn received_close(&self)->bool{self.received_close}
    pub fn finished(&self)->bool{self.finished}
    fn record(&mut self)->Result<()>{
        self.records=self.records.saturating_add(1);
        let message=&mut self.input[..self.used];
        if let Some(hs)=&mut self.handshake{
            self.pending=hs.receive(message,&mut self.out)?;
            if hs.ready(){
                let complete=self.handshake.take().ok_or(Error::Closed)?.finish()?;
                self.channel=Some(complete);
            }
        }else{
            let channel=self.channel.as_mut().ok_or(Error::Closed)?;
            match channel.receive(message)?{
                Incoming::Close=>self.received_close=true,
                Incoming::KeyUpdate{reply_required}=>{
                    if reply_required{self.pending=channel.key_update(false,&mut self.out)?;}
                }
                Incoming::Data(bytes)=>{
                    self.app[..bytes.len()].copy_from_slice(bytes);
                    self.ready=0..bytes.len();
                }
            }
        }
        keys::clear(message);
        self.used=0;
        self.needed=5;
        Ok(())
    }
    pub fn poll(&mut self,now:u64,c:&mut Connection)->Result<()>{
        if self.received_close&&c.buffered()>0{return Err(Error::Closed);}
        if self.finished||!c.connected(){return Ok(());}
        for _ in 0..16{
            if self.pending!=0{
                if c.writable()<self.pending{break;}
                c.write(now,&self.out[..self.pending]).map_err(|_|Error::Transport)?;
                self.pending=0;
            }
            if self.received_close{
                if c.buffered()>0{return Err(Error::Closed);}
                if self.sent_close{
                    self.channel.take().ok_or(Error::Closed)?.finish()?;
                    c.close_write(now).map_err(|_|Error::Transport)?;
                    self.finished=true;
                }
                break;
            }
            if self.readable()!=0{break;}
            let n=c.read(now,&mut self.input[self.used..self.needed]).map_err(|_|Error::Transport)?;
            self.used+=n;
            if self.used<self.needed{
                if c.eof(){return Err(Error::Truncated);}
                break;
            }
            if self.needed==5{
                self.needed=tls::record_len(&self.input[..5])?.ok_or(Error::Truncated)?;
                continue;
            }
            self.record()?;
        }
        Ok(())
    }
    pub fn write(&mut self,data:&[u8])->Result<usize>{
        if self.sent_close||self.finished{return Err(Error::Closed);}
        if self.pending!=0||self.channel.is_none()||data.is_empty(){return Ok(0);}
        let n=data.len().min(tls::MAX_DATA);
        self.pending=self.channel.as_mut().ok_or(Error::Closed)?.write(&data[..n],&mut self.out)?;
        Ok(n)
    }
    pub fn read(&mut self,out:&mut[u8])->usize{
        let n=out.len().min(self.ready.len());
        let start=self.ready.start;
        out[..n].copy_from_slice(&self.app[start..start+n]);
        keys::clear(&mut self.app[start..start+n]);
        self.ready.start+=n;
        n
    }
    pub fn rotate(&mut self)->Result<bool>{
        if self.sent_close||self.finished{return Err(Error::Closed);}
        if self.pending!=0||self.channel.is_none(){return Ok(false);}
        self.pending=self.channel.as_mut().ok_or(Error::Closed)?.key_update(true,&mut self.out)?;
        Ok(true)
    }
    pub fn close(&mut self)->Result<bool>{
        if self.sent_close{return Ok(true);}
        if self.pending!=0||self.channel.is_none(){return Ok(false);}
        self.pending=self.channel.as_mut().ok_or(Error::Closed)?.close(&mut self.out)?;
        self.sent_close=true;
        Ok(true)
    }
}
