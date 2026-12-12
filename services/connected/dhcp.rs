//! RFC 2131/2132. One authorized, on-link /24 pool, one client and one
//! server. No router, relay, PXE, boot filename, option overload or routes.
#![forbid(unsafe_code)]
use super::wire::{self,Host,Ip,Mac,Frame,Udp,BROADCAST,put32,dword};

const DISCOVER:u8=1;
const OFFER:u8=2;
const REQUEST:u8=3;
const ACK:u8=5;
const NAK:u8=6;
const MASK:Ip=[255,255,255,0];
const LIFETIME:u32=1800;
const CLIENT:u16=68;
const SERVER:u16=67;
const ZERO:Ip=[0;4];
const WIRE:usize=300;

#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub enum Error{Invalid,Denied,Negative,Expired,Timeout,Clock,Closed}
type Result<T>=core::result::Result<T,Error>;
fn require(ok:bool)->Result<()>{if ok{Ok(())}else{Err(Error::Invalid)}}

#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub struct Pool{pub server:Host,pub client:Host}
impl Pool{
    pub fn valid(self)->bool{
        self.server.valid()&&self.client.valid()&&self.server.mac!=self.client.mac&&
        self.server.ip!=self.client.ip&&self.server.ip[..3]==self.client.ip[..3]&&
        [self.server.ip,self.client.ip].iter().all(|ip|(1..=254).contains(&ip[3]))
    }
}

#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub struct Lease{
    pub address:Host,pub resolver:Host,pub since:u64,pub renew:u64,pub rebind:u64,pub expires:u64,
}
impl Lease{
    pub fn live(self,now:u64)->bool{self.since<=now&&now<self.expires}
}

#[derive(Default)]
struct Packet{
    kind:u8,xid:u32,chaddr:Mac,ciaddr:Ip,yiaddr:Ip,requested:Option<Ip>,server:Option<Ip>,
    mask:Option<Ip>,dns:Option<Ip>,lease:Option<u32>,renew:Option<u32>,rebind:Option<u32>,
}
impl Packet{
    fn parse(b:&[u8])->Result<Self>{
        if !(244..=576).contains(&b.len()){return Err(Error::Invalid);}
        require(b[1..4]==[1,6,0]&&b[10]&127==0&&b[11]==0&&b[20..28]==[0;8]&&b[34..236].iter().all(|&v|v==0)&&
                b[236..240]==[99,130,83,99])?;
        let mut p=Self{xid:dword(b,4),chaddr:b[28..34].try_into().unwrap(),
            ciaddr:b[12..16].try_into().unwrap(),yiaddr:b[16..20].try_into().unwrap(),
            ..Self::default()};
        require(p.xid!=0&&wire::mac(p.chaddr))?;
        let mut tail=&b[240..];
        let mut seen=[0u64;4];
        while let Some((&code,rest))=tail.split_first(){
            if code==0{tail=rest;continue;}
            if code==255{
                require(rest.iter().all(|&b|b==0)&&match p.kind{
                    DISCOVER|REQUEST=>b[0]==1,
                    OFFER|ACK|NAK=>b[0]==2,
                    _=>false,
                })?;
                return Ok(p);
            }
            let slot=&mut seen[usize::from(code/64)];
            let bit=1u64<<(code%64);
            require(*slot&bit==0)?;
            *slot|=bit;
            let (&len,rest)=rest.split_first().ok_or(Error::Invalid)?;
            let (field,next)=rest.split_at_checked(len.into()).ok_or(Error::Invalid)?;
            tail=next;
            let address=||->Result<Ip>{field.try_into().map_err(|_|Error::Invalid)};
            let seconds=||->Result<u32>{Ok(u32::from_be_bytes(address()?))};
            match code{
                1=>p.mask=Some(address()?),
                6=>p.dns=Some(address()?),
                50=>p.requested=Some(address()?),
                51=>p.lease=Some(seconds()?),
                52=>return Err(Error::Invalid),
                53 if len==1=>p.kind=field[0],
                53=>return Err(Error::Invalid),
                54=>p.server=Some(address()?),
                58=>p.renew=Some(seconds()?),
                59=>p.rebind=Some(seconds()?),
                _=>(),
            }
        }
        Err(Error::Invalid)
    }
    fn encode(pool:Pool,kind:u8,xid:u32,renewal:bool,broadcast:bool)->[u8;WIRE]{
        let mut b=[0;WIRE];
        let server=matches!(kind,OFFER|ACK|NAK);
        b[..4].copy_from_slice(&[if server{2}else{1},1,6,0]);
        put32(&mut b,4,xid);
        b[10]=if broadcast{0x80}else{0};
        if renewal&&!server{b[12..16].copy_from_slice(&pool.client.ip);}
        if server&&kind!=NAK{b[16..20].copy_from_slice(&pool.client.ip);}
        b[28..34].copy_from_slice(&pool.client.mac);
        b[236..240].copy_from_slice(&[99,130,83,99]);
        let mut pos=240;
        let mut field=|code:u8,data:&[u8]|{
            b[pos]=code;
            b[pos+1]=data.len()as u8;
            b[pos+2..pos+2+data.len()].copy_from_slice(data);
            pos+=2+data.len();
        };
        field(53,&[kind]);
        if server||kind==REQUEST&&!renewal{field(54,&pool.server.ip);}
        if server{
            if kind!=NAK{
                field(1,&MASK);
                field(6,&pool.server.ip);
                field(51,&LIFETIME.to_be_bytes());
                field(58,&(LIFETIME/2).to_be_bytes());
                field(59,&(LIFETIME*7/8).to_be_bytes());
            }
        }else{
            if kind==REQUEST&&!renewal{field(50,&pool.client.ip);}
            field(55,&[1,6,51,58,59]);
        }
        b[pos]=255;
        b
    }
    fn contracted(&self,pool:Pool,now:u64)->Result<Lease>{
        require(self.yiaddr==pool.client.ip&&self.server==Some(pool.server.ip)&&
                self.dns==Some(pool.server.ip)&&self.mask==Some(MASK))?;
        let lifetime=self.lease.ok_or(Error::Invalid)?;
        require((60..=86400).contains(&lifetime))?;
        let t1=self.renew.unwrap_or(lifetime/2);
        let t2=self.rebind.unwrap_or(lifetime*7/8);
        require(0<t1&&t1<t2&&t2<lifetime)?;
        let end=|s:u32|now.checked_add(u64::from(s)*100).ok_or(Error::Clock);
        Ok(Lease{address:pool.client,resolver:pool.server,since:now,renew:end(t1)?,rebind:end(t2)?,
                 expires:end(lifetime)?})
    }
}

#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub enum State{Selecting,Requesting,Bound,Renewing,Rebinding,Closed}
pub struct Client{
    pool:Pool,state:State,xid:u32,last:u64,due:u64,attempts:u8,lease:Option<Lease>,
}
impl Client{
    pub fn new(pool:Pool,xid:u32,now:u64)->Result<Self>{
        require(pool.valid()&&xid!=0)?;
        Ok(Self{pool,state:State::Selecting,xid,last:now,due:now,attempts:0,lease:None})
    }
    pub fn state(&self)->State{self.state}
    pub fn lease(&self,now:u64)->Option<Lease>{
        self.lease.filter(|lease|now>=self.last&&lease.live(now))
    }
    pub fn close(&mut self){self.state=State::Closed;self.lease=None;}
    fn update(&mut self,now:u64)->Result<()>{
        if self.state==State::Closed{return Err(Error::Closed);}
        if now<self.last{self.close();return Err(Error::Clock);}
        self.last=now;
        if let Some(lease)=self.lease{
            if now>=lease.expires{self.close();return Err(Error::Expired);}
            if self.state==State::Bound&&now>=lease.renew{
                self.xid=self.xid.wrapping_add(1).max(1);
                self.state=State::Renewing;
                self.due=now;
                self.attempts=0;
            }
            if self.state==State::Renewing&&now>=lease.rebind{
                self.state=State::Rebinding;
                self.due=now;
                self.attempts=0;
            }
        }
        Ok(())
    }
    pub fn emit(&mut self,now:u64,id:u16,out:&mut Frame)->Result<Option<usize>>{
        self.update(now)?;
        if self.state==State::Bound||now<self.due{return Ok(None);}
        let renewal=self.lease.is_some();
        if self.attempts>=5&&!renewal{
            self.close();return Err(Error::Timeout);
        }
        let kind=if self.state==State::Selecting{DISCOVER}else{REQUEST};
        let broadcast=self.state!=State::Renewing;
        let source=if renewal{self.pool.client}else{Host{mac:self.pool.client.mac,ip:ZERO}};
        let dest=if broadcast{BROADCAST}else{self.pool.server};
        let payload=Packet::encode(self.pool,kind,self.xid,renewal,broadcast);
        let udp=Udp{from:source.at(CLIENT),to:dest.at(SERVER),payload:&payload};
        let bytes=udp.encode(id,out).map_err(|_|Error::Invalid)?;
        self.due=now.saturating_add(100u64<<self.attempts.min(6));
        self.attempts=self.attempts.saturating_add(1);
        Ok(Some(bytes))
    }
    /// Bad or irrelevant packets have no authority over a valid lease.
    pub fn receive(&mut self,now:u64,msg:Udp<'_>)->Result<()>{
        self.update(now)?;
        if self.attempts==0||msg.from!=self.pool.server.at(SERVER)||
           ![BROADCAST,self.pool.client].contains(&msg.to.host)||msg.to.port!=CLIENT{
            return Err(Error::Denied);
        }
        let packet=Packet::parse(msg.payload)?;
        if packet.chaddr!=self.pool.client.mac||packet.xid!=self.xid||
           packet.server!=Some(self.pool.server.ip){return Err(Error::Denied);}
        match (self.state,packet.kind){
            (State::Selecting,OFFER)=>{
                packet.contracted(self.pool,now)?;
                self.state=State::Requesting;
                self.due=now;
                self.attempts=0;
            }
            (State::Requesting|State::Renewing|State::Rebinding,ACK)=>{
                self.lease=Some(packet.contracted(self.pool,now)?);
                self.state=State::Bound;
                self.attempts=0;
            }
            (State::Requesting|State::Renewing|State::Rebinding,NAK)=>{
                self.close();return Err(Error::Negative);
            }
            _=>return Err(Error::Denied),
        }
        Ok(())
    }
}

/// Controlled, authoritative lab peer. Offers never add routes or change
/// allowed identities. No dynamic allocation, forwarding or second client.
pub struct Authority{pool:Pool,offer:Option<(u32,u64)>,expires:u64,last:u64}
impl Authority{
    pub fn new(pool:Pool)->Result<Self>{
        require(pool.valid())?;
        Ok(Self{pool,offer:None,expires:0,last:0})
    }
    pub fn active(&self,now:u64)->bool{now>=self.last&&now<self.expires}
    pub fn answer(&mut self,now:u64,id:u16,packet:Udp<'_>,out:&mut Frame)->Result<usize>{
        if now<self.last{self.offer=None;self.expires=0;return Err(Error::Clock);}
        self.last=now;
        require(packet.from.port==CLIENT&&packet.to.port==SERVER&&
                packet.from.host.mac==self.pool.client.mac&&
                [BROADCAST,self.pool.server].contains(&packet.to.host))?;
        let p=Packet::parse(packet.payload)?;
        require(p.chaddr==self.pool.client.mac&&p.ciaddr==packet.from.host.ip&&p.yiaddr==ZERO)?;
        let renewal=p.ciaddr!=ZERO;
        let kind=match p.kind{
            DISCOVER if !renewal&&p.server.is_none()&&p.requested.is_none()=>{
                self.offer=Some((p.xid,now.saturating_add(4000)));
                OFFER
            }
            REQUEST if !renewal&&p.server==Some(self.pool.server.ip)&&
                self.offer.is_some_and(|(x,end)|x==p.xid&&now<end)=>{
                if p.requested==Some(self.pool.client.ip){ACK}else{NAK}
            }
            REQUEST if renewal&&p.server.is_none()&&p.requested.is_none()&&
                 p.ciaddr==self.pool.client.ip=>{
                if self.active(now){ACK}else{NAK}
            }
            _=>return Err(Error::Denied),
        };
        let broadcast=kind==NAK||packet.to.host==BROADCAST;
        let dest=if broadcast{BROADCAST}else{self.pool.client};
        let payload=Packet::encode(self.pool,kind,p.xid,renewal,broadcast);
        let answer=Udp{from:self.pool.server.at(SERVER),to:dest.at(CLIENT),payload:&payload};
        if kind==ACK{self.expires=now.checked_add(u64::from(LIFETIME)*100).ok_or(Error::Clock)?;}
        answer.encode(id,out).map_err(|_|Error::Invalid)
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    use super::super::wire::Datagram;
    const POOL:Pool=Pool{server:Host{mac:[2,0,0,0,0,1],ip:[192,0,2,1]},
                         client:Host{mac:[2,0,0,0,0,2],ip:[192,0,2,2]}};
    fn udp(bytes:&[u8])->Udp<'_>{Datagram::parse(bytes).unwrap().udp().unwrap()}
    fn exchange(a:&mut Client,b:&mut Authority,now:u64){
        let (mut req,mut res)=([0;1514],[0;1514]);
        let n=a.emit(now,1,&mut req).unwrap().unwrap();
        let m=b.answer(now+1,2,udp(&req[..n]),&mut res).unwrap();
        a.receive(now+2,udp(&res[..m])).unwrap();
    }
    #[test]
    fn four_way_and_renew_rebind_expiry(){
        let (mut a,mut b)=(Client::new(POOL,u32::MAX,0).unwrap(),Authority::new(POOL).unwrap());
        exchange(&mut a,&mut b,0);
        assert!(a.lease(2).is_none());
        assert_eq!(a.state(),State::Requesting);
        exchange(&mut a,&mut b,3);
        let l=a.lease(5).unwrap();
        assert_eq!(l.renew,90005);
        assert!(a.emit(l.renew-1,4,&mut [0;1514]).unwrap().is_none());
        exchange(&mut a,&mut b,l.renew);
        assert_eq!(a.xid,1);
        let current=a.lease(l.renew+2).unwrap();
        assert!(current.expires>l.expires);
        exchange(&mut a,&mut b,current.rebind);
        let last=a.lease(current.rebind+2).unwrap();
        assert!(a.lease(last.expires).is_none());
        assert_eq!(a.emit(last.expires,1,&mut [0;1514]),Err(Error::Expired));
        assert_eq!(a.state(),State::Closed);
    }
    #[test]
    fn spoofed_or_stale_response_and_nak(){
        let (mut a,mut b)=(Client::new(POOL,5,0).unwrap(),Authority::new(POOL).unwrap());
        exchange(&mut a,&mut b,0);
        let mut frame=[0;1514];
        a.emit(3,3,&mut frame).unwrap();
        for (i,pos) in [7,20,28,246,259].into_iter().enumerate(){
            let mut payload=Packet::encode(POOL,ACK,5,false,true);
            payload[pos]^=1;
            let response=Udp{from:POOL.server.at(SERVER),to:BROADCAST.at(CLIENT),payload:&payload};
            assert!(a.receive(5,response).is_err(),"case {i}");
            assert!(a.lease(5).is_none());
        }
        let payload=Packet::encode(POOL,NAK,5,false,true);
        let response=Udp{from:POOL.server.at(SERVER),to:BROADCAST.at(CLIENT),payload:&payload};
        assert_eq!(a.receive(6,response),Err(Error::Negative));
        assert_eq!(a.emit(7,7,&mut frame),Err(Error::Closed));
    }
    #[test]
    fn no_implicit_recovery_on_loss_or_clock_rewind(){
        let mut a=Client::new(POOL,5,0).unwrap();
        let mut f=[0;1514];
        for now in [0,100,300,700,1500]{a.emit(now,1,&mut f).unwrap().unwrap();}
        assert_eq!(a.emit(3100,1,&mut f),Err(Error::Timeout));
        let mut b=Client::new(POOL,5,9).unwrap();
        assert_eq!(b.emit(8,1,&mut f),Err(Error::Clock));
        assert_eq!(b.emit(10,1,&mut f),Err(Error::Closed));
    }
    #[test]
    fn reject_duplicate_lengths_wrong_opcode_and_unterminated_options(){
        let ack=Packet::encode(POOL,ACK,5,false,true);
        for size in 0..244{assert!(Packet::parse(&ack[..size]).is_err());}
        for (at,value) in [(0,1),(240,52),(241,0),(241,255),(243,53),(243,52)]{
            let mut b=ack;
            b[at]=value;
            assert!(Packet::parse(&b).is_err());
        }
        let mut b=ack;
        b[299]=0xff;
        assert!(Packet::parse(&b).is_err());
    }
}
