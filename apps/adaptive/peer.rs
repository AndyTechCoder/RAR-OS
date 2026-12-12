//! The shell selects a local Notes document. Only the dedicated service
//! touches its adapter. The peer never chooses a path or storage command.
use crate::{
    native::{abi::*, call, exit, line, park, read, ticks, yield_now}, nic::Port, storage, video,
    connected::{dhcp::Pool, keys, link::{Error,Stage}, paired::{self,Action,Adapter,Enrollment},
        wire::{Frame,Host}},
    services::{terminal::Text, tree::Tree},
};
use core::fmt::Write;

const POOL: Pool = Pool {
    server: Host { mac: SERVICE_MAC, ip: [192,0,2,22] },
    client: Host { mac: CLIENT_MAC, ip: [192,0,2,21] },
};

const STAGE: u32 = 0x1000;
const SAVE: u32 = 0x2000;
const SAVED: u32 = 0x2001;
const DONE: u32 = 0x3000;
const FAIL: u32 = 0x4000;
const MAX: usize = MAIL_BYTES as usize;

fn send(to: u64, word: u32) -> Result<(),Error> {
    let end = ticks().saturating_add(100);
    loop {
        match call(SEND,to,word.into()) {
            RETRY if ticks()<end => yield_now(),
            0 => return Ok(()),
            _ => return Err(Error::Device),
        }
    }
}

fn recv(from: u64, end: u64) -> Result<u32,Error> {
    loop {
        match call(RECV,from,0) {
            RETRY if ticks()<end => park(10),
            value => return u32::try_from(value).map_err(|_|Error::Device),
        }
    }
}

fn publish(bytes:&[u8]) -> Result<(),Error> {
    if bytes.len()>MAX { return Err(Error::Invalid); }
    // SAFETY: this fixed RW/NX scratch is shared only by the two roles.
    // No Rust reference to it escapes and messages order ownership.
    for (i,&v) in bytes.iter().enumerate() {
        unsafe { (MAIL as *mut u8).add(i).write_volatile(v); }
    }
    Ok(())
}

fn take(out:&mut [u8]) -> Result<(),Error> {
    if out.is_empty() || out.len()>MAX { return Err(Error::Invalid); }
    // SAFETY: copy first, erase, then validate the private copy.
    for (i,v) in out.iter_mut().enumerate() {
        unsafe {
            let at = (MAIL as *mut u8).add(i);
            *v = at.read_volatile();
            at.write_volatile(0);
        }
    }
    Ok(())
}

struct Driver(Port);
impl Adapter for Driver {
    fn now(&self)->u64 { ticks() }
    fn idle(&mut self) { park(1); }
    fn receive(&mut self,frame:&mut Frame)->Result<Option<usize>,Error>{
        self.0.receive(frame).map_err(|_|Error::Device)
    }
    fn send(&mut self,frame:&[u8])->Result<(),Error>{
        self.0.send(frame).map_err(|_|Error::Device)
    }
    fn commit(&mut self,document:&[u8])->Result<(),Error>{
        publish(document)?;
        send(0,SAVE)?;
        send(0,document.len() as u32)?;
        if recv(0,ticks()+2100)?!=SAVED { return Err(Error::Device); }
        Ok(())
    }
    fn transition(&mut self,stage:Stage)->Result<(),Error>{
        send(0,STAGE + stage as u32)
    }
}

fn service(role:u32)->Result<paired::Receipt,Error>{
    let end=ticks()+1000;
    let input=recv(0,end)?;
    let mut credentials=Enrollment{pair:[0;32],local:[0;32]};
    for seed in [&mut credentials.pair,&mut credentials.local] {
        for word in seed.chunks_exact_mut(4){
            word.copy_from_slice(&recv(0,end)?.to_be_bytes());
        }
    }
    let mut payload=[0;MAX];
    let (mac,action)=match role{
        1=>{
            let bytes=payload.get_mut(..input as usize).ok_or(Error::Invalid)?;
            take(bytes)?;
            (CLIENT_MAC,Action::Upload(bytes))
        }
        2=>(SERVICE_MAC,Action::Download(input)),
        _=>return Err(Error::Invalid),
    };
    let mut device=Driver(Port::open(mac).ok_or(Error::Device)?);
    let status=paired::exchange(&mut device,POOL,credentials,action);
    keys::clear(&mut payload);
    status
}

fn describe(e:Error)->u32{
    match e{
        Error::Device=>1,Error::Invalid=>2,Error::Expired=>3,Error::Timeout=>4,Error::Closed=>5,
        Error::Discovery=>6,Error::Budget=>7,Error::Cancelled=>8,Error::Authentication=>9,
        Error::Uncertain=>14,Error::Transport(_)=>10,Error::Secure(_)=>11,Error::Policy(_)=>12,
    }
}

pub fn worker()->! {
    let Ok(role)=recv(0,u64::MAX) else { exit() };
    let result=service(role);
    // Also clear if a deadline interrupted a publisher during a copy.
    let _=publish(&[0;MAX]);
    let retired=call(LINK,0,0)==0 && call(WIRE,0,0)==DENIED;
    match result {
        Ok(r) if retired=>{
            let s=r.stats;
            let fields=[DONE,r.reference,r.elapsed,s.tx,s.rx,s.dropped,s.records,s.tcp.retries,
                s.tcp.out_of_order,s.tcp.duplicates,if r.alert==paired::UPLOAD {1}else{2}];
            for v in fields { if send(0,v).is_err(){ exit(); } }
        }
        Ok(_)=>{let _=send(0,FAIL+13);}
        Err(e)=>{let _=send(0,FAIL+describe(e));}
    }
    // A reply still queued when a worker exits would be revoked.
    let _=recv(0,ticks()+500);
    exit()
}

fn credentials()->[u32;16] {
    let mut words=[0;16];
    for word in &mut words {
        line(b"RAR-LAB:SEED");
        let deadline=ticks()+500;
        let mut bytes=[0;8];
        for byte in &mut bytes{*byte=read(deadline).filter(u8::is_ascii_hexdigit).unwrap();}
        assert_eq!(read(deadline),Some(b'\n'));
        *word=u32::from_str_radix(core::str::from_utf8(&bytes).unwrap(),16).unwrap();
        keys::clear(&mut bytes);
    }
    words
}

const START:&str="North pier walk\nRoute  ";
fn note(token:u32)->Text<MAX> {
    let mut text=Text::<MAX>::new();
    writeln!(&mut text,"{START}{token:08x}").unwrap();
    text.push("Meet by the jetty at nine.\nBring a flask and the red map.\n\nTide samples\n").unwrap();
    for i in 0..512u32 {
        let level=120+((i*37+token%93)%189);
        writeln!(&mut text,"Point {i:03}  Tide {level:03} cm").unwrap();
    }
    text
}

fn proof(tree:&Tree<'_>)->u32{
    let id=tree.resolve(0,"Journal/Field notes").unwrap();
    let data=tree.get(id).unwrap().data;
    let tag=core::str::from_utf8(data).unwrap().strip_prefix(START).unwrap().lines().next().unwrap();
    assert_eq!(tag.len(),8);
    let token=u32::from_str_radix(tag,16).unwrap();
    assert_eq!(data,note(token).as_str().as_bytes());
    let mut result=Text::<128>::new();
    write!(&mut result,"RAR-LINK:FILE={tag},{},",data.len()).unwrap();
    for byte in keys::digest(&[data]) { write!(&mut result,"{byte:02x}").unwrap(); }
    line(result.as_str().as_bytes());
    id
}

fn accept(tree:&mut Tree<'_>,folder:u32,size:usize)->Result<(),Error>{
    let mut private=[0;MAX];
    let bytes=private.get_mut(..size).ok_or(Error::Invalid)?;
    take(bytes)?;
    let value=core::str::from_utf8(bytes).map_err(|_|Error::Invalid)?;
    if !value.starts_with(START)||value.chars().any(|c|c.is_control()&&c!='\n'){
        return Err(Error::Invalid);
    }
    tree.create(folder,paired::TITLE,bytes).map_err(|_|Error::Device)?;
    storage::save(tree).map_err(|_|Error::Device)
}

pub fn journey(mode:u8,token:u32) {
    assert_eq!(call(WIRE,0,0),DENIED);
    assert_eq!(call(DISK,0,0),DENIED);
    let mut store=[0;65536];
    if mode==b'T' {
        let tree=storage::reopen_pair(&mut store);
        assert_eq!(tree.count(),2);
        proof(&tree);
        line(b"RAR-LINK:REOPENED");
        return;
    }
    let mut tree=Tree::fresh(&mut store).unwrap();
    let folder=tree.mkdir(0,"Journal").unwrap();
    storage::start_session().unwrap();
    storage::save(&tree).unwrap();
    let client=mode==b'L';
    let role=if client{1}else{2};
    let mut selected=None;
    let input=if client{
        let text=note(token);
        let id=tree.create(folder,paired::TITLE,text.as_str().as_bytes()).unwrap();
        storage::save(&tree).unwrap();
        selected=Some(id);
        text.as_str().len() as u32
    }else{token};
    line(b"RAR-LINK:PREPARED");
    let mut words=credentials();
    assert_eq!(call(LINK,role,0),0);
    assert_eq!(call(WIRE,0,0),DENIED);
    if let Some(id)=selected{publish(tree.get(id).unwrap().data).unwrap();}
    send(3,role as u32).unwrap();
    send(3,input).unwrap();
    for word in &mut words { send(3,*word).unwrap(); *word=0; }
    core::hint::black_box(&words);
    let deadline=ticks()+6100;
    let mut saved=client;
    loop{
        let message=recv(3,deadline).unwrap_or(FAIL+14);
        if message==SAVE&&!saved {
            let size=recv(3,deadline).unwrap() as usize;
            if accept(&mut tree,folder,size).is_err(){
                let _=send(3,0);
                line(b"RAR-LINK:UNCERTAIN");
                panic!();
            }
            saved=true;
            line(b"RAR-LINK:COMMITTED");
            send(3,SAVED).unwrap();
        }else if (STAGE..STAGE+16).contains(&message){
            let mut progress=Text::<32>::new();
            write!(&mut progress,"RAR-LINK:STAGE={}",message-STAGE).unwrap();
            line(progress.as_str().as_bytes());
        }else if message==DONE && saved {
            break;
        }else{
            let _=publish(&[0;MAX]);
            if message==FAIL+14 || (!client && saved) {
                line(b"RAR-LINK:UNCERTAIN");
            }else{
                let mut failure=Text::<48>::new();
                write!(&mut failure,"RAR-LINK:FAILED={message:08x}").unwrap();
                line(failure.as_str().as_bytes());
            }
            panic!();
        }
    }
    let mut record=Text::<160>::new();
    write!(&mut record,"RAR-LINK:RECEIPT={:08x}",recv(3,deadline).unwrap()).unwrap();
    for _ in 0..8{write!(&mut record,",{}",recv(3,deadline).unwrap()).unwrap();}
    assert_eq!(recv(3,deadline).unwrap() as u64,role);
    assert_eq!(call(LINK,0,0),DENIED);
    assert_eq!(call(LINK,role,0),DENIED);
    send(3,0).unwrap();
    line(record.as_str().as_bytes());
    storage::finish_session();
    let id=proof(&tree);
    let mut scratch=[0;32768];
    let w=crate::services::workspace::Workspace::new(1,tree,&mut scratch,id,false).unwrap();
    video::shared(&w,if client{paired::UPLOAD}else{paired::DOWNLOAD});
    line(b"RAR-LAB:SHARED");
    assert_eq!(read(ticks()+500),Some(b'Y'));
}
