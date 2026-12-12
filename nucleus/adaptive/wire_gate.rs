//! Single-use authority over the fixed board adapter. No caller-selected
//! memory, ports, IRQs, packet queues or device addresses.
#![forbid(unsafe_code)]
use super::{Board,abi::{CLIENT_MAC,SERVICE_MAC,DENIED}};

#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub enum Command{
    Start([u8;6]),Receive,Transmit(u16),Register(u8),Set(u8,u8),Word,PutWord(u16),Reset,
}
impl Command{
    pub fn parse(op:u64,value:u64)->Option<Self>{
        match op{
            1 if value==0=>Some(Self::Receive),
            2 if (60..=1514).contains(&value)=>Some(Self::Transmit(value as u16)),
            3 if value<16=>Some(Self::Register(value as u8)),
            4 if value<=65535=>{
                let [r,b]=(value as u16).to_le_bytes();
                if r>=16||r==0&&!matches!(b,0x21|0x22|0x61|0x62|0x0a|0x12|0x26)||r==15&&b!=0{
                    return None;
                }
                Some(Self::Set(r,b))
            }
            5 if value==0=>Some(Self::Word),
            6 if value<=65535=>Some(Self::PutWord(value as u16)),
            7 if value==0=>Some(Self::Reset),
            _=>None,
        }
    }
}

pub struct Gate{used:bool,active:bool,started:bool,mac:[u8;6],end:u64,calls:u32}
impl Gate{
    pub const fn new()->Self{
        Self{used:false,active:false,started:false,mac:[0;6],end:0,calls:0}
    }
    pub fn grant(&mut self,role:u64,now:u64)->u64{
        if self.used{return DENIED;}
        let Some(end)=now.checked_add(6000)else{return DENIED;};
        self.mac=match role{1=>CLIENT_MAC,2=>SERVICE_MAC,_=>return DENIED};
        self.used=true;
        self.active=true;
        self.calls=1_000_000;
        self.end=end;
        0
    }
    pub fn close(&mut self,io:&mut impl Board)->u64{
        if !self.active{return DENIED;}
        self.active=false;
        if self.started{io.disconnect();}
        self.started=false;
        0
    }
    pub fn reconcile(&mut self,live:u8,ticks:u64,io:&mut impl Board){
        if self.active&&(live&9!=9||ticks>=self.end||self.calls==0){self.close(io);}
    }
    pub fn operate(&mut self,op:u64,value:u64,io:&mut impl Board)->u64{
        if !self.active||self.calls==0{return DENIED;}
        self.calls-=1;
        let command=if self.started{Command::parse(op,value)}
            else if op==0&&value==0{self.started=true;Some(Command::Start(self.mac))}
            else{None};
        let Some(result)=command.and_then(|c|io.wire(c))else{
            self.close(io);return DENIED;
        };
        result
    }
}
