//! Ethernet and IPv4 codecs. No port ownership, I/O, routing or clocks.
//! Reject malformed lengths before returning any payload to a service.
#![forbid(unsafe_code)]
pub type Ip=[u8;4];
pub type Mac=[u8;6];
pub const MIN_FRAME:usize=60;
pub const MAX_FRAME:usize=1514;
pub type Frame=[u8;MAX_FRAME];
pub const MTU:usize=1500;
pub const TCP:u8=6;
pub const UDP:u8=17;
pub const ICMP:u8=1;
pub const BROADCAST:Host=Host{mac:[255;6],ip:[255;4]};

#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub struct Host{pub mac:Mac,pub ip:Ip}
impl Host{
    pub fn valid(self)->bool{mac(self.mac)&&unicast(self.ip)}
    pub const fn at(self,port:u16)->Endpoint{Endpoint{host:self,port}}
}
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub struct Endpoint{pub host:Host,pub port:u16}
impl Endpoint{
    pub fn valid(self)->bool{self.host.valid()&&self.port!=0}
}

#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub enum Error{Length,Invalid,Unsupported,Checksum,Destination}
pub type Result<T>=core::result::Result<T,Error>;
pub fn unicast(a:Ip)->bool{
    (1..224).contains(&a[0])&&a[0]!=127&&a[..2]!=[169,254]
}
pub fn mac(m:Mac)->bool{m[0]&1==0&&m!=[0;6]}
pub(super) fn check(condition:bool)->Result<()>{if condition{Ok(())}else{Err(Error::Invalid)}}
pub(super) fn word(b:&[u8],i:usize)->u16{u16::from_be_bytes([b[i],b[i+1]])}
pub(super) fn dword(b:&[u8],i:usize)->u32{u32::from_be_bytes(b[i..i+4].try_into().unwrap())}
pub(super) fn put(b:&mut[u8],i:usize,value:u16){b[i..i+2].copy_from_slice(&value.to_be_bytes());}
pub(super) fn put32(b:&mut[u8],i:usize,value:u32){b[i..i+4].copy_from_slice(&value.to_be_bytes());}
fn sum(bytes:&[u8])->u32{
    let mut total=0;
    let mut pairs=bytes.chunks_exact(2);
    for pair in &mut pairs{total+=u32::from(word(pair,0));}
    if let [v]=pairs.remainder(){total+=u32::from(*v)<<8;}
    total
}
fn complete(mut s:u32)->u16{
    while s>>16!=0{s=(s&65535)+(s>>16);}
    !(s as u16)
}
fn transport(src:Ip,dst:Ip,protocol:u8,body:&[u8])->u16{
    complete(sum(&src)+sum(&dst)+u32::from(protocol)+body.len()as u32+sum(body))
}

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct Datagram<'a>{pub from:Host,pub to:Host,pub protocol:u8,body:&'a[u8]}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct Udp<'a>{pub from:Endpoint,pub to:Endpoint,pub payload:&'a[u8]}
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub struct Echo<'a>{pub reply:bool,pub id:u16,pub sequence:u16,pub data:&'a[u8]}
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub struct Arp{pub reply:bool,pub sender:Host,pub target:Host}

fn ethernet(frame:&[u8],kind:u16)->Result<(Mac,Mac)>{
    if !(MIN_FRAME..=MAX_FRAME).contains(&frame.len()){return Err(Error::Length);}
    if word(frame,12)!=kind{return Err(Error::Unsupported);}
    let src=frame[6..12].try_into().unwrap();
    let dst=frame[..6].try_into().unwrap();
    check(mac(src)&&(mac(dst)||dst==BROADCAST.mac)&&src!=dst)?;
    Ok((src,dst))
}
fn begin(frame:&mut Frame,len:usize,src:Mac,dst:Mac,kind:u16){
    frame[..len].fill(0);
    frame[..6].copy_from_slice(&dst);
    frame[6..12].copy_from_slice(&src);
    put(frame,12,kind);
}

impl Arp{
    fn valid(self)->bool{
        self.sender.valid()&&unicast(self.target.ip)&&self.sender.ip!=self.target.ip&&
        if self.reply{self.target.valid()&&self.sender.mac!=self.target.mac}else{self.target.mac==[0;6]}
    }
    pub fn encode(self,frame:&mut Frame)->Result<usize>{
        check(self.valid())?;
        let dst=if self.reply{self.target.mac}else{BROADCAST.mac};
        begin(frame,MIN_FRAME,self.sender.mac,dst,0x806);
        frame[14..22].copy_from_slice(&[0,1,8,0,6,4,0,if self.reply{2}else{1}]);
        frame[22..28].copy_from_slice(&self.sender.mac);
        frame[28..32].copy_from_slice(&self.sender.ip);
        frame[32..38].copy_from_slice(&self.target.mac);
        frame[38..42].copy_from_slice(&self.target.ip);
        Ok(MIN_FRAME)
    }
    pub fn parse(b:&[u8])->Result<Self>{
        let (src,dst)=ethernet(b,0x806)?;
        check(b.len()==MIN_FRAME&&b[14..21]==[0,1,8,0,6,4,0]&&matches!(b[21],1|2))?;
        let sender=Host{mac:src,ip:b[28..32].try_into().unwrap()};
        let target=Host{mac:b[32..38].try_into().unwrap(),ip:b[38..42].try_into().unwrap()};
        let arp=Self{reply:b[21]==2,sender,target};
        check(arp.valid()&&src==b[22..28]&&dst==if arp.reply{target.mac}else{BROADCAST.mac})?;
        Ok(arp)
    }
}

fn addresses(src:Host,dst:Host,protocol:u8)->Result<()>{
    check(src.mac!=dst.mac&&src.ip!=dst.ip&&mac(src.mac))?;
    check((src.valid()||protocol==UDP&&src.ip==[0;4]&&dst==BROADCAST)&&
          (dst.valid()||protocol==UDP&&dst==BROADCAST))
}

impl<'a> Datagram<'a>{
    pub fn parse(frame:&'a[u8])->Result<Self>{
        let (src,dst)=ethernet(frame,0x800)?;
        let ip=&frame[14..];
        if ip[0]!=0x45||word(ip,6)&!0x4000!=0||!matches!(ip[9],TCP|UDP|ICMP){
            return Err(Error::Unsupported);
        }
        let length=usize::from(word(ip,2));
        if length<20||frame.len()!=(14+length).max(MIN_FRAME){return Err(Error::Length);}
        check(ip[8]!=0)?;
        if complete(sum(&ip[..20]))!=0{return Err(Error::Checksum);}
        let from=Host{mac:src,ip:ip[12..16].try_into().unwrap()};
        let to=Host{mac:dst,ip:ip[16..20].try_into().unwrap()};
        addresses(from,to,ip[9])?;
        let body=&ip[20..length];
        let value=if ip[9]==ICMP{complete(sum(body))}else{transport(from.ip,to.ip,ip[9],body)};
        if value!=0{return Err(Error::Checksum);}
        Ok(Self{from,to,protocol:ip[9],body})
    }
    pub fn udp(self)->Result<Udp<'a>>{
        let b=self.body;
        check(self.protocol==UDP&&b.len()>=8&&usize::from(word(b,4))==b.len()&&
              word(b,0)!=0&&word(b,2)!=0&&word(b,6)!=0)?;
        if self.from.ip==[0;4]||self.to==BROADCAST{check(word(b,0)==68&&word(b,2)==67||word(b,0)==67&&word(b,2)==68&&self.from.valid())?;}
        Ok(Udp{from:self.from.at(word(b,0)),to:self.to.at(word(b,2)),payload:&b[8..]})
    }
    pub fn echo(self)->Result<Echo<'a>>{
        let b=self.body;
        check(self.protocol==ICMP&&b.len()>=8&&matches!(b[0],0|8)&&b[1]==0)?;
        Ok(Echo{reply:b[0]==0,id:word(b,4),sequence:word(b,6),data:&b[8..]})
    }
    pub(super) fn tcp(self)->Result<&'a[u8]>{
        check(self.protocol==TCP&&self.body.len()>=20)?;
        Ok(self.body)
    }
}

pub(super) fn ipv4(frame:&mut Frame,src:Host,dst:Host,id:u16,protocol:u8,body_len:usize,
                   fill:impl FnOnce(&mut[u8]))->Result<usize>{
    addresses(src,dst,protocol)?;
    if body_len>MTU-20{return Err(Error::Length);}
    let physical=(34+body_len).max(MIN_FRAME);
    begin(frame,physical,src.mac,dst.mac,0x800);
    let ip=&mut frame[14..34+body_len];
    ip[0]=0x45;
    put(ip,2,(20+body_len)as u16);
    put(ip,4,id);
    put(ip,6,0x4000);
    ip[8]=64;
    ip[9]=protocol;
    ip[12..16].copy_from_slice(&src.ip);
    ip[16..20].copy_from_slice(&dst.ip);
    let crc=complete(sum(&ip[..20]));
    put(ip,10,crc);
    let data=&mut ip[20..];
    fill(data);
    let check=if protocol==ICMP{complete(sum(data))}else{transport(src.ip,dst.ip,protocol,data)};
    let offset=match protocol{UDP=>6,ICMP=>2,_=>16};
    put(data,offset,if protocol==UDP&&check==0{65535}else{check});
    Ok(physical)
}
impl Udp<'_>{
    pub fn encode(self,id:u16,frame:&mut Frame)->Result<usize>{
        check(self.from.port!=0&&self.to.port!=0)?;
        if self.from.host.ip==[0;4]||self.to.host==BROADCAST{
            check(self.from.port==68&&self.to.port==67||self.from.port==67&&self.to.port==68&&self.from.host.valid())?;
        }
        ipv4(frame,self.from.host,self.to.host,id,UDP,8+self.payload.len(),|b|{
            put(b,0,self.from.port);
            put(b,2,self.to.port);
            put(b,4,b.len()as u16);
            b[8..].copy_from_slice(self.payload);
        })
    }
}
impl Echo<'_>{
    pub fn encode(self,source:Host,dest:Host,id:u16,frame:&mut Frame)->Result<usize>{
        ipv4(frame,source,dest,id,ICMP,8+self.data.len(),|b|{
            b[0]=if self.reply{0}else{8};
            put(b,4,self.id);
            put(b,6,self.sequence);
            b[8..].copy_from_slice(self.data);
        })
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    const A:Host=Host{mac:[2,0,0,0,0,10],ip:[192,0,2,10]};
    const B:Host=Host{mac:[2,0,0,0,0,20],ip:[192,0,2,20]};
    #[test]
    fn supported_ethernet_payloads_and_zero_padding(){
        let mut frame=[0xaa;MAX_FRAME];
        let payload:[u8;1473]=core::array::from_fn(|i|(i.wrapping_mul(47)^i>>3)as u8);
        for size in 0..=1472{
            let udp=Udp{from:A.at(1234),to:B.at(4321),payload:&payload[..size]};
            let len=udp.encode(0x1234,&mut frame).unwrap();
            assert_eq!(len,(size+42).max(60));
            assert_eq!(Datagram::parse(&frame[..len]).unwrap().udp().unwrap(),udp);
            assert!(frame[42+size..len].iter().all(|&b|b==0));
            let icmp=Echo{reply:size%2==0,id:32,sequence:74,data:&payload[..size]};
            let len=icmp.encode(B,A,12,&mut frame).unwrap();
            assert_eq!(Datagram::parse(&frame[..len]).unwrap().echo().unwrap(),icmp);
        }
        let old=frame;
        assert_eq!(Udp{from:A.at(1),to:B.at(2),payload:&payload}.encode(0,&mut frame),Err(Error::Length));
        assert_eq!(frame,old);
    }
    #[test]
    fn filters_and_corruption(){
        let mut frame=[0;MAX_FRAME];
        let udp=Udp{from:A.at(11),to:B.at(82),payload:b"integrity checks cover odd lengths"};
        let len=udp.encode(7,&mut frame).unwrap();
        for n in 0..=1514{
            assert_eq!(Datagram::parse(&frame[..n]).is_ok(),n==len);
        }
        for i in 12..len{
            frame[i]^=1;
            assert!(Datagram::parse(&frame[..len]).is_err(),"byte {i}");
            frame[i]^=1;
        }
        assert!(Udp{to:BROADCAST.at(82),..udp}.encode(3,&mut frame).is_err());
        let client=Host{mac:A.mac,ip:[0;4]};
        let request=Udp{from:client.at(68),to:BROADCAST.at(67),payload:b"dhcp"};
        let len=request.encode(4,&mut frame).unwrap();
        assert_eq!(Datagram::parse(&frame[..len]).unwrap().udp().unwrap(),request);
        assert!(Udp{from:client.at(67),to:BROADCAST.at(68),..request}.encode(4,&mut frame).is_err());
        assert_eq!(complete(sum(&[0,1,0xf2,3,0xf4,0xf5,0xf6,0xf7])),0x220d);
    }
    #[test]
    fn arp_validates_link_and_protocol_addresses_together(){
        let mut f=[0;MAX_FRAME];
        for arp in [Arp{reply:false,sender:A,target:Host{mac:[0;6],ip:B.ip}},
                   Arp{reply:true,sender:B,target:A}]{
            assert_eq!(arp.encode(&mut f),Ok(60));
            assert_eq!(Arp::parse(&f[..60]),Ok(arp));
            for i in [0,6,14,15,16,19,21,22,32]{
                f[i]^=1;
                assert!(Arp::parse(&f[..60]).is_err());
                f[i]^=1;
            }
        }
        assert!(Arp{reply:true,sender:B,target:B}.encode(&mut f).is_err());
    }
}
