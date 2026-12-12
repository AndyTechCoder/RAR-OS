//! Trusted mobile-services broker. An untrusted application receives only
//! the Mobile view for its authenticated launch record, never this object.
#![forbid(unsafe_code)]
use super::{identity::{Provider,REQUEST},keys::{self,Hash},
    mobile::{Error,Mobile,Notice,Position,Result,Scope,Service,Subject,Ticket},wire::Endpoint};

const APPS:usize=16;
const NOTICES:usize=16;
const MAX_NOTICE_PER_APP:usize=4;
const MAX_DURATION:u64=24*60*60*100;
const MAX_USES:u32=65535;
const SIGN_IN_TIMEOUT:u64=3000;
const SIGN_IN_LIFETIME:u64=30000;
const FIX_WINDOW:u64=3000;

#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub enum Origin{Native,Android,Linux}
#[derive(Clone,Copy,Eq,PartialEq)]
pub struct Package(Hash);
impl Package{
    /// Platform names live in disjoint domains, including when a compatibility
    /// app is translated into a native view. The signer is a verified digest.
    pub fn new(origin:Origin,signer:&Hash,name:&str)->Result<Self>{
        if *signer==[0;32]||name.is_empty()||name.len()>160||name.split('.').any(|p|p.is_empty()||
            !p.bytes().all(|b|b.is_ascii_alphanumeric()||b==b'_'||b==b'-')){
            return Err(Error::Invalid);
        }
        let ns=match origin{Origin::Native=>0,Origin::Android=>1,Origin::Linux=>2};
        Ok(Self(keys::digest(&[b"RAR application identity v0",&[ns],signer,name.as_bytes()])))
    }
    pub fn digest(self)->Hash{self.0}
}

#[derive(Clone,Copy,PartialEq,Eq)]
pub struct Actor{slot:usize,incarnation:u64,seal:[u8;16]}
impl core::fmt::Debug for Actor{
    fn fmt(&self,f:&mut core::fmt::Formatter<'_>)->core::fmt::Result{f.write_str("Actor(redacted)")}
}

#[derive(Clone,Copy)]
struct Grant{ticket:Ticket,expires:u64,uses:u32}
#[derive(Clone,Copy)]
struct Pending{hash:Hash,ticket:Ticket,deadline:u64}
#[derive(Clone,Copy)]
struct Login{ticket:Ticket,subject:Subject,expires:u64,hash:Hash}
#[derive(Clone,Copy)]
struct Process{
    actor:Actor,package:Package,version:u64,grants:[Option<Grant>;5],
    pending:Option<Pending>,login:Option<Login>,
}

#[derive(Clone,Copy)]
pub struct Delivered{
    pub actor:Actor,pub id:u32,title:[u8;64],body:[u8;192],head:u8,len:u8,
}
impl Delivered{
    pub fn title(&self)->&str{core::str::from_utf8(&self.title[..self.head as usize]).unwrap()}
    pub fn body(&self)->&str{core::str::from_utf8(&self.body[..self.len as usize]).unwrap()}
    fn new(actor:Actor,n:Notice<'_>)->Result<Self>{
        let clean=|text:&str|!text.chars().any(|c|c.is_control()||
            matches!(c,'\u{061c}'|'\u{200b}'..='\u{200f}'|'\u{2028}'..='\u{202e}'|'\u{2060}'..='\u{206f}'|'\u{feff}'));
        if n.id==0||n.title.trim().is_empty()||n.title.len()>64||n.body.len()>192||
           !clean(n.title)||!clean(n.body){return Err(Error::Invalid);}
        let mut d=Self{actor,id:n.id,title:[0;64],body:[0;192],head:n.title.len()as u8,len:n.body.len()as u8};
        d.title[..n.title.len()].copy_from_slice(n.title.as_bytes());
        d.body[..n.body.len()].copy_from_slice(n.body.as_bytes());
        Ok(d)
    }
}
#[derive(Clone,Copy)]
struct Envelope{ticket:Ticket,item:Delivered,at:u64,until:u64}

pub struct Broker{
    key:Hash,serial:u64,now:u64,disabled:bool,
    accounts:[Option<[u8;16]>;4],active:Option<usize>,session:u64,focus_epoch:u64,
    apps:[Option<Process>;APPS],foreground:Option<Actor>,notices:[Option<Envelope>;NOTICES],
    position:Option<Position>,last_fix:Option<u64>,provider:Option<Provider>,endpoint:Option<Endpoint>,
}

impl Drop for Broker{
    fn drop(&mut self){
        self.clear_session();
        keys::clear(&mut self.key);
        for id in self.accounts.iter_mut().flatten(){keys::clear(id);}
    }
}

impl Broker{
    pub fn new(key:Hash,now:u64)->Result<Self>{
        if keys::equal(&key,&[0;32]){return Err(Error::Invalid);}
        Ok(Self{key,serial:0,now,disabled:false,accounts:[None;4],active:None,session:0,focus_epoch:0,
            apps:[None;APPS],foreground:None,notices:[None;NOTICES],position:None,last_fix:None,
            provider:None,endpoint:None})
    }
    fn clear_session(&mut self){
        self.foreground=None;
        self.notices.fill(None);
        self.apps.fill(None);
        self.active=None;
        self.session=0;
        self.position=None;
        self.provider=None;
        self.endpoint=None;
    }
    fn stop(&mut self){
        self.clear_session();
        self.disabled=true;
        keys::clear(&mut self.key);
    }
    fn clock(&mut self,now:u64)->Result<()>{
        if self.disabled{return Err(Error::Locked);}
        if now<self.now{self.stop();return Err(Error::Clock);}
        self.now=now;
        Ok(())
    }
    fn next(&mut self)->Result<u64>{
        let Some(n)=self.serial.checked_add(1)else{self.stop();return Err(Error::Exhausted);};
        self.serial=n;
        Ok(n)
    }
    fn account(&self)->Result<[u8;16]>{
        let slot=self.active.ok_or(Error::Locked)?;
        self.accounts[slot].ok_or(Error::Locked)
    }
    pub fn enroll(&mut self,now:u64,account:[u8;16])->Result<usize>{
        self.clock(now)?;
        if account==[0;16]||self.accounts.contains(&Some(account)){return Err(Error::Invalid);}
        let idx=self.accounts.iter().position(Option::is_none).ok_or(Error::Capacity)?;
        self.accounts[idx]=Some(account);
        Ok(idx)
    }
    /// Unlock or switch through a trusted owner interaction. Re-unlocking
    /// the very same account still retires all of its previous capabilities.
    pub fn activate(&mut self,now:u64,slot:usize)->Result<()>{
        self.clock(now)?;
        if !self.accounts.get(slot).is_some_and(Option::is_some){return Err(Error::Invalid);}
        self.clear_session();
        self.session=self.next()?;
        self.active=Some(slot);
        Ok(())
    }
    /// Trusted shell binding only. Slots never identify a person to an app.
    /// A fresh activation changes the session even for the same slot.
    pub fn session(&self)->Option<(usize,u64)>{self.active.map(|slot|(slot,self.session))}
    pub fn lock(&mut self){self.clear_session();}
    pub fn pair(&mut self,now:u64,provider:Provider,endpoint:Endpoint)->Result<()>{
        self.clock(now)?;
        self.account()?;
        if !endpoint.valid(){return Err(Error::Invalid);}
        self.disconnect();
        self.provider=Some(provider);
        self.endpoint=Some(endpoint);
        Ok(())
    }
    pub fn disconnect(&mut self){
        self.provider=None;
        self.endpoint=None;
        for app in self.apps.iter_mut().flatten(){
            app.pending=None;
            app.login=None;
            app.grants[Scope::SignIn.index()]=None;
            app.grants[Scope::Paired.index()]=None;
        }
    }
    pub fn launch(&mut self,now:u64,package:Package,version:u64)->Result<Actor>{
        self.clock(now)?;
        self.account()?;
        if version==0{return Err(Error::Invalid);}
        if self.apps.iter().flatten().any(|p|p.package==package){return Err(Error::Busy);}
        let slot=self.apps.iter().position(Option::is_none).ok_or(Error::Capacity)?;
        let incarnation=self.next()?;
        let tag=keys::hmac(&self.key,&[b"RAR launch v0",&self.account()?,&self.session.to_be_bytes(),
            &package.0,&version.to_be_bytes(),&incarnation.to_be_bytes()]);
        let actor=Actor{slot,incarnation,seal:tag[..16].try_into().unwrap()};
        self.apps[slot]=Some(Process{actor,package,version,grants:[None;5],pending:None,login:None});
        Ok(actor)
    }
    fn process(&self,actor:Actor)->Result<&Process>{
        self.account()?;
        self.apps.get(actor.slot).and_then(Option::as_ref).filter(|p|p.actor==actor).ok_or(Error::Stale)
    }
    fn process_mut(&mut self,actor:Actor)->Result<&mut Process>{
        self.account()?;
        self.apps.get_mut(actor.slot).and_then(Option::as_mut).filter(|p|p.actor==actor).ok_or(Error::Stale)
    }
    fn discard_notices(&mut self,actor:Actor){
        for slot in &mut self.notices{
            if slot.is_some_and(|n|n.item.actor==actor){*slot=None;}
        }
    }
    /// Trusted installer operations. They are deliberately outside Mobile.
    pub fn storage_key(&mut self,now:u64,package:Package)->Result<Hash>{
        self.clock(now)?;
        Ok(keys::digest(&[b"RAR private application data v0\0",&self.account()?,&package.0]))
    }
    pub fn require_foreground(&mut self,now:u64,actor:Actor)->Result<()>{
        self.clock(now)?;
        self.process(actor)?;
        if self.foreground!=Some(actor){return Err(Error::Background);}
        Ok(())
    }
    pub fn available(&mut self,now:u64,actor:Actor,scope:Scope,ticket:Ticket)->Result<()>{
        self.clock(now)?;
        let grant=self.check(actor,scope,ticket,true)?;
        if grant.uses==0{return Err(Error::Exhausted);}
        Ok(())
    }
    pub fn retire(&mut self,now:u64,actor:Actor)->Result<()>{
        self.clock(now)?;
        self.process(actor)?;
        if self.foreground==Some(actor){self.foreground=None;}
        self.discard_notices(actor);
        self.apps[actor.slot]=None;
        Ok(())
    }
    pub fn focus(&mut self,now:u64,actor:Option<Actor>)->Result<()>{
        self.clock(now)?;
        if let Some(new)=actor{self.process(new)?;}
        if actor!=self.foreground{
            self.focus_epoch=self.next()?;
            if let Some(old)=self.foreground{self.process_mut(old)?.pending=None;}
        }
        self.foreground=actor;
        Ok(())
    }
    pub fn set_fix(&mut self,now:u64,provider:Option<Position>)->Result<()>{
        self.clock(now)?;
        self.account()?;
        if let Some(f)=provider{
            if !(-900_000_000..=900_000_000).contains(&f.lat_e7)||
               !(-1_800_000_000..=1_800_000_000).contains(&f.lon_e7)||
               !(1..=1_000_000).contains(&f.accuracy_m)||f.measured>now||
               now-f.measured>=FIX_WINDOW||self.last_fix.is_some_and(|tick|tick>f.measured){
                return Err(Error::Invalid);
            }
            self.last_fix=Some(f.measured);
        }
        self.position=provider;
        Ok(())
    }
    fn issue(&mut self,actor:Actor,scope:Scope,expires:u64,uses:u32)->Result<Ticket>{
        let account=self.account()?;
        let serial=self.next()?;
        let app=self.process(actor)?;
        let tag=keys::hmac(&self.key,&[b"RAR consent v0",&account,&self.session.to_be_bytes(),
            &app.package.0,&app.version.to_be_bytes(),&actor.incarnation.to_be_bytes(),
            &[scope.index()as u8],&serial.to_be_bytes(),&expires.to_be_bytes(),&uses.to_be_bytes()]);
        let ticket=Ticket(tag[..16].try_into().unwrap());
        self.process_mut(actor)?.grants[scope.index()]=Some(Grant{ticket,expires,uses});
        Ok(ticket)
    }
    pub fn consent(&mut self,now:u64,actor:Actor,scope:Scope,expires:u64,uses:u32)->Result<Ticket>{
        self.clock(now)?;
        self.process(actor)?;
        if now>=expires||expires-now>MAX_DURATION||!(1..=MAX_USES).contains(&uses){return Err(Error::Invalid);}
        if self.foreground!=Some(actor){return Err(Error::Background);}
        if matches!(scope,Scope::SignIn|Scope::Paired)&&self.provider.is_none(){return Err(Error::Offline);}
        self.revoke(now,actor,scope)?;
        self.issue(actor,scope,expires,uses)
    }
    pub fn revoke(&mut self,now:u64,actor:Actor,scope:Scope)->Result<()>{
        self.clock(now)?;
        let app=self.process_mut(actor)?;
        app.grants[scope.index()]=None;
        if scope==Scope::SignIn{app.pending=None;app.login=None;}
        if scope==Scope::Notify{self.discard_notices(actor);}
        Ok(())
    }
    /// Only after the installer has verified signer continuity, version,
    /// atomic activation and the explicit set of still-requested scopes.
    pub fn activate_update(&mut self,now:u64,old:Actor,package:Package,version:u64,
                           retained:[bool;5])->Result<(Actor,[Option<Ticket>;5])>{
        self.clock(now)?;
        let previous=*self.process(old)?;
        if previous.package!=package||version<=previous.version{return Err(Error::Denied);}
        let was_active=self.foreground==Some(old);
        self.retire(now,old)?;
        let actor=self.launch(now,package,version)?;
        if was_active{self.focus(now,Some(actor))?;}
        let mut tickets=[None;5];
        for scope in Scope::ALL{
            let i=scope.index();
            if let Some(g)=previous.grants[i]{
                if retained[i]&&now<g.expires&&g.uses>0{
                    tickets[i]=Some(self.issue(actor,scope,g.expires,g.uses)?);
                }
            }
        }
        Ok((actor,tickets))
    }
    fn check(&self,actor:Actor,scope:Scope,ticket:Ticket,focus:bool)->Result<Grant>{
        let grant=self.process(actor)?.grants[scope.index()].ok_or(Error::Denied)?;
        if !keys::equal(&grant.ticket.0,&ticket.0){return Err(Error::Denied);}
        if self.now>=grant.expires{return Err(Error::Expired);}
        if focus&&self.foreground!=Some(actor){return Err(Error::Background);}
        Ok(grant)
    }
    fn use_once(&mut self,actor:Actor,scope:Scope,ticket:Ticket,focus:bool)->Result<Grant>{
        let mut grant=self.check(actor,scope,ticket,focus)?;
        grant.uses=grant.uses.checked_sub(1).ok_or(Error::Exhausted)?;
        self.process_mut(actor)?.grants[scope.index()]=Some(grant);
        Ok(grant)
    }
    pub fn view(&mut self,now:u64,actor:Actor)->Result<View<'_>>{
        self.clock(now)?;
        self.process(actor)?;
        Ok(View{broker:self,actor})
    }

    fn expire_notices(&mut self){
        for i in 0..NOTICES{
            if let Some(n)=self.notices[i]{
                if n.until<=self.now||self.check(n.item.actor,Scope::Notify,n.ticket,false).is_err(){
                    self.notices[i]=None;
                }
            }
        }
    }
    /// Trusted UI only. Recheck even notices already accepted into the queue.
    pub fn deliver(&mut self,now:u64)->Result<Option<Delivered>>{
        self.clock(now)?;
        self.account()?;
        self.expire_notices();
        let next=self.notices.iter().enumerate().filter_map(|(i,e)|e.map(|n|(i,n)))
            .filter(|(_,n)|now>=n.at).min_by_key(|(i,n)|(n.at,*i));
        if let Some((i,n))=next{self.notices[i]=None;Ok(Some(n.item))}
        else{Ok(None)}
    }
    fn provider(&self,service:Service)->Result<&Provider>{
        let provider=self.provider.as_ref().ok_or(Error::Offline)?;
        if provider.id!=service{return Err(Error::Denied);}
        Ok(provider)
    }
    /// Called by the paired system transport. The SDK cannot submit an
    /// identity, synthesize a reply or select an arbitrary service address.
    pub fn request(&mut self,now:u64,actor:Actor,ticket:Ticket,service:Service)->Result<[u8;REQUEST]>{
        self.clock(now)?;
        self.provider(service)?;
        self.check(actor,Scope::SignIn,ticket,true)?;
        let process=*self.process(actor)?;
        if process.pending.is_some_and(|p|p.deadline>now){return Err(Error::Busy);}
        let grant=self.use_once(actor,Scope::SignIn,ticket,true)?;
        let id=self.next()?;
        let alias=keys::hmac(&self.key,&[b"RAR pairwise subject v0",&self.account()?,&service,&process.package.0]);
        let nonce=keys::hmac(&self.key,&[b"RAR service nonce v0",&self.session.to_be_bytes(),&id.to_be_bytes()]);
        let request=self.provider(service)?.challenge(alias[..16].try_into().unwrap(),&process.package.0,
                            id,nonce[..16].try_into().unwrap());
        let p=self.process_mut(actor)?;
        p.login=None;
        p.pending=Some(Pending{hash:keys::digest(&[&request]),ticket,
            deadline:now.saturating_add(SIGN_IN_TIMEOUT).min(grant.expires)});
        Ok(request)
    }
    pub fn complete(&mut self,now:u64,actor:Actor,ticket:Ticket,service:Service,reply:&[u8])->Result<()>{
        self.clock(now)?;
        let grant=self.check(actor,Scope::SignIn,ticket,true)?;
        self.provider(service)?;
        let pending=self.process_mut(actor)?.pending.take().ok_or(Error::Stale)?;
        if pending.ticket!=ticket||pending.deadline<=now{return Err(Error::Expired);}
        let subject=self.provider(service)?.verify(&pending.hash,reply)?;
        self.process_mut(actor)?.login=Some(Login{subject,ticket,hash:pending.hash,
            expires:grant.expires.min(now.saturating_add(SIGN_IN_LIFETIME))});
        Ok(())
    }
    pub fn transfer(&mut self,now:u64,actor:Actor,ticket:Ticket,service:Service,dest:Endpoint)->Result<Transfer>{
        self.clock(now)?;
        self.provider(service)?;
        if self.endpoint!=Some(dest){return Err(Error::Denied);}
        let grant=self.use_once(actor,Scope::Paired,ticket,true)?;
        let n=self.next()?;
        let operation=keys::hmac(&self.key,&[b"RAR link operation v0",&ticket.0,&n.to_be_bytes()]);
        Ok(Transfer{operation,actor,ticket,service,dest,expires:grant.expires,live:true,focus_epoch:self.focus_epoch,binding:None})
    }
}

/// A single authorized operation. The transport must revalidate before
/// releasing every queued frame or result. No ability to duplicate a grant.
pub struct Transfer{
    operation:Hash,actor:Actor,ticket:Ticket,service:Service,dest:Endpoint,expires:u64,live:bool,focus_epoch:u64,binding:Option<(Ticket,Hash)>,
}
impl Transfer{
    pub(super) fn operation(&self)->Hash{self.operation}
    pub(super) fn owner(&self)->Actor{self.actor}
    pub(super) fn bind(&mut self,ticket:Ticket,hash:Hash){self.binding=Some((ticket,hash));}
    pub fn endpoint(&self)->Endpoint{self.dest}
    pub fn service(&self)->Service{self.service}
    pub fn deadline(&self)->u64{self.expires}
    pub fn cancel(&mut self){self.live=false;}
    pub fn validate(&mut self,broker:&mut Broker,now:u64)->Result<()>{
        if !self.live{return Err(Error::Cancelled);}
        self.live=false;
        broker.clock(now)?;
        broker.check(self.actor,Scope::Paired,self.ticket,true)?;
        broker.provider(self.service)?;
        if broker.endpoint!=Some(self.dest)||broker.focus_epoch!=self.focus_epoch{return Err(Error::Denied);}
        if let Some((ticket,hash))=self.binding{
            broker.check(self.actor,Scope::SignIn,ticket,true)?;
            let app=broker.process(self.actor)?;
            let pending=app.pending.is_some_and(|p|p.ticket==ticket&&p.hash==hash&&now<p.deadline);
            let accepted=app.login.is_some_and(|p|p.ticket==ticket&&p.hash==hash&&now<p.expires);
            if !(pending||accepted){return Err(Error::Stale);}
        }
        self.live=true;
        Ok(())
    }
    pub fn finish(mut self,broker:&mut Broker,now:u64)->Result<()>{self.validate(broker,now)}
}

/// One synchronous, trusted SDK dispatch. Consume before returning to guest code.
pub struct View<'a>{broker:&'a mut Broker,actor:Actor}
impl Mobile for View<'_>{
    fn notify(self,ticket:Ticket,n:Notice<'_>)->Result<()>{
        let b=self.broker;
        let grant=b.check(self.actor,Scope::Notify,ticket,false)?;
        if n.at<b.now||n.at>=n.until||n.until>grant.expires{return Err(Error::Invalid);}
        let item=Delivered::new(self.actor,n)?;
        b.expire_notices();
        let same=|e:&Option<Envelope>|e.is_some_and(|e|e.item.actor==self.actor);
        let replace=b.notices.iter().position(|e|same(e)&&e.is_some_and(|v|v.item.id==item.id));
        if replace.is_none()&&b.notices.iter().filter(|e|same(e)).count()>=MAX_NOTICE_PER_APP{
            return Err(Error::Capacity);
        }
        let target=replace.or_else(||b.notices.iter().position(Option::is_none)).ok_or(Error::Capacity)?;
        b.use_once(self.actor,Scope::Notify,ticket,false)?;
        b.notices[target]=Some(Envelope{ticket,item,at:n.at,until:n.until});
        Ok(())
    }
    fn dismiss(self,id:u32)->Result<()>{
        let target=self.broker.notices.iter_mut().find(|e|e.is_some_and(|v|v.item.actor==self.actor&&v.item.id==id))
            .ok_or(Error::Unavailable)?;
        *target=None;
        Ok(())
    }
    fn position(self,ticket:Ticket,precise:bool)->Result<Position>{
        let b=self.broker;
        let scope=if precise{Scope::Precise}else{Scope::Approximate};
        b.check(self.actor,scope,ticket,true)?;
        let mut fix=b.position.ok_or(Error::Offline)?;
        if b.now-fix.measured>=FIX_WINDOW{return Err(Error::Unavailable);}
        b.use_once(self.actor,scope,ticket,true)?;
        if !precise{
            let round=|v:i32|(v+v.signum()*500_000)/1_000_000*1_000_000;
            fix.lat_e7=round(fix.lat_e7);
            fix.lon_e7=round(fix.lon_e7);
            fix.measured-=fix.measured%1000;
            fix.accuracy_m=fix.accuracy_m.max(16000);
        }
        Ok(fix)
    }
    fn subject(self,ticket:Ticket,service:Service)->Result<Subject>{
        let b=self.broker;
        b.check(self.actor,Scope::SignIn,ticket,true)?;
        b.provider(service)?;
        let login=b.process(self.actor)?.login.ok_or(Error::Unavailable)?;
        if login.expires<=b.now||login.ticket!=ticket{return Err(Error::Expired);}
        Ok(login.subject)
    }
}

#[cfg(test)]
#[path="../../tests/connected/mobile.rs"]
mod tests;
