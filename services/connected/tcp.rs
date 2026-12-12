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

// Tick rate is 100 Hz in this lab. Use the RFC 6298 initial and minimum RTO.
// The local virtual wire has a bounded lifetime and no route outside its pair.
const RTO:u64=100;
const MAX_RTO:u64=6400;
const TIME_WAIT:u64=200;
const RETRIES:u8=5;
const MAX_STREAM:usize=16*1024*1024;

#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub enum Phase{Listen,SynSent,SynReceived,Established,Closing,TimeWait,Closed,Failed}
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub enum Error{Address,Protocol,Timing,Timeout,Cancelled,Reset,State,Full,Limit}
type Result<T>=core::result::Result<T,Error>;
#[derive(Clone,Copy,Debug,Default,Eq,PartialEq)]
pub struct Counters{
    pub sent:u32,pub retries:u32,pub received:u32,pub out_of_order:u32,
    pub duplicates:u32,pub acknowledged:u32,pub delivered:u32,
}

fn delta(a:u32,b:u32)->i32{a.wrapping_sub(b)as i32}
fn advance(a:u32,n:usize)->u32{a.wrapping_add(n as u32)}
fn index(at:usize)->usize{at&(WINDOW-1)}

struct Sender{
    ring:[u8;WINDOW],
    head:usize,used:usize,flight:usize,
    // snd.una. The SYN and FIN each use a separate sequence space unit.
    base:u32,window:usize,last_seq:u32,last_ack:u32,
    closing:bool,fin_sent:bool,finished:bool,
    mss:usize,cwnd:usize,threshold:usize,
}
impl Sender{
    fn new(base:u32)->Self{
        Self{ring:[0;WINDOW],head:0,used:0,flight:0,base,window:0,last_seq:0,last_ack:0,
             closing:false,fin_sent:false,finished:false,mss:DEFAULT_MSS,
             cwnd:DEFAULT_MSS*2,threshold:WINDOW}
    }
    fn synchronize(&mut self,segment:Segment<'_>){
        self.base=self.base.wrapping_add(1);
        self.window=usize::from(segment.window).min(WINDOW);
        self.last_seq=segment.seq;
        self.last_ack=self.base;
        self.mss=segment.maximum();
        self.cwnd=(self.mss*3).min(WINDOW);
    }
    fn set_window(&mut self,s:Segment<'_>){
        if delta(s.seq,self.last_seq)>0||s.seq==self.last_seq&&delta(s.ack,self.last_ack)>=0{
            self.last_seq=s.seq;
            self.last_ack=s.ack;
            self.window=usize::from(s.window).min(WINDOW);
        }
    }
    fn add(&mut self,data:&[u8])->Result<()>{
        if self.closing{return Err(Error::State);}
        if data.len()>WINDOW-self.used{return Err(Error::Full);}
        let start=index(self.head+self.used);
        let first=data.len().min(WINDOW-start);
        self.ring[start..start+first].copy_from_slice(&data[..first]);
        self.ring[..data.len()-first].copy_from_slice(&data[first..]);
        self.used+=data.len();
        Ok(())
    }
    fn outstanding(&self)->usize{self.flight+usize::from(self.fin_sent&&!self.finished)}
    fn next(&self)->u32{advance(self.base,self.outstanding())}
    fn acknowledge(&mut self,count:usize){
        self.base=advance(self.base,count);
        if self.fin_sent{self.finished=true;return;}
        self.head=index(self.head+count);
        self.used-=count;
        self.flight-=count;
        let increase=if self.cwnd<self.threshold{count.min(self.mss)}
                     else{(self.mss*self.mss/self.cwnd).max(1).min(count)};
        self.cwnd=(self.cwnd+increase).min(WINDOW);
    }
    /// Use a short segment at a ring seam instead of copying into a bounce
    /// buffer. Never transmit bytes outside the queued and windowed range.
    fn payload(&self,offset:usize,length:usize)->&[u8]{
        let at=index(self.head+offset);
        &self.ring[at..at+length.min(WINDOW-at)]
    }
    fn loss(&mut self){
        self.threshold=(self.flight/2).max(2*self.mss);
        self.cwnd=self.mss;
    }
}

struct Receiver{
    ring:[u8;WINDOW],
    present:[u64;WINDOW/64],
    head:usize,ready:usize,queued:usize,
    next:u32,finish:Option<u32>,finished:bool,
}
impl Receiver{
    fn new()->Self{
        Self{ring:[0;WINDOW],present:[0;WINDOW/64],head:0,ready:0,queued:0,next:0,
            finish:None,finished:false}
    }
    fn space(&self)->usize{if self.finished{0}else{WINDOW-self.ready}}
    fn acceptable(&self,seq:u32,n:usize)->bool{
        let start=delta(seq,self.next);
        let space=self.space()as i32;
        if n==0{
            return start==0||start>0&&start<space;
        }
        let end=i64::from(start)+n as i64;
        space>0&&start<space&&end>0
    }
    fn insert(&mut self,s:Segment<'_>,stats:&mut Counters)->Result<()>{
        if s.payload.is_empty()&&s.flags&FIN==0{return Ok(());}
        let offset=i64::from(delta(s.seq,self.next));
        let space=self.space()as i64;
        if offset>0{stats.out_of_order=stats.out_of_order.saturating_add(1);}
        if offset<0{stats.duplicates=stats.duplicates.saturating_add(1);}
        let end=offset+s.payload.len()as i64;
        if let Some(fin)=self.finish{
            if end>i64::from(delta(fin,self.next)){return Err(Error::Protocol);}
        }
        if s.flags&FIN!=0&&end>=0&&end<space{
            let fin=advance(s.seq,s.payload.len());
            if self.finish.is_some_and(|v|v!=fin){return Err(Error::Protocol);}
            self.finish=Some(fin);
        }
        for (i,&byte) in s.payload.iter().enumerate(){
            let at=offset+i as i64;
            if at<0{continue;}
            if at>=space{break;}
            let dst=index(self.head+self.ready+at as usize);
            let bit=1u64<<(dst&63);
            let flags=&mut self.present[dst/64];
            if *flags&bit!=0{
                if self.ring[dst]!=byte{return Err(Error::Protocol);}
                continue;
            }
            self.ring[dst]=byte;
            *flags|=bit;
            self.queued+=1;
        }
        while self.ready<WINDOW{
            if self.finish==Some(self.next){
                if self.queued!=0{return Err(Error::Protocol);}
                self.next=self.next.wrapping_add(1);
                self.finished=true;
                break;
            }
            let at=index(self.head+self.ready);
            let bit=1u64<<(at&63);
            let flags=&mut self.present[at/64];
            if *flags&bit==0{break;}
            *flags&=!bit;
            self.queued-=1;
            self.ready+=1;
            self.next=self.next.wrapping_add(1);
        }
        Ok(())
    }
    fn take(&mut self,buf:&mut[u8])->usize{
        let n=buf.len().min(self.ready);
        let first=n.min(WINDOW-self.head);
        buf[..first].copy_from_slice(&self.ring[self.head..self.head+first]);
        buf[first..n].copy_from_slice(&self.ring[..n-first]);
        self.head=index(self.head+n);
        self.ready-=n;
        n
    }
}

struct Timer{
    due:Option<u64>,rto:u64,retries:u8,probe:Option<(u64,u32)>,mean:u64,deviation:u64,
}
impl Timer{
    fn new()->Self{Self{due:None,rto:RTO,retries:0,probe:None,mean:0,deviation:0}}
    fn start(&mut self,now:u64,seq:u32){
        if self.due.is_none(){
            self.due=Some(now.saturating_add(self.rto));
            self.probe=Some((now,seq));
        }
    }
    fn expired(&self,now:u64)->bool{self.due.is_some_and(|end|now>=end)}
    fn backoff(&mut self,now:u64)->Result<()>{
        if self.retries>=RETRIES{return Err(Error::Timeout);}
        self.retries+=1;
        self.rto=(self.rto*2).min(MAX_RTO);
        self.due=Some(now.saturating_add(self.rto));
        self.probe=None;
        Ok(())
    }
    fn progress(&mut self,now:u64,ack:u32,pending:bool){
        if let Some((at,end))=self.probe{
            if delta(ack,end)>=0{
                // No sample after retransmission. Timings are bounded in
                // ticks by the explicit per-connection deadline.
                let rtt=(now-at).clamp(1,MAX_RTO);
                if self.mean==0{self.mean=rtt;self.deviation=rtt/2;}
                else{
                    self.deviation=(3*self.deviation+self.mean.abs_diff(rtt))/4;
                    self.mean=(7*self.mean+rtt)/8;
                }
                self.rto=(self.mean+(4*self.deviation).max(1)).clamp(RTO,MAX_RTO);
                self.probe=None;
            }
        }
        self.retries=0;
        self.due=pending.then(||now.saturating_add(self.rto));
    }
}

pub struct Connection{
    local:Endpoint,peer:Endpoint,phase:Phase,failure:Option<Error>,
    tx:Sender,rx:Receiver,timer:Timer,ack_due:bool,syn_sent:bool,
    last:u64,expiry:u64,quiet:u64,probe_due:Option<u64>,counters:Counters,
}
impl Drop for Connection{
    fn drop(&mut self){self.discard();}
}
impl Connection{
    fn new(local:Endpoint,peer:Endpoint,isn:u32,now:u64,expiry:u64,phase:Phase)->Result<Self>{
        if !local.valid()||!peer.valid()||local.host.ip==peer.host.ip||local.host.mac==peer.host.mac{
            return Err(Error::Address);
        }
        if now>=expiry{return Err(Error::Timing);}
        Ok(Self{local,peer,phase,failure:None,tx:Sender::new(isn),rx:Receiver::new(),timer:Timer::new(),
            ack_due:false,syn_sent:false,last:now,expiry,quiet:0,probe_due:None,counters:Counters::default()})
    }
    pub fn client(local:Endpoint,peer:Endpoint,isn:u32,now:u64,expiry:u64)->Result<Self>{
        Self::new(local,peer,isn,now,expiry,Phase::SynSent)
    }
    pub fn listener(local:Endpoint,peer:Endpoint,isn:u32,now:u64,expiry:u64)->Result<Self>{
        Self::new(local,peer,isn,now,expiry,Phase::Listen)
    }
    pub fn phase(&self)->Phase{self.phase}
    pub fn connected(&self)->bool{matches!(self.phase,Phase::Established|Phase::Closing)}
    pub fn eof(&self)->bool{self.rx.finished&&self.rx.ready==0}
    pub(super) fn idle_input(&self)->bool{
        self.rx.ready==0 && self.rx.queued==0 && self.rx.finish.is_none() && !self.rx.finished
    }
    pub fn buffered(&self)->usize{self.rx.ready}
    pub fn writable(&self)->usize{if self.connected()&&!self.tx.closing{WINDOW-self.tx.used}else{0}}
    pub fn drained(&self)->bool{self.phase==Phase::Closed&&!self.ack_due}
    pub fn unsent_or_unacknowledged(&self)->usize{self.tx.used}
    pub fn counters(&self)->Counters{self.counters}
    fn discard(&mut self){
        super::keys::clear(&mut self.tx.ring);
        super::keys::clear(&mut self.rx.ring);
        self.tx.used=0;
        self.tx.flight=0;
        self.rx.ready=0;self.rx.queued=0;
        self.rx.present.fill(0);
        self.ack_due=false;
    }
    fn terminate(&mut self,reason:Error)->Error{
        self.discard();
        self.phase=Phase::Failed;
        self.failure=Some(reason);
        reason
    }
    pub fn cancel(&mut self){self.terminate(Error::Cancelled);}
    fn tick(&mut self,now:u64)->Result<()>{
        if let Some(reason)=self.failure{return Err(reason);}
        if now<self.last{return Err(self.terminate(Error::Timing));}
        if now>=self.expiry{return Err(self.terminate(Error::Timeout));}
        self.last=now;
        if self.phase==Phase::TimeWait&&now>=self.quiet{
            self.phase=Phase::Closed;
            self.ack_due=false;
        }
        Ok(())
    }
    /// Queue the entire slice or nothing. A Full response is recoverable.
    pub fn write(&mut self,now:u64,data:&[u8])->Result<()>{
        self.tick(now)?;
        if !self.connected(){return Err(Error::State);}
        if data.len()>MAX_STREAM-self.counters.acknowledged as usize-self.tx.used{return Err(Error::Limit);}
        self.tx.add(data)
    }
    pub fn read(&mut self,now:u64,dest:&mut[u8])->Result<usize>{
        self.tick(now)?;
        let old=self.rx.space();
        let n=self.rx.take(dest);
        if n>0&&(old==0||self.rx.space()-old>=self.tx.mss){self.ack_due=true;}
        self.counters.delivered+=n as u32;
        Ok(n)
    }
    pub fn close_write(&mut self,now:u64)->Result<()>{
        self.tick(now)?;
        if !self.connected(){return Err(Error::State);}
        self.tx.closing=true;
        self.phase=Phase::Closing;
        Ok(())
    }
    fn synchronize(&mut self,s:Segment<'_>){
        self.rx.next=s.seq.wrapping_add(1);
        self.tx.window=usize::from(s.window).min(WINDOW);
        self.tx.mss=s.maximum();
        self.tx.last_seq=s.seq;
    }
    /// A valid but irrelevant frame never mutates transport sequence space.
    /// Use the verified segment parser on every wire input.
    pub fn receive(&mut self,now:u64,s:Segment<'_>)->Result<()>{
        self.tick(now)?;
        if s.from!=self.peer||s.to!=self.local{return Err(Error::Address);}
        if s.validate().is_err(){return Err(Error::Protocol);}
        self.counters.received=self.counters.received.saturating_add(1);
        match self.phase{
            Phase::Listen=>{
                if s.flags==SYN{
                    self.synchronize(s);
                    self.phase=Phase::SynReceived;
                }
                return Ok(());
            }
            Phase::SynSent=>{
                if !self.syn_sent||s.ack!=self.tx.base.wrapping_add(1){return Ok(());}
                if s.flags==RST|ACK{return Err(self.terminate(Error::Reset));}
                if s.flags==SYN|ACK{
                    self.synchronize(s);
                    self.tx.synchronize(s);
                    self.timer.progress(now,s.ack,false);
                    self.phase=Phase::Established;
                    self.ack_due=true;
                }
                return Ok(());
            }
            Phase::SynReceived=>{
                if !self.syn_sent||s.seq!=self.rx.next{return Ok(());}
                if s.flags&RST!=0{return Err(self.terminate(Error::Reset));}
                if s.ack!=self.tx.base.wrapping_add(1)||s.flags&ACK==0||s.flags&SYN!=0{return Ok(());}
                self.tx.base=s.ack;
                self.tx.last_ack=s.ack;
                self.tx.cwnd=(self.tx.mss*3).min(WINDOW);
                self.timer.progress(now,s.ack,false);
                self.phase=Phase::Established;
            }
            Phase::TimeWait=>{
                if s.flags&FIN!=0&&advance(s.seq,s.payload.len()+1)==self.rx.next{
                    self.quiet=now.saturating_add(TIME_WAIT);
                    self.ack_due=true;
                }
                return Ok(());
            }
            Phase::Closed|Phase::Failed=>return Ok(()),
            _=>(),
        }
        if s.flags&RST!=0{
            if s.seq==self.rx.next{return Err(self.terminate(Error::Reset));}
            if self.rx.acceptable(s.seq,0){self.ack_due=true;}
            return Ok(());
        }
        let length=s.payload.len()+usize::from(s.flags&FIN!=0);
        if s.flags&SYN!=0||!self.rx.acceptable(s.seq,length){
            self.ack_due=true;
            self.counters.duplicates=self.counters.duplicates.saturating_add(1);
            return Ok(());
        }
        let acked=delta(s.ack,self.tx.base);
        if s.flags&ACK==0||acked>self.tx.outstanding()as i32{
            self.ack_due=true;return Ok(());
        }
        if acked>=0{
            self.tx.set_window(s);
            if self.tx.window>0{self.probe_due=None;}
            if acked>0{
                let n=acked as usize;
                if !self.tx.fin_sent{self.counters.acknowledged+=n as u32;}
                self.tx.acknowledge(n);
                self.timer.progress(now,s.ack,self.tx.outstanding()!=0);
            }
        }
        if length>0{
            if let Err(e)=self.rx.insert(s,&mut self.counters){return Err(self.terminate(e));}
            if self.counters.delivered as usize+self.rx.ready>MAX_STREAM{
                return Err(self.terminate(Error::Limit));
            }
            self.ack_due=true;
        }
        if self.rx.finished{
            self.phase=if self.tx.finished{Phase::TimeWait}else{Phase::Closing};
            self.quiet=now.saturating_add(TIME_WAIT);
        }
        Ok(())
    }
    /// Emit one frame at most. Hardware rejection terminates the caller's
    /// grant. The caller cannot treat this as a fresh application request.
    pub fn emit(&mut self,now:u64,id:u16,out:&mut Frame)->Result<Option<usize>>{
        self.tick(now)?;
        if matches!(self.phase,Phase::Listen|Phase::Closed){return Ok(None);}
        let opening=matches!(self.phase,Phase::SynSent|Phase::SynReceived);
        let retry=self.timer.expired(now);
        if retry{
            if let Err(e)=self.timer.backoff(now){return Err(self.terminate(e));}
            self.counters.retries=self.counters.retries.saturating_add(1);
            self.tx.loss();
        }
        let mut seq=self.tx.next();
        let mut flags=ACK;
        let mut mss=None;
        let mut offset=0;
        let mut len=0;
        if opening{
            if self.syn_sent&&!retry{return Ok(None);}
            flags=if self.phase==Phase::SynSent{SYN}else{SYN|ACK};
            mss=Some(MSS as u16);
            self.syn_sent=true;
            self.timer.start(now,self.tx.base.wrapping_add(1));
        }else if retry{
            seq=self.tx.base;
            if self.tx.fin_sent{flags|=FIN;}
            else{
                len=self.tx.payload(0,self.tx.flight.min(self.tx.mss)).len();
                flags|=PSH;
            }
        }else{
            let available=self.tx.window.min(self.tx.cwnd).saturating_sub(self.tx.flight);
            let want=(self.tx.used-self.tx.flight).min(available).min(self.tx.mss);
            if want>0{
                offset=self.tx.flight;
                len=self.tx.payload(offset,want).len();
                self.tx.flight+=len;
                flags|=PSH;
                self.timer.start(now,self.tx.next());
            }else if self.tx.closing&&self.tx.used==0&&!self.tx.fin_sent&&self.tx.window>0{
                flags|=FIN;
                self.tx.fin_sent=true;
                self.timer.start(now,self.tx.next());
            }else if !self.ack_due{
                if self.tx.window!=0||self.tx.outstanding()!=0||
                   self.tx.used==0&&(!self.tx.closing||self.tx.fin_sent){return Ok(None);}
                let due=self.probe_due.get_or_insert(now.saturating_add(RTO));
                if now<*due{return Ok(None);}
                *due=now.saturating_add(RTO);
                // Old sequence with no data elicits a current window ACK.
                seq=seq.wrapping_sub(1);
            }
        }
        self.ack_due=false;
        let s=Segment{from:self.local,to:self.peer,seq,ack:if flags&ACK==0{0}else{self.rx.next},
            flags,window:self.rx.space()as u16,mss,payload:self.tx.payload(offset,len)};
        let bytes=s.encode(id,out).map_err(|_|Error::Protocol)?;
        self.counters.sent=self.counters.sent.saturating_add(1);
        Ok(Some(bytes))
    }
}

#[cfg(test)]
#[path="../../tests/connected/stream.rs"]
mod tests;
