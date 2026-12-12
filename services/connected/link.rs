//! Grant-bound Ethernet service for one isolated point-to-point exchange.
//! The application only sees an authenticated ordered byte stream. The
//! private driver adapter supplies bounded frames, clock and completion.
#![forbid(unsafe_code)]
use super::{broker::{Broker,Transfer},dhcp::{self,Pool},dns::{self,Kind,Zone},
    keys::{self,Hash},mobile,stream::{self,Stream},tcp::{self,Connection,Segment},
    tls::Pair,wire::{self,Arp,BROADCAST,Datagram,Echo,Endpoint,Frame,Host,Udp}};

#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub enum Role{Client,Service}
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub enum Stage{Address,Neighbour,Echo,Service,Name,Connecting,Handshake,Online,Closing,Drained,Failed}
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub enum Error{
    Policy(mobile::Error),Expired,Invalid,Budget,Cancelled,Device,Discovery,
    Transport(tcp::Error),Secure(stream::Error),Authentication,Timeout,Closed,Uncertain,
}
type Result<T>=core::result::Result<T,Error>;
impl From<wire::Error> for Error{fn from(_:wire::Error)->Self{Self::Invalid}}
impl From<dns::Error> for Error{fn from(_:dns::Error)->Self{Self::Discovery}}
impl From<tcp::Error> for Error{fn from(e:tcp::Error)->Self{Self::Transport(e)}}
impl From<stream::Error> for Error{fn from(e:stream::Error)->Self{Self::Secure(e)}}

#[derive(Clone,Copy)]
pub struct Profile{
    pool:Pool,zone:Zone,client_port:u16,
}
impl Profile{
    pub fn new(pool:Pool,zone:Zone,client_port:u16)->Result<Self>{
        if !pool.valid()||zone.address!=pool.server.ip||zone.port<1024||client_port<49152{
            return Err(Error::Invalid);
        }
        Ok(Self{pool,zone,client_port})
    }
    pub fn endpoints(self,role:Role)->(Endpoint,Endpoint){
        let client=self.pool.client.at(self.client_port);
        let service=self.pool.server.at(self.zone.port);
        if role==Role::Service{(service,client)}else{(client,service)}
    }
}

#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub struct Allowance{pub frames:u32,pub bytes:u32}
impl Allowance{
    pub const LAB:Self=Self{frames:2048,bytes:2*1024*1024};
    fn valid(self)->bool{self.frames>0&&self.frames<=Self::LAB.frames&&(60..=Self::LAB.bytes).contains(&self.bytes)}
    fn charge(&mut self,n:usize)->Result<()>{
        if self.frames==0||n>self.bytes as usize{return Err(Error::Budget);}
        self.frames-=1;
        self.bytes-=n as u32;
        Ok(())
    }
}
#[derive(Clone,Copy,Debug,Default,Eq,PartialEq)]
pub struct Stats{
    pub tx:u32,pub rx:u32,pub dropped:u32,pub tx_bytes:u32,pub rx_bytes:u32,
    pub lease:bool,pub neighbour:bool,pub echo:bool,pub srv:bool,pub address:bool,
    pub records:u32,pub tcp:tcp::Counters,
}

/// Wire grants are issued and validated by the broker. The service is the
/// only owner of the queued bytes, TLS state and device interface.
pub struct Link{
    profile:Profile,role:Role,reserved:bool,permit:Transfer,local:Endpoint,peer:Endpoint,
    tx:Allowance,rx:Allowance,stats:Stats,
    deadline:u64,stage:Stage,fail:Option<Error>,
    client:dhcp::Client,authority:dhcp::Authority,expires:u64,dns_expiry:u64,
    due:u64,tries:u8,echo:[u8;12],query:u16,dns_port:u16,
    id:u16,reply:Frame,queued:usize,
    tcp:Connection,stream:Option<Stream>,
}

impl Link{
    /// Secret inputs come from separate pairing and per-endpoint entropy
    /// sources. Never accept user data as the endpoint seed.
    pub fn new(broker:&mut Broker,mut permit:Transfer,profile:Profile,role:Role,now:u64,
               mut psk:Hash,mut seed:Hash,tx:Allowance,rx:Allowance)->Result<Self>{
        let (local,peer)=profile.endpoints(role);
        permit.validate(broker,now).map_err(Error::Policy)?;
        if peer!=permit.endpoint()||permit.deadline()<=now||!tx.valid()||!rx.valid()||
            keys::equal(&psk,&seed)||keys::equal(&seed,&[0;32]){
            keys::clear(&mut psk);keys::clear(&mut seed);
            return Err(Error::Invalid);
        }
        let deadline=now.saturating_add(6000).min(permit.deadline());
        let random=keys::hmac(&seed,&[b"RAR wire parameters v0",&local.host.mac]);
        let secret=keys::hmac(&seed,&[b"RAR TLS entropy v0",&local.host.mac]);
        keys::clear(&mut seed);
        let pair=Pair::new(permit.service(),psk).map_err(|_|Error::Authentication);
        keys::clear(&mut psk);
        let stream=Stream::new(role==Role::Service,pair?,secret)?;
        let xid=wire::dword(&random,0).max(1);
        let isn=wire::dword(&random,4);
        let tcp=match role{
            Role::Client=>Connection::client(local,peer,isn,now,deadline)?,
            Role::Service=>Connection::listener(local,peer,isn,now,deadline)?,
        };
        let client=dhcp::Client::new(profile.pool,xid,now).map_err(|_|Error::Invalid)?;
        let authority=dhcp::Authority::new(profile.pool).map_err(|_|Error::Invalid)?;
        let mut dns_port=49152|(wire::word(&random,8)&0x3fff);
        if dns_port==profile.client_port{dns_port^=1;}
        Ok(Self{profile,role,reserved:false,permit,local,peer,tx,rx,deadline,stats:Stats::default(),
            stage:Stage::Address,fail:None,client,authority,expires:deadline,dns_expiry:deadline,
            due:now,tries:0,echo:random[10..22].try_into().unwrap(),query:wire::word(&random,22),
            dns_port,id:wire::word(&random,24),reply:[0;wire::MAX_FRAME],queued:0,tcp,stream:Some(stream)})
    }
    pub(super) fn permits_offer(&self,role:Role)->bool{self.role==role && !self.reserved && self.fail.is_none()}
    pub(super) fn operation(&self)->Hash{self.permit.operation()}
    pub(super) fn request(&mut self,broker:&mut Broker,now:u64,actor:super::broker::Actor,
                          ticket:mobile::Ticket,service:mobile::Service)->Result<[u8;super::identity::REQUEST]>{
        if self.reserved||self.role!=Role::Client||self.permit.owner()!=actor||self.permit.service()!=service{
            return Err(Error::Policy(mobile::Error::Denied));
        }
        self.authorize(broker,now)?;
        let challenge=broker.request(now,actor,ticket,service).map_err(Error::Policy)?;
        self.permit.bind(ticket,keys::digest(&[&challenge]));
        self.reserved=true;
        Ok(challenge)
    }
    pub(super) fn reserve(&mut self,broker:&mut Broker,now:u64,service:mobile::Service)->Result<Hash>{
        if self.reserved||self.role!=Role::Service||self.permit.service()!=service{
            return Err(Error::Policy(mobile::Error::Denied));
        }
        self.authorize(broker,now)?;
        self.reserved=true;
        Ok(self.operation())
    }
    pub(super) fn serves(&self,service:mobile::Service)->bool{
        self.role==Role::Service&&self.reserved&&self.permit.service()==service
    }
    pub fn stage(&self)->Stage{if self.fail.is_some(){Stage::Failed}else{self.stage}}
    pub fn counters(&self)->Stats{
        Stats{tcp:self.tcp.counters(),records:self.stream.as_ref().map_or(self.stats.records,Stream::records),..self.stats}
    }
    pub fn authenticated(&self)->bool{self.stream.as_ref().is_some_and(Stream::authenticated)}
    // At a review boundary even a partial TLS record, queued out-of-order
    // bytes or a pending FIN must prevent a positive decision.
    pub(super) fn ready_for_decision(&self)->bool{
        self.stage()==Stage::Online && self.tcp.idle_input() &&
            self.stream.as_ref().is_some_and(Stream::idle_input)
    }
    pub fn remote_closed(&self)->bool{self.stream.as_ref().is_some_and(Stream::received_close)}
    pub fn deadline(&self)->u64{self.deadline}
    fn stop(&mut self,e:Error)->Error{
        if let Some(first)=self.fail{return first;}
        self.stats=self.counters();
        self.fail=Some(e);
        self.queued=0;
        self.reply.fill(0);
        self.stream=None;
        self.tcp.cancel();
        self.permit.cancel();
        self.client.close();
        e
    }
    pub fn cancel(&mut self){self.stop(Error::Cancelled);}
    pub fn device_failed(&mut self){self.stop(Error::Device);}
    fn authorize(&mut self,broker:&mut Broker,now:u64)->Result<()>{
        if let Some(f)=self.fail{return Err(f);}
        if now>=self.deadline{return Err(self.stop(Error::Timeout));}
        if now>=self.expires{return Err(self.stop(Error::Expired));}
        if let Err(e)=self.permit.validate(broker,now){return Err(self.stop(Error::Policy(e)));}
        Ok(())
    }
    fn stream(&mut self)->Result<&mut Stream>{self.stream.as_mut().ok_or(Error::Closed)}
    fn progress(&mut self,now:u64)->Result<()>{
        if matches!(self.stage,Stage::Connecting|Stage::Handshake|Stage::Online|Stage::Closing){
            let tls=self.stream.as_mut().ok_or(Error::Closed)?;
            tls.poll(now,&mut self.tcp)?;
            if self.tcp.drained()&&tls.finished(){self.stage=Stage::Drained;}
            else if tls.finished()||tls.received_close(){self.stage=Stage::Closing;}
            else if tls.authenticated(){self.stage=Stage::Online;}
            else if self.tcp.connected(){self.stage=Stage::Handshake;}
        }
        Ok(())
    }
    fn next(&mut self,stage:Stage,now:u64){self.stage=stage;self.due=now;self.tries=0;}
    fn sequence(&mut self)->u16{self.id=self.id.wrapping_add(1);self.id}
    fn send_query(&self,id:u16,kind:Kind,out:&mut Frame)->Result<usize>{
        let mut buf=[0;dns::MAX];
        let query=self.profile.zone.query(kind,self.query.wrapping_add(u16::from(kind==Kind::Address)));
        let n=query.encode(&mut buf);
        Ok(Udp{from:self.local.host.at(self.dns_port),to:self.peer.host.at(53),payload:&buf[..n]}.encode(id,out)?)
    }
    fn poll(&mut self,now:u64,out:&mut Frame)->Result<Option<usize>>{
        self.progress(now)?;
        if self.queued!=0{
            let size=self.queued;
            out[..size].copy_from_slice(&self.reply[..size]);
            self.queued=0;
            return Ok(Some(size));
        }
        let id=self.sequence();
        if self.role==Role::Client&&self.stage==Stage::Address{
            return self.client.emit(now,id,out).map_err(|_|Error::Discovery);
        }
        if self.role==Role::Client&&matches!(self.stage,Stage::Neighbour|Stage::Echo|Stage::Name|Stage::Service){
            if now<self.due{return Ok(None);}
            if self.tries>=5{return Err(Error::Timeout);}
            self.due=now.saturating_add(50u64<<self.tries);
            self.tries+=1;
            let source=self.local.host;
            let dest=self.peer.host;
            let size=match self.stage{
                Stage::Neighbour=>Arp{reply:false,sender:source,target:Host{mac:[0;6],ip:dest.ip}}.encode(out)?,
                Stage::Echo=>Echo{reply:false,id:self.query,sequence:1,data:&self.echo}.encode(source,dest,id,out)?,
                Stage::Service=>self.send_query(id,Kind::Service,out)?,
                Stage::Name=>self.send_query(id,Kind::Address,out)?,
                _=>return Err(Error::Discovery),
            };
            return Ok(Some(size));
        }
        if self.stage==Stage::Address||self.stage==Stage::Drained{return Ok(None);}
        if self.stage==Stage::Connecting&&now>=self.dns_expiry{return Err(Error::Expired);}
        let result=self.tcp.emit(now,id,out)?;
        if self.tcp.drained()&&self.stream()?.finished(){self.stage=Stage::Drained;}
        Ok(result)
    }
    pub fn emit(&mut self,broker:&mut Broker,now:u64,out:&mut Frame)->Result<Option<usize>>{
        self.authorize(broker,now)?;
        let result=match self.poll(now,out){Ok(len)=>len,Err(e)=>return Err(self.stop(e))};
        if let Some(n)=result{
            if let Err(e)=self.tx.charge(n){out[..n].fill(0);return Err(self.stop(e));}
            self.stats.tx+=1;
            self.stats.tx_bytes+=n as u32;
        }
        Ok(result)
    }
    fn arp(&mut self,now:u64,bytes:&[u8])->Result<bool>{
        let Ok(arp)=Arp::parse(bytes)else{return Ok(false);};
        if arp.sender!=self.peer.host||arp.target.ip!=self.local.host.ip{return Ok(false);}
        if self.role==Role::Service&&!arp.reply&&self.authority.active(now)&&self.queued==0{
            self.queued=Arp{reply:true,sender:self.local.host,target:arp.sender}.encode(&mut self.reply)?;
            self.stats.neighbour=true;
            return Ok(true);
        }
        if self.role==Role::Client&&self.stage==Stage::Neighbour&&self.tries>0&&arp.reply&&arp.target==self.local.host{
            self.stats.neighbour=true;
            self.next(Stage::Echo,now);
            return Ok(true);
        }
        Ok(false)
    }
    fn datagram(&mut self,now:u64,udp:Udp<'_>)->Result<bool>{
        if self.role==Role::Service{
            if self.queued!=0{return Ok(false);}
            let id=self.sequence();
            if udp.from.port==68&&udp.to.port==67{
                let Ok(n)=self.authority.answer(now,id,udp,&mut self.reply)else{return Ok(false);};
                self.queued=n;
                if self.authority.active(now){
                    self.stats.lease=true;
                    if self.stage==Stage::Address{self.next(Stage::Connecting,now);}
                }
                return Ok(true);
            }
            if self.authority.active(now)&&udp.from.host==self.peer.host&&udp.to==self.local.host.at(53)&&
               udp.from.port>=49152{
                let Ok(query)=dns::Query::parse(udp.payload)else{return Ok(false);};
                let mut payload=[0;dns::MAX];
                let Ok(n)=self.profile.zone.respond(udp.payload,&mut payload)else{return Ok(false);};
                if query==self.profile.zone.query(query.kind,query.id){
                    if query.kind==Kind::Service{self.stats.srv=true;}else{self.stats.address=true;}
                }
                self.queued=Udp{from:udp.to,to:udp.from,payload:&payload[..n]}.encode(id,&mut self.reply)?;
                return Ok(true);
            }
        }else if self.stage==Stage::Address{
            match self.client.receive(now,udp){
                Ok(())=>{
                    if let Some(lease)=self.client.lease(now){
                        self.expires=lease.expires;
                        self.stats.lease=true;
                        self.next(Stage::Neighbour,now);
                    }
                    return Ok(true);
                }
                Err(dhcp::Error::Negative|dhcp::Error::Expired|dhcp::Error::Clock)=>return Err(Error::Discovery),
                _=>(),
            }
        }else if matches!(self.stage,Stage::Service|Stage::Name)&&self.tries>0&&
                 udp.from==self.peer.host.at(53)&&udp.to==self.local.host.at(self.dns_port){
            let address=self.stage==Stage::Name;
            let kind=if address{Kind::Address}else{Kind::Service};
            let query=self.profile.zone.query(kind,self.query.wrapping_add(u16::from(address)));
            let answer=match query.answer(udp.payload,now){
                Ok(a)=>a,
                Err(dns::Error::NotFound)=>return Err(Error::Discovery),
                Err(_)=>return Ok(false),
            };
            if !self.profile.zone.allows(&answer,now){return Err(Error::Discovery);}
            self.dns_expiry=self.dns_expiry.min(answer.expires);
            if address{
                self.stats.address=true;
                self.next(Stage::Connecting,now);
            }else{
                self.stats.srv=true;
                self.next(Stage::Name,now);
            }
            return Ok(true);
        }
        Ok(false)
    }
    fn accept(&mut self,now:u64,bytes:&[u8])->Result<bool>{
        if !(wire::MIN_FRAME..=wire::MAX_FRAME).contains(&bytes.len())||
            bytes[6..12]!=self.peer.host.mac||
            bytes[..6]!=self.local.host.mac&&bytes[..6]!=BROADCAST.mac{return Ok(false);}
        if wire::word(bytes,12)==0x806{return self.arp(now,bytes);}
        let Ok(ip)=Datagram::parse(bytes)else{return Ok(false);};
        if ip.protocol==wire::UDP{
            let Ok(udp)=ip.udp()else{return Ok(false);};
            return self.datagram(now,udp);
        }
        if ip.from!=self.peer.host||ip.to!=self.local.host{return Ok(false);}
        if self.role==Role::Service&&!self.authority.active(now){return Ok(false);}
        if ip.protocol==wire::ICMP{
            let Ok(e)=ip.echo()else{return Ok(false);};
            if self.role==Role::Service&&!e.reply&&self.queued==0&&e.data.len()<=64{
                let id=self.sequence();
                self.queued=Echo{reply:true,..e}.encode(self.local.host,self.peer.host,id,&mut self.reply)?;
                self.stats.echo=true;
                return Ok(true);
            }
            if self.role==Role::Client&&self.stage==Stage::Echo&&self.tries>0&&e.reply&&
               e.id==self.query&&e.sequence==1&&e.data==self.echo{
                self.stats.echo=true;
                self.next(Stage::Service,now);
                return Ok(true);
            }
        }
        if ip.protocol==wire::TCP&&matches!(self.stage,Stage::Connecting|Stage::Handshake|
                                                          Stage::Online|Stage::Closing|Stage::Drained){
            let Ok(segment)=Segment::parse(ip)else{return Ok(false);};
            if segment.from!=self.peer||segment.to!=self.local{return Ok(false);}
            if self.stage==Stage::Connecting&&now>=self.dns_expiry{return Err(Error::Expired);}
            self.tcp.receive(now,segment)?;
            if self.stage==Stage::Drained&&!self.tcp.drained(){self.stage=Stage::Closing;}
            self.progress(now)?;
            return Ok(true);
        }
        Ok(false)
    }
    pub fn receive(&mut self,broker:&mut Broker,now:u64,bytes:&[u8])->Result<bool>{
        self.authorize(broker,now)?;
        if let Err(e)=self.rx.charge(bytes.len()){return Err(self.stop(e));}
        self.stats.rx+=1;
        self.stats.rx_bytes+=bytes.len()as u32;
        match self.accept(now,bytes){
            Ok(true)=>Ok(true),
            Ok(false)=>{self.stats.dropped+=1;Ok(false)}
            Err(e)=>Err(self.stop(e)),
        }
    }

    fn access<T>(&mut self,broker:&mut Broker,now:u64,f:impl FnOnce(&mut Stream)->stream::Result<T>)->Result<T>{
        self.authorize(broker,now)?;
        if let Err(e)=self.progress(now){return Err(self.stop(e));}
        let result=match f(self.stream()?){Ok(t)=>t,Err(e)=>return Err(self.stop(e.into()))};
        if let Err(e)=self.progress(now){return Err(self.stop(e));}
        Ok(result)
    }
    /// Nonblocking. A zero count means the stream needs more progress.
    pub fn write(&mut self,broker:&mut Broker,now:u64,data:&[u8])->Result<usize>{
        self.access(broker,now,|stream|stream.write(data))
    }
    pub fn read(&mut self,broker:&mut Broker,now:u64,out:&mut[u8])->Result<usize>{
        self.access(broker,now,|stream|Ok(stream.read(out)))
    }
    pub fn rotate(&mut self,broker:&mut Broker,now:u64)->Result<bool>{
        self.access(broker,now,Stream::rotate)
    }
    pub fn close(&mut self,broker:&mut Broker,now:u64)->Result<bool>{
        self.access(broker,now,Stream::close)
    }
    pub fn finish(mut self,broker:&mut Broker,now:u64)->Result<Stats>{
        self.authorize(broker,now)?;
        if self.stage!=Stage::Drained||!self.tcp.drained()||!self.stream()?.finished(){return Err(Error::Closed);}
        let stats=self.counters();
        self.permit.finish(broker,now).map_err(Error::Policy)?;
        Ok(stats)
    }
}
