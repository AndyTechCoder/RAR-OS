use super::*;
use super::super::wire::Host;
const SERVICE:Service=*b"Device01Service2";
const DEST:Endpoint=Host{mac:[2,0,0,0,0,1],ip:[192,0,2,1]}.at(9443);
const SAMPLE:Position=Position{lat_e7:124_673_221,lon_e7:-133_471_298,accuracy_m:4,measured:7};
fn pkg()->Package{Package::new(Origin::Native,&[2;32],"rar.coast").unwrap()}
fn provider()->Provider{Provider::new(SERVICE,[73;32]).unwrap()}
fn setup()->(Broker,Actor,Actor){
    let mut b=Broker::new([47;32],0).unwrap();
    b.enroll(0,[1;16]).unwrap();
    b.enroll(0,[2;16]).unwrap();
    b.activate(0,0).unwrap();
    let a=b.launch(0,pkg(),1).unwrap();
    let other=b.launch(0,Package::new(Origin::Android,&[2;32],"rar.coast").unwrap(),1).unwrap();
    b.focus(0,Some(a)).unwrap();
    b.pair(0,provider(),DEST).unwrap();
    (b,a,other)
}
fn note(id:u32)->Notice<'static>{Notice{id,title:"Harbor",body:"Arrive by nine",at:12,until:20}}
#[test]
fn notification_delivery_is_scoped_deferred_and_rechecked(){
    let (mut b,a,c)=setup();
    let t=b.consent(0,a,Scope::Notify,100,12).unwrap();
    assert_eq!(b.view(1,c).unwrap().notify(t,note(1)),Err(Error::Denied));
    b.view(2,a).unwrap().notify(t,note(1)).unwrap();
    b.view(3,a).unwrap().notify(t,Notice{body:"Arrive by ten 🛶",..note(1)}).unwrap();
    assert_eq!(b.view(4,c).unwrap().dismiss(1),Err(Error::Unavailable));
    assert!(b.deliver(11).unwrap().is_none());
    let display=b.deliver(12).unwrap().unwrap();
    assert_eq!((display.title(),display.body()),("Harbor","Arrive by ten 🛶"));
    assert!(b.deliver(12).unwrap().is_none());
    for id in 1..=4{b.view(12,a).unwrap().notify(t,note(id)).unwrap();}
    assert_eq!(b.view(12,a).unwrap().notify(t,note(10)),Err(Error::Capacity));
    b.view(12,a).unwrap().dismiss(1).unwrap();
    b.view(12,a).unwrap().notify(t,note(10)).unwrap();
    b.revoke(12,a,Scope::Notify).unwrap();
    assert!(b.deliver(12).unwrap().is_none());
}
#[test]
fn invalid_or_expired_notices_and_locked_delivery(){
    let (mut b,a,_)=setup();
    let t=b.consent(0,a,Scope::Notify,20,2).unwrap();
    for title in ["","  ","abc\nTitle","Text\u{202e}","text\u{061c}"]{
        assert_eq!(b.view(0,a).unwrap().notify(t,Notice{title,..note(3)}),Err(Error::Invalid));
    }
    assert_eq!(b.view(0,a).unwrap().notify(t,Notice{until:21,..note(2)}),Err(Error::Invalid));
    b.view(1,a).unwrap().notify(t,note(1)).unwrap();
    assert!(b.deliver(20).unwrap().is_none());
    b.lock();
    assert!(matches!(b.deliver(21),Err(Error::Locked)));
}
#[test]
fn locations_are_opt_in_fresh_foreground_and_scope_specific(){
    let (mut b,a,c)=setup();
    let rough=b.consent(0,a,Scope::Approximate,10000,1).unwrap();
    let exact=b.consent(0,a,Scope::Precise,10000,2).unwrap();
    assert_eq!(b.view(1,a).unwrap().position(rough,false),Err(Error::Offline));
    assert_eq!(b.set_fix(1,Some(SAMPLE)),Err(Error::Invalid));
    b.set_fix(8,Some(SAMPLE)).unwrap();
    b.set_fix(8,None).unwrap();
    assert_eq!(b.set_fix(8,Some(Position{measured:6,..SAMPLE})),Err(Error::Invalid));
    b.set_fix(8,Some(SAMPLE)).unwrap();
    assert_eq!(b.set_fix(8,Some(Position{lat_e7:900_000_001,..SAMPLE})),Err(Error::Invalid));
    assert_eq!(b.view(9,a).unwrap().position(rough,true),Err(Error::Denied));
    let fix=b.view(9,a).unwrap().position(rough,false).unwrap();
    assert_eq!((fix.lat_e7,fix.lon_e7,fix.measured,fix.accuracy_m),(125_000_000,-133_000_000,0,16000));
    assert_eq!(b.view(10,a).unwrap().position(rough,false),Err(Error::Exhausted));
    b.focus(10,Some(c)).unwrap();
    assert_eq!(b.view(10,a).unwrap().position(exact,true),Err(Error::Background));
    assert_eq!(b.view(10,c).unwrap().position(exact,true),Err(Error::Denied));
    b.focus(10,Some(a)).unwrap();
    assert_eq!(b.view(10,a).unwrap().position(exact,true),Ok(SAMPLE));
    assert_eq!(b.view(3007,a).unwrap().position(exact,true),Err(Error::Unavailable));
}
#[test]
fn sign_in_challenge_replay_tamper_and_races(){
    let (mut b,a,c)=setup();
    let mut remote=provider();
    let t=b.consent(0,a,Scope::SignIn,10000,8).unwrap();
    assert_eq!(b.request(0,a,t,[7;16]),Err(Error::Denied));
    let first=b.request(0,a,t,SERVICE).unwrap();
    assert!(!first.windows(16).any(|s|s==[1;16]));
    assert_eq!(b.request(1,a,t,SERVICE),Err(Error::Busy));
    for i in 0..REQUEST{
        let mut bad=first;
        bad[i]^=1;
        assert_eq!(remote.answer(&bad),Err(Error::Authentication));
    }
    let proof=remote.answer(&first).unwrap();
    assert_eq!(remote.answer(&first),Err(Error::Stale));
    assert_eq!(b.complete(1,c,t,SERVICE,&proof),Err(Error::Denied));
    b.complete(1,a,t,SERVICE,&proof).unwrap();
    assert_eq!(b.complete(2,a,t,SERVICE,&proof),Err(Error::Stale));
    let subject=b.view(2,a).unwrap().subject(t,SERVICE).unwrap();
    let second=b.request(3,a,t,SERVICE).unwrap();
    assert_ne!(second,first);
    assert_eq!(b.complete(3,a,t,SERVICE,&proof),Err(Error::Authentication));
    assert_eq!(b.view(3,a).unwrap().subject(t,SERVICE),Err(Error::Unavailable));
    let third=b.request(4,a,t,SERVICE).unwrap();
    let reply=remote.answer(&third).unwrap();
    b.complete(5,a,t,SERVICE,&reply).unwrap();
    assert_eq!(b.view(6,a).unwrap().subject(t,SERVICE),Ok(subject));
    let fourth=b.request(7,a,t,SERVICE).unwrap();
    let reply=remote.answer(&fourth).unwrap();
    b.focus(7,Some(c)).unwrap();
    b.focus(7,Some(a)).unwrap();
    assert_eq!(b.complete(8,a,t,SERVICE,&reply),Err(Error::Stale));
    let last=b.request(9,a,t,SERVICE).unwrap();
    let reply=remote.answer(&last).unwrap();
    b.revoke(9,a,Scope::SignIn).unwrap();
    assert_eq!(b.complete(10,a,t,SERVICE,&reply),Err(Error::Denied));
}
#[test]
fn locked_switched_and_relaunched_processes_never_inherit_grants(){
    let (mut b,a,_)=setup();
    let t=b.consent(0,a,Scope::Notify,100,8).unwrap();
    b.view(0,a).unwrap().notify(t,note(1)).unwrap();
    b.activate(1,1).unwrap();
    let new=b.launch(1,pkg(),1).unwrap();
    assert!(matches!(b.view(1,a),Err(Error::Stale)));
    assert_eq!(b.view(1,new).unwrap().notify(t,note(2)),Err(Error::Denied));
    assert!(b.deliver(12).unwrap().is_none());
    b.lock();
    assert!(matches!(b.view(12,new),Err(Error::Locked)));
    b.activate(12,0).unwrap();
    let next=b.launch(12,pkg(),1).unwrap();
    b.focus(12,Some(next)).unwrap();
    assert_eq!(b.view(12,next).unwrap().notify(t,note(1)),Err(Error::Denied));
    assert_eq!(b.consent(12,next,Scope::SignIn,100,1),Err(Error::Offline));
}
#[test]
fn in_flight_transfer_fails_after_revocation_or_focus_change(){
    let (mut b,a,c)=setup();
    let t=b.consent(0,a,Scope::Paired,100,3).unwrap();
    assert!(matches!(b.transfer(0,a,t,SERVICE,DEST.host.at(80)),Err(Error::Denied)));
    let mut x=b.transfer(0,a,t,SERVICE,DEST).unwrap();
    assert_eq!(x.deadline(),100);
    x.validate(&mut b,1).unwrap();
    b.focus(2,Some(c)).unwrap();
    b.focus(3,Some(a)).unwrap();
    assert_eq!(x.validate(&mut b,4),Err(Error::Denied));
    assert_eq!(x.finish(&mut b,4),Err(Error::Cancelled));
    let y=b.transfer(4,a,t,SERVICE,DEST).unwrap();
    b.revoke(5,a,Scope::Paired).unwrap();
    assert_eq!(y.finish(&mut b,6),Err(Error::Denied));
}
#[test]
fn upgrade_cannot_add_or_extend_consent_or_transfer_old_work(){
    let (mut b,a,_)=setup();
    let t=b.consent(0,a,Scope::Notify,20,2).unwrap();
    let s=b.consent(0,a,Scope::Precise,30,1).unwrap();
    b.view(0,a).unwrap().notify(t,note(1)).unwrap();
    let false_id=Package::new(Origin::Native,&[3;32],"rar.coast").unwrap();
    assert_eq!(b.activate_update(1,a,false_id,2,[true;5]),Err(Error::Denied));
    assert_eq!(b.activate_update(1,a,pkg(),1,[true;5]),Err(Error::Denied));
    let (new,tickets)=b.activate_update(1,a,pkg(),2,[true,false,false,false,false]).unwrap();
    assert_eq!(tickets.iter().flatten().count(),1);
    let next=tickets[0].unwrap();
    assert_ne!(t,next);
    assert!(matches!(b.view(2,a),Err(Error::Stale)));
    assert_eq!(b.view(2,new).unwrap().position(s,true),Err(Error::Denied));
    assert!(b.deliver(12).unwrap().is_none());
    b.view(12,new).unwrap().notify(next,note(1)).unwrap();
    assert_eq!(b.view(12,new).unwrap().notify(next,note(2)),Err(Error::Exhausted));
    assert_eq!(b.view(20,new).unwrap().notify(next,note(3)),Err(Error::Expired));
}
#[test]
fn clock_rewind_or_serial_exhaustion_stops_broker(){
    let (mut b,a,_)=setup();
    b.view(9,a).unwrap();
    assert!(matches!(b.view(8,a),Err(Error::Clock)));
    assert_eq!(b.activate(10,0),Err(Error::Locked));
    let (mut b,a,_)=setup();
    b.serial=u64::MAX;
    assert_eq!(b.consent(10,a,Scope::Notify,30,2),Err(Error::Exhausted));
    assert_eq!(b.activate(11,0),Err(Error::Locked));
}

#[test]
fn response_mac_subject_separation_and_deadline(){
    let (mut b,a,c)=setup();
    let mut remote=provider();
    let mut login=|owner:&mut Broker,actor:Actor|{
        owner.focus(0,Some(actor)).unwrap();
        let ticket=owner.consent(0,actor,Scope::SignIn,10000,1).unwrap();
        let challenge=owner.request(0,actor,ticket,SERVICE).unwrap();
        let proof=remote.answer(&challenge).unwrap();
        owner.complete(0,actor,ticket,SERVICE,&proof).unwrap();
        owner.view(0,actor).unwrap().subject(ticket,SERVICE).unwrap()
    };
    let one=login(&mut b,a);
    let another=login(&mut b,c);
    assert_ne!(one,another);
    b.activate(0,1).unwrap();
    b.pair(0,provider(),DEST).unwrap();
    let new=b.launch(0,pkg(),1).unwrap();
    assert_ne!(one,login(&mut b,new));
    let ticket=b.consent(0,new,Scope::SignIn,10000,100).unwrap();
    for i in 0..super::super::identity::RESPONSE{
        let r=b.request(0,new,ticket,SERVICE).unwrap();
        let mut reply=remote.answer(&r).unwrap();
        reply[i]^=4;
        assert_eq!(b.complete(0,new,ticket,SERVICE,&reply),Err(Error::Authentication));
    }
    let r=b.request(0,new,ticket,SERVICE).unwrap();
    let reply=remote.answer(&r).unwrap();
    assert_eq!(b.complete(3000,new,ticket,SERVICE,&reply),Err(Error::Expired));
}
#[test]
fn separate_broker_launch_handles_are_not_interchangeable(){
    let (_,a,_)=setup();
    let mut b=Broker::new([2;32],0).unwrap();
    b.enroll(0,[1;16]).unwrap();
    b.activate(0,0).unwrap();
    let other=b.launch(0,pkg(),1).unwrap();
    assert_eq!(a.slot,other.slot);
    assert_eq!(a.incarnation,other.incarnation);
    assert!(matches!(b.view(0,a),Err(Error::Stale)));
}
