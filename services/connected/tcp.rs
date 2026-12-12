//! Single-connection TCP for the paired link. A caller supplies exact
//! endpoints, a fresh initial sequence number, monotonic ticks and expiry.
#![forbid(unsafe_code)]
use super::wire::{self,Datagram,Endpoint,Frame,check,word,dword,put,put32};

pub const FIN:u8=1;
pub const SYN:u8=2;
pub const RST:u8=4;
pub const PSH:u8=8;
pub const ACK:u8=16;
pub const MSS:usize=1024;
pub const WINDOW:usize=8*MSS;
const MAX_PAYLOAD:usize=wire::MTU-40;
const DEFAULT_MSS:usize=536;
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub struct Segment<'a>{
    pub from:Endpoint,pub to:Endpoint,
    pub seq:u32,pub ack:u32,pub flags:u8,pub window:u16,
    pub mss:Option<u16>,pub payload:&'a[u8],
}

impl<'a> Segment<'a>{
    fn validate(self)->wire::Result<()>{
        check(self.from.valid()&&self.to.valid()&&self.from.host.ip!=self.to.host.ip)?;
        check(self.flags&!(FIN|SYN|RST|PSH|ACK)==0&&self.flags&(RST|ACK|SYN)!=0)?;
        check(self.flags&ACK!=0||self.ack==0)?;
        if self.flags&SYN!=0{
            check(self.flags&!(SYN|ACK)==0&&self.payload.is_empty())?;
            if let Some(size)=self.mss{check(size>=64)?;}
        }else{check(self.mss.is_none())?;}
        if self.flags&RST!=0{check(self.flags&!(RST|ACK)==0&&self.payload.is_empty())?;}
        check(self.payload.len()<=MAX_PAYLOAD)
    }
    pub fn parse(ip:Datagram<'a>)->wire::Result<Self>{
        let b=ip.tcp()?;
        let n=usize::from(b[12]>>4)*4;
        check(b[12]&15==0&&(20..=b.len()).contains(&n)&&word(b,18)==0)?;
        let mut mss=None;
        let mut options=&b[20..n];
        while !options.is_empty(){
            match options[0]{
                0=>{check(options.iter().all(|&b|b==0))?;break;}
                1=>{options=&options[1..];}
                id=>{
                    if options.len()<2{return Err(wire::Error::Length);}
                    let size=usize::from(options[1]);
                    check((2..=options.len()).contains(&size))?;
                    if id==2{
                        check(size==4&&mss.is_none())?;
                        mss=Some(word(options,2));
                    }
                    options=&options[size..];
                }
            }
        }
        let segment=Self{
            from:ip.from.at(word(b,0)),to:ip.to.at(word(b,2)),seq:dword(b,4),ack:dword(b,8),
            flags:b[13],window:word(b,14),mss,payload:&b[n..],
        };
        segment.validate()?;
        Ok(segment)
    }
    pub fn encode(self,id:u16,frame:&mut Frame)->wire::Result<usize>{
        self.validate()?;
        let start=if self.mss.is_some(){24}else{20};
        wire::ipv4(frame,self.from.host,self.to.host,id,wire::TCP,start+self.payload.len(),|b|{
            put(b,0,self.from.port);
            put(b,2,self.to.port);
            put32(b,4,self.seq);
            put32(b,8,self.ack);
            b[12]=(start as u8)<<2;
            b[13]=self.flags;
            put(b,14,self.window);
            if let Some(mss)=self.mss{
                put(b,20,0x0204);
                put(b,22,mss);
            }
            b[start..].copy_from_slice(self.payload);
        })
    }
    pub fn maximum(self)->usize{
        self.mss.map(usize::from).unwrap_or(DEFAULT_MSS).min(MSS)
    }
}
