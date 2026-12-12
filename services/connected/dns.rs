//! Small authoritative SRV/A profile for a paired service in a test zone.
//! The client knows the permitted service, target, port and on-link peer
//! independently. A positive answer is a hint, never a new network grant.
#![forbid(unsafe_code)]
use super::wire::{self,Ip,word,dword,put,put32};
pub const MAX:usize=512;
pub type Message=[u8;MAX];
const IN:u16=1;
const A:u16=1;
const SRV:u16=33;

#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub enum Error{Bounds,Name,Message,NotFound,Denied,Expired}
type Result<T>=core::result::Result<T,Error>;
fn require(ok:bool)->Result<()>{if ok{Ok(())}else{Err(Error::Message)}}

#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub struct Name{data:[u8;255],n:u8}
impl Name{
    fn empty()->Self{Self{data:[0;255],n:0}}
    fn label(&mut self,bytes:&[u8])->Result<()>{
        if !(1..=63).contains(&bytes.len())||bytes[0]==b'-'||bytes.last()==Some(&b'-')||
           bytes.iter().any(|b|!b.is_ascii_alphanumeric()&&!matches!(b,b'-'|b'_')){
            return Err(Error::Name);
        }
        let start=usize::from(self.n);
        let end=start+1+bytes.len();
        if end>=255{return Err(Error::Name);}
        self.data[start]=bytes.len()as u8;
        self.data[start+1..end].copy_from_slice(bytes);
        self.data[start+1..end].make_ascii_lowercase();
        self.n=end as u8;
        Ok(())
    }
    pub fn from_text(text:&str)->Result<Self>{
        if text.len()>254{return Err(Error::Name);}
        let mut name=Self::empty();
        for part in text.strip_suffix('.').unwrap_or(text).split('.'){
            name.label(part.as_bytes())?;
        }
        Ok(name)
    }
    pub fn bytes(&self)->&[u8]{&self.data[..=usize::from(self.n)]}

    fn parse(msg:&[u8],cursor:&mut usize,compress:bool)->Result<Self>{
        let mut at=*cursor;
        let mut return_to=None;
        let mut limit=at;
        let mut n=Self::empty();
        let mut jumps=0;
        loop{
            let len=usize::from(*msg.get(at).ok_or(Error::Bounds)?);
            if len==0{
                if n.n==0{return Err(Error::Name);}
                *cursor=return_to.unwrap_or(at+1);
                return Ok(n);
            }
            if len&0xc0==0xc0{
                if !compress||at+1>=msg.len()||jumps>=16{return Err(Error::Name);}
                let target=usize::from(word(msg,at)&0x3fff);
                if target<12||target>=limit{return Err(Error::Name);}
                return_to.get_or_insert(at+2);
                jumps+=1;
                at=target;
                limit=target;
                continue;
            }
            if len>63{return Err(Error::Name);}
            at+=1;
            n.label(msg.get(at..at+len).ok_or(Error::Bounds)?)?;
            at+=len;
        }
    }
}

#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub enum Kind{Address,Service}
impl Kind{
    fn value(self)->u16{match self{Self::Address=>A,Self::Service=>SRV}}
}

#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub struct Query{pub name:Name,pub kind:Kind,pub id:u16}
fn header(msg:&[u8])->Result<()>{
    if !(17..=MAX).contains(&msg.len()){return Err(Error::Bounds);}
    require(word(msg,4)==1&&msg[8..12]==[0;4])
}
impl Query{
    fn read(b:&[u8])->Result<(Self,usize)>{
        header(b)?;
        let mut pos=12;
        let name=Name::parse(b,&mut pos,false)?;
        require(pos+4<=b.len()&&word(b,pos+2)==IN)?;
        let kind=match word(b,pos){A=>Kind::Address,SRV=>Kind::Service,_=>return Err(Error::Message)};
        Ok((Self{name,kind,id:word(b,0)},pos+4))
    }
    pub fn parse(b:&[u8])->Result<Self>{
        let (q,end)=Self::read(b)?;
        require(end==b.len()&&word(b,2)&!0x100==0&&word(b,6)==0)?;
        Ok(q)
    }
    pub fn encode(self,out:&mut Message)->usize{
        let name=self.name.bytes();
        out[..12].fill(0);
        put(out,0,self.id);
        put(out,4,1);
        out[12..12+name.len()].copy_from_slice(name);
        let end=12+name.len();
        put(out,end,self.kind.value());
        put(out,end+2,IN);
        end+4
    }
    pub fn answer(self,b:&[u8],now:u64)->Result<Answer>{
        let (actual,mut pos)=Self::read(b)?;
        if actual!=self{return Err(Error::Denied);}
        let flags=word(b,2);
        // Authoritative, no recursion requested, no truncation or additions.
        if flags==0x8403&&word(b,6)==0&&pos==b.len(){return Err(Error::NotFound);}
        require(flags==0x8400&&word(b,6)==1)?;
        let owner=Name::parse(b,&mut pos,true)?;
        require(owner==self.name&&pos+10<=b.len()&&word(b,pos)==self.kind.value()&&word(b,pos+2)==IN)?;
        let ttl=dword(b,pos+4);
        require((1..=86400).contains(&ttl))?;
        let expires=now.checked_add(u64::from(ttl)*100).ok_or(Error::Expired)?;
        let size=usize::from(word(b,pos+8));
        pos+=10;
        require(pos+size==b.len())?;
        let data=match self.kind{
            Kind::Address=>{
                let ip:Ip=b[pos..].try_into().map_err(|_|Error::Message)?;
                require(wire::unicast(ip))?;
                Record::Address(ip)
            }
            Kind::Service=>{
                require(size>=8&&word(b,pos+4)!=0)?;
                let port=word(b,pos+4);
                pos+=6;
                // RFC 2782 forbids compression of the target host.
                let target=Name::parse(b,&mut pos,false)?;
                require(pos==b.len())?;
                Record::Service{target,port}
            }
        };
        Ok(Answer{data,since:now,expires})
    }
}
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub enum Record{Address(Ip),Service{target:Name,port:u16}}
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub struct Answer{pub data:Record,pub since:u64,pub expires:u64}
impl Answer{pub fn live(self,now:u64)->bool{self.since<=now&&now<self.expires}}

#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub struct Zone{pub service:Name,pub host:Name,pub address:Ip,pub port:u16}
impl Zone{
    pub fn new(service:&str,host:&str,address:Ip,port:u16)->Result<Self>{
        require(wire::unicast(address)&&port!=0)?;
        let service=Name::from_text(service)?;
        let host=Name::from_text(host)?;
        require(service!=host)?;
        Ok(Self{service,host,address,port})
    }
    pub fn query(&self,kind:Kind,id:u16)->Query{
        Query{kind,id,name:match kind{Kind::Service=>self.service,Kind::Address=>self.host}}
    }
    pub fn allows(&self,answer:&Answer,now:u64)->bool{
        answer.live(now)&&match answer.data{
            Record::Address(ip)=>ip==self.address,
            Record::Service{target,port}=>target==self.host&&port==self.port,
        }
    }
    pub fn respond(&self,input:&[u8],out:&mut Message)->Result<usize>{
        let q=Query::parse(input)?;
        let pos=q.encode(out);
        let rd=word(input,2)&0x100;
        if self.query(q.kind,q.id)!=q{
            put(out,2,0x8403|rd);
            return Ok(pos);
        }
        let len=match q.kind{Kind::Address=>4,Kind::Service=>6+self.host.bytes().len()};
        if pos+12+len>MAX{return Err(Error::Bounds);}
        put(out,2,0x8400|rd);
        put(out,6,1);
        put(out,pos,0xc00c);
        put(out,pos+2,q.kind.value());
        put(out,pos+4,IN);
        put32(out,pos+6,120);
        put(out,pos+10,len as u16);
        let target=pos+12;
        match q.kind{
            Kind::Address=>out[target..target+4].copy_from_slice(&self.address),
            Kind::Service=>{
                out[target..target+4].fill(0);
                put(out,target+4,self.port);
                out[target+6..target+len].copy_from_slice(self.host.bytes());
            }
        }
        Ok(target+len)
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    fn zone()->Zone{
        Zone::new("_rar._tcp.lab.test.","peer.lab.test",[192,0,2,2],9443).unwrap()
    }
    #[test]
    fn address_and_service_match_query_and_policy(){
        let z=zone();
        let (mut req,mut res)=([0;MAX],[0;MAX]);
        for kind in [Kind::Address,Kind::Service]{
            let q=z.query(kind,0x4231);
            let n=q.encode(&mut req);
            let size=z.respond(&req[..n],&mut res).unwrap();
            let a=q.answer(&res[..size],10).unwrap();
            assert!(z.allows(&a,10)&&!z.allows(&a,9)&&!z.allows(&a,12010));
            assert_eq!(z.query(kind,0x4232).answer(&res[..size],10),Err(Error::Denied));
            for len in 0..size{assert!(q.answer(&res[..len],10).is_err());}
            let mut redirected=res;
            redirected[n+if kind==Kind::Address{15}else{17}]^=1;
            let a=q.answer(&redirected[..size],10).unwrap();
            assert!(!z.allows(&a,10));
            for i in [3,5,7,9,11,n+2,n+4,n+10]{
                let mut invalid=res;invalid[i]^=1;
                assert!(q.answer(&invalid[..size],10).is_err(),"byte {i}");
            }
            for at in [0,11,n as u16,n as u16+1,0x3fff]{
                let mut invalid=res;put(&mut invalid,n,0xc000|at);
                assert!(q.answer(&invalid[..size],10).is_err());
            }
        }
    }
    #[test]
    fn compression_target_and_syntax(){
        assert_eq!(Name::from_text("PeEr.LAB.TEST.").unwrap(),zone().host);
        for bad in ["",".","label..test","-invalid.test","a-/b","élève.example","%00.test"]{
            assert!(Name::from_text(bad).is_err());
        }
        let z=zone();
        let (mut req,mut res)=([0;MAX],[0;MAX]);
        let q=z.query(Kind::Service,0);
        let n=q.encode(&mut req);
        let used=z.respond(&req[..n],&mut res).unwrap();
        put(&mut res,n+18,0xc00c);
        assert!(q.answer(&res[..used],0).is_err());
        let missing=Query{name:Name::from_text("missing.test").unwrap(),kind:Kind::Address,id:23};
        let n=missing.encode(&mut req);
        let used=z.respond(&req[..n],&mut res).unwrap();
        assert_eq!(missing.answer(&res[..used],0),Err(Error::NotFound));
        let big="x".repeat(63);
        assert!(Name::from_text(&format!("{big}.{big}.{big}.{big}")).is_err());
        assert!(Name::from_text(&"x".repeat(64)).is_err());
    }
}
