//! Two full application stacks over a deterministic in-memory wire.
use super::{broker::{Actor,Broker,Origin,Package},dhcp::Pool,dns::Zone,identity::Provider,
    link::{Allowance,Error,Link,Profile,Role,Stage},mobile::{self,Mobile,Scope,Ticket},
    stream,tcp::Segment,tls,transfer::{Receive,Send},wire::{Datagram,Frame,Host}};
const SERVICE:[u8;16]=*b"Device01Service2";
const POOL:Pool=Pool{
    server:Host{mac:[2,0,0,0,0,1],ip:[192,0,2,1]},
    client:Host{mac:[2,0,0,0,0,2],ip:[192,0,2,2]},
};
struct Device{b:Broker,a:Actor,t:Ticket,l:Link}
fn device(role:Role,psk:u8,limit:Allowance)->Device{
    let config=Profile::new(POOL,Zone::new("_rar._tcp.lab.test","peer.lab.test",POOL.server.ip,9443).unwrap(),51012).unwrap();
    let (_,peer)=config.endpoints(role);
    let s=if role==Role::Service{18}else{17};
    let mut b=Broker::new([s;32],0).unwrap();
    let account=b.enroll(0,[s;16]).unwrap();
    b.activate(0,account).unwrap();
    let a=b.launch(0,Package::new(Origin::Native,&[2;32],"rar.drop").unwrap(),1).unwrap();
    b.focus(0,Some(a)).unwrap();
    b.pair(0,Provider::new(SERVICE,[73;32]).unwrap(),peer).unwrap();
    let ticket=b.consent(0,a,Scope::Paired,7000,1).unwrap();
    let t=b.consent(0,a,Scope::SignIn,7000,1).unwrap();
    let permit=b.transfer(0,a,ticket,SERVICE,peer).unwrap();
    let l=Link::new(&mut b,permit,config,role,0,[psk;32],[s+1;32],Allowance::LAB,limit).unwrap();
    Device{b,a,t,l}
}
fn pair()->[Device;2]{
    [device(Role::Client,48,Allowance::LAB),device(Role::Service,48,Allowance::LAB)]
}

#[derive(Clone,Copy,Debug,Eq,PartialEq)]
enum Fault{None,Disorder,WrongKey,LostAck,FinalAck,Revoke,Tamper,Replay,Consumer}
fn trial(fault:Fault,size:usize)->Result<(),Error>{
    let mut peers=pair();
    if fault==Fault::WrongKey{peers[1]=device(Role::Service,47,Allowance::LAB);}
    let bytes:Vec<_>=(0..size).map(|i|(i.wrapping_mul(47)^(i>>2))as u8).collect();
    let Device{b,a,t,l}=&mut peers[0];
    let mut upload=Send::new(l,b,0,*a,*t,SERVICE,&bytes)?;
    let server=&mut peers[1];
    let mut download=Receive::new(&mut server.l,&mut server.b,0,SERVICE,[91;16])?;
    let mut service=Provider::new(SERVICE,[73;32]).unwrap();
    let mut received=Vec::new();
    let mut calls=0;
    let mut changed=false;
    let mut queue:Vec<(u64,usize,Vec<u8>)>=Vec::new();
    let mut logged=false;
    let mut done=[false;2];
    let mut previous:Option<Vec<u8>>=None;
    let mut end=0;
    let mut dropped_ack=None;
    for now in 0..=6001{
        let mut i=0;
        while i<queue.len(){
            if queue[i].0>now{i+=1;continue;}
            let (_,to,msg)=queue.remove(i);
            let d=&mut peers[to];
            let got=d.l.receive(&mut d.b,now,&msg);
            if let Err(e)=got{
                assert!(received.is_empty()||fault==Fault::LostAck);
                return Err(e);
            }
        }
        let Device{b,a,t,l}=&mut peers[0];
        if fault==Fault::Revoke&&l.authenticated()&&!changed{
            b.revoke(now,*a,Scope::SignIn).unwrap();
            changed=true;
        }
        done[0]=upload.poll(l,b,now)?;
        if done[0]{
            assert!(b.view(now,*a).unwrap().subject(*t,SERVICE).is_ok());
            logged=true;
        }else{
            assert!(b.view(now,*a).unwrap().subject(*t,SERVICE).is_err());
        }
        let Device{b,l,..}=&mut peers[1];
        done[1]=download.poll(l,b,now,&mut service,|data|{
            calls+=1;
            if fault==Fault::Consumer{return Err(Error::Device);}
            received.extend_from_slice(data);
            Ok(())
        })?;
        for (src,d) in peers.iter_mut().enumerate(){
            for _ in 0..8{
                let mut out:Frame=[0;1514];
                let Some(n)=d.l.emit(&mut d.b,now,&mut out)? else{break;};
                let mut due=now+1;
                if let Some(tcp)=Datagram::parse(&out[..n]).ok().and_then(|ip|Segment::parse(ip).ok()){
                    if fault==Fault::FinalAck&&dropped_ack.is_none()&&tcp.flags==super::tcp::ACK&&
                       tcp.payload.is_empty()&&d.l.remote_closed()&&tcp.window==0{
                        dropped_ack=Some(now);continue;
                    }
                    if fault==Fault::LostAck&&src==1&&download.accepted()&&!tcp.payload.is_empty(){
                        assert_eq!(calls,1);
                        assert!(upload.uncertain());
                        continue;
                    }
                    if src==0&&d.l.authenticated()&&!tcp.payload.is_empty(){
                        let len=tcp.payload.len();
                        let is_cipher=tcp.payload.first()==Some(&23);
                        if !changed&&fault==Fault::Disorder&&len>=900{
                            changed=true;
                            continue;
                        }
                        if changed&&fault==Fault::Disorder&&len>=900&&tcp.seq&1==0{due+=2;}
                        if fault==Fault::Tamper&&!changed&&is_cipher{
                            let mut corrupt=tcp.payload.to_vec();
                            let at=corrupt.len()-1;
                            corrupt[at]^=1;
                            Segment{payload:&corrupt,..tcp}.encode(1,&mut out).unwrap();
                            changed=true;
                        }else if fault==Fault::Replay&&is_cipher&&!changed{
                            if let Some(old)=previous.take(){
                                let m=Segment{payload:&old,..tcp}.encode(1,&mut out).unwrap();
                                queue.push((due,1,out[..m].to_vec()));
                                changed=true;
                                continue;
                            }
                            previous=Some(tcp.payload.to_vec());
                        }
                    }
                }
                if fault==Fault::Disorder&&now%3==0{queue.push((due+3,1-src,out[..n].to_vec()));}
                queue.push((due,1-src,out[..n].to_vec()));
            }
        }
        if done==[true,true]&&queue.is_empty(){
            end=now;break;
        }
    }
    assert!(end>0&&logged,"stalled {fault:?}");
    if fault==Fault::FinalAck{assert!(end>=dropped_ack.unwrap()+300);}
    assert_eq!(upload.reference(),Some([91;16]));
    assert_eq!(calls,1);
    assert!(download.accepted()&&received==bytes);
    assert_eq!(download.digest(),Some(super::keys::digest(&[&bytes])));
    for (i,d) in peers.into_iter().enumerate(){
        let Device{mut b,l,..}=d;
        let s=l.finish(&mut b,end)?;
        assert!(s.lease&&s.neighbour&&s.echo&&s.srv&&s.address&&s.records>=4);
        assert!(s.rx>0&&s.tx>0&&s.dropped<64);
        if fault==Fault::Disorder{
            assert!(changed);
            if i==0{assert!(s.tcp.retries>0);}
            else{assert!(s.tcp.out_of_order>0);}
        }
    }
    Ok(())
}
#[test]
fn application_receipt_rotation_window_seams_and_disorder(){
    for size in [1,512,1024,4095,4096,8192,16384]{trial(Fault::None,size).unwrap();}
    trial(Fault::Disorder,12288).unwrap();
    trial(Fault::FinalAck,4097).unwrap();
}
#[test]
fn no_retry_on_authentication_or_policy_failure(){
    assert_eq!(trial(Fault::WrongKey,2000),Err(Error::Secure(stream::Error::Protocol(tls::Error::Authentication))));
    assert_eq!(trial(Fault::Tamper,2000),Err(Error::Secure(stream::Error::Protocol(tls::Error::Authentication))));
    assert_eq!(trial(Fault::Replay,2000),Err(Error::Secure(stream::Error::Protocol(tls::Error::Authentication))));
    assert_eq!(trial(Fault::Revoke,2000),Err(Error::Policy(mobile::Error::Denied)));
    assert_eq!(trial(Fault::Consumer,2000),Err(Error::Device));
    assert!(matches!(trial(Fault::LostAck,2000),Err(Error::Policy(mobile::Error::Stale)|Error::Timeout)));
}
#[test]
fn dropped_packets_charge_before_decode_and_cancellation_is_final(){
    let mut d=device(Role::Client,48,Allowance{frames:2,bytes:121});
    assert_eq!(d.l.receive(&mut d.b,0,&[0;61]),Ok(false));
    assert_eq!(d.l.receive(&mut d.b,0,&[0;60]),Ok(false));
    assert_eq!(d.l.receive(&mut d.b,0,&[0;1]),Err(Error::Budget));
    assert_eq!(d.l.stage(),Stage::Failed);
    assert_eq!(d.l.emit(&mut d.b,1,&mut[0;1514]),Err(Error::Budget));
    assert_eq!((d.l.counters().dropped,d.l.counters().rx_bytes),(2,121));
    let mut d=device(Role::Client,48,Allowance::LAB);
    d.l.cancel();
    assert_eq!(d.l.emit(&mut d.b,1,&mut[0;1514]),Err(Error::Cancelled));
    let mut d=device(Role::Client,48,Allowance::LAB);
    assert_eq!(d.l.receive(&mut d.b,6000,&[0;60]),Err(Error::Timeout));
}

#[test]
fn operation_never_moves_to_a_second_valid_link(){
    let config=Profile::new(POOL,Zone::new("_rar._tcp.lab.test","peer.lab.test",POOL.server.ip,9443).unwrap(),51012).unwrap();
    let Device{mut b,a,t,mut l}=device(Role::Client,48,Allowance::LAB);
    let access=b.consent(0,a,Scope::Paired,7000,2).unwrap();
    let mut make=|seed| {
        let permit=b.transfer(0,a,access,SERVICE,config.endpoints(Role::Client).1).unwrap();
        Link::new(&mut b,permit,config,Role::Client,0,[48;32],[seed;32],Allowance::LAB,Allowance::LAB).unwrap()
    };
    let mut one=make(33);
    let mut two=make(34);
    // The superseded link cannot consume sign-in consent or create an orphan.
    assert!(Send::new(&mut l,&mut b,0,a,t,SERVICE,b"x").is_err());
    let mut send=Send::new(&mut one,&mut b,0,a,t,SERVICE,b"draft").unwrap();
    assert_eq!(send.poll(&mut two,&mut b,1),Err(Error::Policy(mobile::Error::Denied)));
    assert_eq!(send.poll(&mut one,&mut b,1),Ok(false));
    one.cancel();
    assert_eq!(send.poll(&mut two,&mut b,2),Err(Error::Policy(mobile::Error::Denied)));
    let mut s=device(Role::Service,48,Allowance::LAB);
    let mut get=Receive::new(&mut s.l,&mut s.b,0,SERVICE,[2;16]).unwrap();
    assert!(Receive::new(&mut s.l,&mut s.b,0,SERVICE,[3;16]).is_err());
    let mut issuer=Provider::new(SERVICE,[73;32]).unwrap();
    assert_eq!(get.poll(&mut two,&mut b,3,&mut issuer,|_|panic!()),Err(Error::Policy(mobile::Error::Denied)));
}

#[test]
fn actual_coordinator_receipt_for_one_durable_commit_and_cpu_adapter(){
    paired_coordinator(Case::Normal);
}
#[test]
fn lost_receipt_after_adapter_commit_reports_uncertain_and_never_repeats(){
    paired_coordinator(Case::Lost);
}
#[test]
fn review_declines_without_sending_a_document(){paired_coordinator(Case::Decline);}
#[test]
fn review_expiry_before_approval_has_no_side_effects(){paired_coordinator(Case::Late);}
#[test]
fn expiry_mid_commit_is_uncertain_at_both_ends(){paired_coordinator(Case::SlowStore);}
#[test]
fn wrong_pair_cannot_trigger_an_offer(){paired_coordinator(Case::Wrong);}
#[test]
fn silence_has_a_shorter_deadline_than_the_device_lease(){paired_coordinator(Case::Silent);}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
enum Case{Normal,Lost,Decline,Late,SlowStore,Wrong,Silent}
fn paired_coordinator(case:Case) {
    use super::paired::{self, Action, Adapter, Enrollment};
    use std::{sync::mpsc::{channel, Receiver, Sender}, time::Duration};
    // Drive both coordinator loops with no model-specific shortcuts. A
    // receive timeout advances the virtual clock. Traffic is never echoed.
    struct Port {
        clock: u64,
        tx: Sender<Vec<u8>>,
        rx: Receiver<Vec<u8>>,
        expected: Option<Vec<u8>>,
        commits: usize,
        drop_large: bool,
        case:Case,
        reviews:u32,
        phases: Vec<Stage>,
    }
    impl Adapter for Port {
        fn now(&self)->u64{self.clock}
        fn idle(&mut self){
            self.clock+=1;
            std::thread::yield_now();
        }
        fn transition(&mut self,s: Stage)->Result<(),Error>{
            self.phases.push(s);
            Ok(())
        }
        fn send(&mut self,frame:&[u8])->Result<(),Error>{
            if self.case==Case::Silent || self.case==Case::Lost && self.commits!=0{ return Ok(()); }
            if frame.len()>950 && self.drop_large{
                self.drop_large=false;
                return Ok(());
            }
            self.tx.send(frame.to_vec()).map_err(|_|Error::Device)
        }
        fn receive(&mut self,frame:&mut Frame)->Result<Option<usize>,Error>{
            let Ok(bytes)=self.rx.recv_timeout(Duration::from_micros(100)) else {return Ok(None)};
            frame[..bytes.len()].copy_from_slice(&bytes);
            Ok(Some(bytes.len()))
        }
        fn review(&mut self,n:u32,digest:&super::keys::Hash,end:u64)->Result<Option<bool>,Error>{
            assert!(self.clock<end && self.commits==0);
            let data=self.expected.as_deref().unwrap();
            assert_eq!(n as usize,data.len());
            assert_eq!(digest,&super::keys::digest(&[data]));
            self.reviews+=1;
            if self.reviews<24{return Ok(None);}
            if self.case==Case::Late{self.clock=end;}
            Ok(Some(self.case!=Case::Decline))
        }
        fn commit(&mut self,bytes:&[u8],end:u64)->Result<(),Error>{
            assert!(self.clock<end);
            assert_eq!(self.reviews,24);
            if self.case==Case::SlowStore{self.clock=end;}
            assert_eq!(self.expected.as_deref(),Some(bytes));
            self.commits+=1;
            Ok(())
        }
    }
    let (a,b)=channel();
    let (c,d)=channel();
    let bytes=[53;12288];
    let mut client=Port{tx:a,rx:d,clock:50,expected:None,commits:0,drop_large:true,case,reviews:0,phases:Vec::new()};
    let mut server=Port{tx:c,rx:b,clock:0,expected:Some(bytes.to_vec()),commits:0,drop_large:false,case,reviews:0,phases:Vec::new()};
    let enroll=|s| Enrollment{local:[s;32],pair:[if s==15 && case==Case::Wrong {43}else{17};32]};
    let (sent,received)=std::thread::scope(|s|{
        let first=s.spawn(||paired::exchange(&mut client,POOL,enroll(14),Action::Upload(&bytes),6050));
        let result=paired::exchange(&mut server,POOL,enroll(15),Action::Download(37),6000);
        (first.join().unwrap(),result)
    });
    assert_eq!(client.reviews,0);
    if matches!(case,Case::Wrong|Case::Silent|Case::Late|Case::Decline){
        assert_eq!((client.commits,server.commits),(0,0));
        assert_eq!(server.reviews,if matches!(case,Case::Wrong|Case::Silent){0}else{24});
        assert!(client.drop_large);
        assert!(sent.is_err() && received.is_err());
        match case{
            Case::Decline=>{
                assert_eq!(sent.err(),Some(Error::Cancelled));
                assert_eq!(received.err(),Some(Error::Cancelled));
                for p in [client,server] {assert_eq!(p.phases.last(),Some(&Stage::Drained));}
            }
            Case::Late=>assert_eq!(received.err(),Some(Error::Timeout)),
            Case::Silent=>assert!(server.clock<=1200 && client.clock<=1250),
            Case::Wrong=>assert!(matches!(received.err(),Some(Error::Secure(_)))),
            _=>unreachable!(),
        }
        return;
    }
    assert_eq!((client.commits,server.commits),(0,1));
    if matches!(case,Case::Lost|Case::SlowStore){
        assert_eq!(sent.err(), Some(Error::Uncertain));
        assert_eq!(received.err(), Some(Error::Uncertain));
        return;
    }
    let (sent,received)=(sent.unwrap(),received.unwrap());
    assert_eq!((sent.alert,received.alert),(paired::UPLOAD,paired::DOWNLOAD));
    assert_eq!((sent.reference,received.reference),(37,37));
    assert!(sent.stats.tcp.retries>0 && received.stats.tcp.out_of_order>0);
    for port in [client,server]{
        assert_eq!(port.phases.last(),Some(&Stage::Drained));
        assert!(port.phases.contains(&Stage::Online));
    }
}

#[path="offer.rs"]
mod offer_contract;
