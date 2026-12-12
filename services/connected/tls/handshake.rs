//! Paired PSK-DHE key schedule and handshake. A finished server flight
//! does not authorize application data until client Finished is verified.
use super::{agreement,check,codec::Writer,header,hello::{self,CH,EE,SH},
            keys::{self,Hash},traffic::Traffic,Channel,Error,Result,Sha256,
            CHANGE,DATA,FINISHED,FLIGHT,HS,TLS12};

pub struct Pair{
    pub(super) identity:[u8;16],
    early:Hash,
}
impl Pair{
    /// Provision in trusted policy code. Never use a human password here.
    pub fn new(identity:[u8;16],mut external_psk:Hash)->Result<Self>{
        let valid=identity.iter().all(|b|b.is_ascii_alphanumeric())&&!keys::equal(&external_psk,&[0;32]);
        if !valid{
            keys::clear(&mut external_psk);
            return Err(Error::Identity);
        }
        let early=keys::extract(&[0;32],&external_psk);
        keys::clear(&mut external_psk);
        Ok(Self{identity,early})
    }
}
impl Drop for Pair{
    fn drop(&mut self){keys::clear(&mut self.early);}
}

#[derive(Clone,Copy,PartialEq,Eq)]
enum Stage{ClientHello,ServerHello,Extensions,ServerProof,ClientProof,Done}
struct State{
    pair:Pair,
    server:bool,
    stage:Stage,
    random:Hash,
    scalar:Hash,
    master:Hash,
    transcript:Sha256,
    client:Option<Traffic>,
    remote:Option<Traffic>,
    channel:Option<Channel>,
    compatibility:bool,
}
impl Drop for State{
    fn drop(&mut self){
        keys::clear(&mut self.scalar);
        keys::clear(&mut self.master);
    }
}
fn plain(payload:&[u8],output:&mut[u8])->Result<usize>{
    let mut w=Writer::new(output);
    w.byte(HS)?;
    w.word(TLS12)?;
    w.long(payload)?;
    Ok(w.len())
}
impl State{
    fn new(pair:Pair,mut seed:Hash,server:bool)->Result<Self>{
        if keys::equal(&seed,&[0;32]){return Err(Error::Identity);}
        let mut prk=keys::extract(if server{b"rar-link/1 server"}else{b"rar-link/1 client"},&seed);
        keys::clear(&mut seed);
        let scalar=keys::hmac(&prk,&[b"x25519"]);
        let random=keys::hmac(&prk,&[b"random"]);
        keys::clear(&mut prk);
        Ok(Self{pair,server,stage:if server{Stage::ClientHello}else{Stage::ServerHello},
            scalar,random,master:[0;32],transcript:Sha256::new(),client:None,
            remote:None,channel:None,compatibility:false})
    }
    fn hash(&mut self,bytes:&[u8])->Result<()>{
        self.transcript.update(bytes).map_err(|_|Error::Exhausted)
    }
    fn current(&self)->Hash{self.transcript.clone().finalize()}
    fn negotiate(&mut self,public:&Hash)->Result<()>{
        let mut shared=agreement::shared(&self.scalar,public).ok_or(Error::Authentication)?;
        keys::clear(&mut self.scalar);
        let empty=keys::digest(&[]);
        let mut salt=keys::derive(&self.pair.early,b"derived",&empty);
        keys::clear(&mut self.pair.early);
        let mut handshake=keys::extract(&salt,&shared);
        keys::clear(&mut shared);
        keys::clear(&mut salt);
        let hash=self.current();
        self.client=Some(Traffic::new(keys::derive(&handshake,b"c hs traffic",&hash)));
        self.remote=Some(Traffic::new(keys::derive(&handshake,b"s hs traffic",&hash)));
        salt=keys::derive(&handshake,b"derived",&empty);
        keys::clear(&mut handshake);
        self.master=keys::extract(&salt,&[0;32]);
        keys::clear(&mut salt);
        Ok(())
    }
    /// Exactly through server Finished, not through client Finished.
    fn traffic(&mut self){
        let hash=self.current();
        let c=Traffic::new(keys::derive(&self.master,b"c ap traffic",&hash));
        let s=Traffic::new(keys::derive(&self.master,b"s ap traffic",&hash));
        keys::clear(&mut self.master);
        self.channel=Some(if self.server{Channel::new(s,c)}else{Channel::new(c,s)});
    }
    fn proof(&self,server:bool)->Result<Hash>{
        let side=if server{&self.remote}else{&self.client};
        Ok(side.as_ref().ok_or(Error::State)?.finished(&self.current()))
    }
    fn finished(&mut self,out:&mut[u8])->Result<usize>{
        let mut body=[0;36];
        body[..4].copy_from_slice(&[FINISHED,0,0,32]);
        body[4..].copy_from_slice(&self.proof(self.server)?);
        self.hash(&body)?;
        let key=if self.server{&mut self.remote}else{&mut self.client};
        key.as_mut().ok_or(Error::State)?.seal(HS,&body,out)
    }

    fn message(&mut self,message:&[u8],out:&mut[u8])->Result<usize>{
        let body=&message[4..];
        match (self.stage,message[0]){
            (Stage::ClientHello,CH)=>{
                let (peer,session)=hello::parse_client(message,&self.pair,&self.pair.early)?;
                self.hash(message)?;
                let mut temp=[0;512];
                let key=agreement::public(&self.scalar);
                let n=hello::server(&self.random,&key,session,&mut temp)?;
                self.hash(&temp[..n])?;
                let mut sent=plain(&temp[..n],out)?;
                self.negotiate(&peer)?;
                let n=hello::encrypted(&mut temp)?;
                self.hash(&temp[..n])?;
                sent+=self.remote.as_mut().ok_or(Error::State)?.seal(HS,&temp[..n],&mut out[sent..])?;
                sent+=self.finished(&mut out[sent..])?;
                self.traffic();
                self.stage=Stage::ClientProof;
                Ok(sent)
            }
            (Stage::ServerHello,SH)=>{
                let peer=hello::parse_server(body)?;
                self.hash(message)?;
                self.negotiate(&peer)?;
                self.stage=Stage::Extensions;
                Ok(0)
            }
            (Stage::Extensions,EE)=>{
                hello::parse_encrypted(body)?;
                self.hash(message)?;
                self.stage=Stage::ServerProof;
                Ok(0)
            }
            (Stage::ClientProof|Stage::ServerProof,FINISHED)=>{
                if !keys::equal(body,&self.proof(!self.server)?){return Err(Error::Authentication);}
                self.hash(message)?;
                let n=if self.server{0}else{
                    self.traffic();
                    self.finished(out)?
                };
                self.stage=Stage::Done;
                self.client=None;
                self.remote=None;
                Ok(n)
            }
            _=>Err(Error::Unsupported),
        }
    }
}

/// One bounded, non-resumable handshake. Send every successful output in
/// order before forwarding any application data. Discard output on error.
pub struct Handshake{
    state:Option<State>,
    buf:[u8;FLIGHT],
    used:usize,
    records:u8,
}
impl Handshake{
    fn new(state:State)->Self{
        Self{state:Some(state),buf:[0;FLIGHT],used:0,records:0}
    }
    pub fn client(pair:Pair,seed:Hash,out:&mut[u8])->Result<(Self,usize)>{
        let mut s=State::new(pair,seed,false)?;
        let mut buf=[0;512];
        let key=agreement::public(&s.scalar);
        let n=hello::client(&s.pair,&s.pair.early,&s.random,&key,&mut buf)?;
        let sent=plain(&buf[..n],out)?;
        s.hash(&buf[..n])?;
        Ok((Self::new(s),sent))
    }
    pub fn server(pair:Pair,seed:Hash)->Result<Self>{Ok(Self::new(State::new(pair,seed,true)?))}
    pub fn ready(&self)->bool{self.state.as_ref().is_some_and(|s|s.stage==Stage::Done)}
    pub fn finish(mut self)->Result<Channel>{
        let mut s=self.state.take().ok_or(Error::State)?;
        if s.stage!=Stage::Done||self.used!=0{return Err(Error::Truncated);}
        s.channel.take().ok_or(Error::State)
    }
    pub fn receive(&mut self,record:&mut[u8],out:&mut[u8])->Result<usize>{
        let mut s=self.state.take().ok_or(Error::State)?;
        if s.stage==Stage::Done{return Err(Error::State);}
        if self.records>=64{return Err(Error::Exhausted);}
        self.records+=1;
        let kind=header(record)?;
        // A single dummy record is allowed for TLS 1.3 middlebox compatibility.
        if kind==CHANGE{
            check(!s.compatibility&&s.stage!=Stage::ClientHello&&record[5..]==[1])?;
            s.compatibility=true;
            self.state=Some(s);
            return Ok(0);
        }
        let plain=matches!(s.stage,Stage::ClientHello|Stage::ServerHello);
        let bytes=if plain{
            check(kind==HS&&(s.stage==Stage::ClientHello||record[2]==3))?;
            &record[5..]
        }else{
            check(kind==DATA)?;
            let side=if s.server{&mut s.client}else{&mut s.remote};
            let (inner,content)=side.as_mut().ok_or(Error::State)?.open(record)?;
            check(inner==HS)?;
            content
        };
        check(!bytes.is_empty())?;
        let n=self.used+bytes.len();
        if n>FLIGHT{return Err(Error::Bounds);}
        self.buf[self.used..n].copy_from_slice(bytes);
        self.used=n;
        let mut sent=0;
        let mut cursor=0;
        while self.used-cursor>=4{
            let m=&self.buf[cursor..self.used];
            if m[1]!=0{return Err(Error::Bounds);}
            let size=4+u16::from_be_bytes([m[2],m[3]])as usize;
            if size>FLIGHT{return Err(Error::Bounds);}
            if m.len()<size{break;}
            sent+=s.message(&m[..size],&mut out[sent..])?;
            cursor+=size;
            // A change of traffic keys always ends the current record.
            if plain||s.stage==Stage::Done{check(cursor==self.used)?;break;}
        }
        if cursor!=0{
            self.buf.copy_within(cursor..self.used,0);
            self.used-=cursor;
        }
        self.state=Some(s);
        Ok(sent)
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    fn pair()->Pair{Pair::new(*b"Device01Service2",[19;32]).unwrap()}
    #[test]
    fn authenticated_wrong_protocol_or_finished_cannot_release_traffic(){
        for alter_protocol in [true,false]{
            let mut first=[0;512];
            let (mut client,n)=Handshake::client(pair(),[21;32],&mut first).unwrap();
            let mut server=State::new(pair(),[22;32],true).unwrap();
            let ch=&first[5..n];
            let (peer,session)=hello::parse_client(ch,&server.pair,&server.pair.early).unwrap();
            server.hash(ch).unwrap();
            let mut body=[0;512];
            let mut record=[0;512];
            let n=hello::server(&server.random,&agreement::public(&server.scalar),session,&mut body).unwrap();
            server.hash(&body[..n]).unwrap();
            server.negotiate(&peer).unwrap();
            let n=plain(&body[..n],&mut record).unwrap();
            assert_eq!(client.receive(&mut record[..n],&mut []),Ok(0));
            let n=hello::encrypted(&mut body).unwrap();
            if alter_protocol{body[n-1]=b'2';}
            server.hash(&body[..n]).unwrap();
            let n=server.remote.as_mut().unwrap().seal(HS,&body[..n],&mut record).unwrap();
            let result=client.receive(&mut record[..n],&mut []);
            if alter_protocol{
                assert_eq!(result,Err(Error::Unsupported));
            }else{
                assert_eq!(result,Ok(0));
                let mut fake=[0;36];
                fake[..4].copy_from_slice(&[FINISHED,0,0,32]);
                fake[4..].copy_from_slice(&server.proof(true).unwrap());
                fake[27]^=1;
                let n=server.remote.as_mut().unwrap().seal(HS,&fake,&mut record).unwrap();
                assert_eq!(client.receive(&mut record[..n],&mut body),Err(Error::Authentication));
            }
            assert!(!client.ready());
            assert!(client.finish().is_err());
        }
    }
    #[test]
    fn every_fragment_costs_a_record(){
        let mut server=Handshake::server(pair(),[2;32]).unwrap();
        let mut fragment=[HS,3,3,0,1,1];
        for i in 0..64{
            fragment[5]=match i{0=>CH,2=>3,_=>0};
            assert_eq!(server.receive(&mut fragment,&mut []),Ok(0));
        }
        assert_eq!(server.receive(&mut fragment,&mut []),Err(Error::Exhausted));
    }
}
