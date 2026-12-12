//! User-mode document service and requestor. The fixed IPC window transfers
//! one snapshot. Payloads are copied before validation and never executed.
use crate::native::{abi::*,call,exit,line,read,ticks};
use crate::services::{save_gate::{receipt,Receipt,SaveGate},sha256::sha256,tree::{Tree,MAX},volume::{Block,Error,Sector,Volume}};

fn send(to:u64,word:u32){
    if call(SEND,to,word.into())!=0 {exit();}
}
fn receive(from:u64)->u32 {
    let end=ticks().saturating_add(2000);
    loop {
        let answer=call(RECV,from,0);
        let now=ticks();
        if now>=end {exit();}
        match answer {
            RETRY=>crate::native::park((end-now).min(20)),
            value=>return u32::try_from(value).unwrap(),
        }
    }
}

// A service waiting for its client has no request in flight. Do not
// convert a quiet desktop into a transport error. Peer death is final.
fn request()->u32{
    loop{
        match call(RECV,0,0){
            RETRY=>crate::native::park(250),
            DEAD=>exit(),
            word=>return u32::try_from(word).unwrap(),
        }
    }
}

fn outbox(bytes:&[u8]){
    assert!(bytes.len()<=EXCHANGE_SIZE as usize);
    // SAFETY: mapped solely in the two roles. No references into this
    // untrusted IPC page escape. Volatile avoids assumptions about a peer.
    for (i,&v) in bytes.iter().enumerate(){unsafe{(EXCHANGE as *mut u8).add(i).write_volatile(v);}}
}
fn inbox(bytes:&mut[u8]){
    assert!(bytes.len()<=EXCHANGE_SIZE as usize);
    for (i,v) in bytes.iter_mut().enumerate(){*v=unsafe{(EXCHANGE as *const u8).add(i).read_volatile()};}
}

#[cfg(target_arch="x86_64")]
mod ata {
    use super::*;
    use crate::pio::{Command,Device,Identity,Io,Register};
    pub struct Bus(usize);

    fn reg(op:u64,byte:u8)->Result<(),()> {
        if call(DISK,op,byte.into())==0 {Ok(())}else{Err(())}
    }

    impl Io for Bus {
        fn status(&mut self)->Result<u8,()>{u8::try_from(call(DISK,1,0)).map_err(|_|())}
        fn register(&mut self,r:Register,v:u8)->Result<(),()> {
            reg(match r {Register::Count=>2,Register::LbaLow=>3,Register::LbaMid=>4,
                         Register::LbaHigh=>5,Register::Head=>6},v)
        }
        fn command(&mut self,c:Command)->Result<(),()> {
            self.0=0;
            reg(7,match c {Command::Identify=>0xec,Command::Read=>0x20,Command::Write=>0x30,
                           Command::Flush=>0xe7})
        }
        fn read_word(&mut self)->Result<u16,()>{
            if self.0==0 {reg(8,0)?;}
            if self.0>=256 {return Err(());}
            // SAFETY: sole owner, sector transfer finished before first read.
            let value=unsafe{(SECTOR as *const u16).add(self.0).read_volatile()};
            self.0+=1;
            Ok(value)
        }
        fn write_word(&mut self,value:u16)->Result<(),()>{
            if self.0>=256 {return Err(());}
            // SAFETY: no device DMA to this page, 256 aligned words.
            unsafe{(SECTOR as *mut u16).add(self.0).write_volatile(value);}
            self.0+=1;
            if self.0==256 {reg(9,0)?;}
            Ok(())
        }
        fn yield_cpu(&mut self)->Result<(),()>{crate::native::yield_now();Ok(())}
    }

    pub struct Media(Device<Bus>);
    impl Media {
        pub fn open()->Result<Self,Error>{
            let mut identity=Identity{sectors:16384,serial:[b' ';20],model:[b' ';40]};
            let serial=b"RAR-LAB-DATA-01";
            let model=b"QEMU HARDDISK";
            identity.serial[..serial.len()].copy_from_slice(serial);
            identity.model[..model.len()].copy_from_slice(model);
            Device::identify(Bus(0),identity).map(Self).map_err(|_|Error::Io)
        }
    }
    impl Block for Media {
        fn read(&mut self,lba:u32,out:&mut Sector)->Result<(),Error>{
            *out=self.0.read512(lba).map_err(|_|Error::Io)?;
            Ok(())
        }
        fn write(&mut self,lba:u32,data:&Sector)->Result<(),Error>{
            self.0.write512(lba,data).map_err(|_|Error::Io)
        }
        fn flush(&mut self)->Result<(),Error>{self.0.flush().map_err(|_|Error::Io)}
    }
}

#[cfg(target_arch="aarch64")]
mod mmio {
    use super::*;
    pub struct Media;
    impl Media {
        pub fn open()->Result<Self,Error>{Ok(Self)}
        fn operation(&self,op:u64,lba:u32)->Result<(),Error>{
            let deadline=ticks().saturating_add(100);
            loop{
                match call(DISK,op,lba.into()){
                    0=>return Ok(()),
                    RETRY if ticks()<deadline=>crate::native::yield_now(),
                    _=>return Err(Error::Io),
                }
            }
        }
    }
    impl Block for Media {
        fn read(&mut self,lba:u32,out:&mut Sector)->Result<(),Error>{
            self.operation(0,lba)?;
            // SAFETY: fixed mapping exists only in this task, never DMA.
            unsafe{core::ptr::copy_nonoverlapping(SECTOR as *const u8,out.as_mut_ptr(),512);}
            Ok(())
        }
        fn write(&mut self,lba:u32,data:&Sector)->Result<(),Error>{
            unsafe{core::ptr::copy_nonoverlapping(data.as_ptr(),SECTOR as *mut u8,512);}
            self.operation(1,lba)
        }
        fn flush(&mut self)->Result<(),Error>{self.operation(2,0)}
    }
}
#[cfg(target_arch="aarch64")] use mmio::Media;
#[cfg(target_arch="x86_64")] use ata::Media;

#[cfg(rar_interrupted)]
#[path="recovery.rs"] pub mod recovery;
const CREATE:u32=1;
const MOUNT:u32=2;
const RECEIVED:u32=10;
const REOPEN:u32=4;
#[cfg(not(rar_compat))] const CONTINUE:u32=9;
const SAVE:u32=0x10000000;
const STOP:u32=3;

fn serve()->Result<(),Error>{
    let command=request();
    let mut seed=[0;32];
    inbox(&mut seed);
    let key=sha256(&seed).map_err(|_|Error::Invalid)?;
    let mut medium=Media::open()?;
    // This task owns its entire static scratch in its private address space.
    let scratch=unsafe{&mut *core::ptr::addr_of_mut!(STAGING)};
    #[cfg(rar_compat)]
    if matches!(command,DUAL|RESUME){
        return serve_two(command,medium,key,scratch);
    }
    #[cfg(rar_interrupted)]
    if command==recovery::RECOVER{
        return recovery::rescue(&mut medium,key,scratch);
    }
    #[cfg(rar_interrupted)]
    let operation=if command==recovery::INTERRUPT{CREATE}else{command};
    #[cfg(not(rar_interrupted))]
    let operation=command;
    let mut volume=match operation {
        CREATE=>{
            let vol=Volume::provision_lab(&mut medium,key)?;
            send(0,1);
            vol
        }
        #[cfg(not(rar_compat))]
        CONTINUE=>{
            let (vol,size)=Volume::mount(&mut medium,key,scratch)?;
            if vol.read_only()||vol.generation()<2{return Err(Error::ReadOnly);}
            outbox(&scratch[..size]);
            send(0,size as u32);
            vol
        }
        MOUNT|REOPEN|RECEIVED=>{
            let (vol,size)=Volume::mount(&mut medium,key,scratch)?;
            if vol.read_only() || (command==MOUNT&&vol.generation()!=2) ||
               (command==RECEIVED&&vol.generation()!=3) ||
               (command==REOPEN&&vol.generation()<4){return Err(Error::Corrupt);}
            outbox(&scratch[..size]);
            send(0,size as u32);
            if request()!=STOP{return Err(Error::Invalid);}
            return Ok(());
        }
        _=>return Err(Error::Invalid),
    };
    let mut transaction=volume.last_transaction();
    loop {
        let word=request();
        if word==STOP{return Ok(());}
        let size=word.checked_sub(SAVE).ok_or(Error::Invalid)? as usize;
        transaction=transaction.checked_add(1).ok_or(Error::Capacity)?;
        let bytes=scratch.get_mut(..size).ok_or(Error::Capacity)?;
        inbox(bytes);
        let tree=Tree::open(bytes,size).map_err(|_|Error::Corrupt)?;
        #[cfg(rar_interrupted)]
        if command==recovery::INTERRUPT && transaction==3{
            crate::services::interruption::interrupt(&mut volume,&mut medium,&tree)?;
            return Err(Error::Uncertain);
        }
        volume.commit(&mut medium,&tree,transaction)?;
        send(0,size as u32);
    }
}

pub fn service()->! {
    // Stay alive after publishing the last response. Exit revokes mailboxes.
    if let Err(failure)=serve() {
        send(0,match failure{
            Error::Io=>0x80000001, Error::Stale=>0x80000002, Error::Uncertain=>0x80000003,
            Error::Corrupt=>0x80000004,_=>0x80000005,
        });
        let _=request();
    }
    exit()
}

static mut STAGING:[u8;MAX]=[0;MAX];

pub fn save(t:&Tree<'_>)->Result<(),FileError>{save_as(t,SAVE)}
static SAVES:SaveGate=SaveGate::new();
fn save_as(t:&Tree<'_>,which:u32)->Result<(),FileError>{
    SAVES.submit(||save_once(t,which,u64::MAX))
}
/// A pairing lease cannot be extended by waiting for a storage reply.
pub fn save_before(t:&Tree<'_>,until:u64)->Result<(),FileError>{
    SAVES.submit(||save_once(t,SAVE,until))
}
fn save_once(t:&Tree<'_>,which:u32,until:u64)->Result<(),FileError>{
    let snapshot=t.snapshot();
    outbox(snapshot);
    if ticks()>=until || call(SEND,1,u64::from(which)+snapshot.len()as u64)!=0{return Err(FileError::Uncertain);}
    acknowledge(snapshot.len(),until)
}
fn acknowledge(expected:usize,until:u64)->Result<(),FileError>{
    let end=ticks().saturating_add(2000).min(until);
    loop{
        let answer=call(RECV,1,0);
        match receipt(expected,(answer!=RETRY).then_some(answer),ticks(),end){
            Ok(Receipt::Park(delay))=>crate::native::park(delay),
            Ok(Receipt::Published)=>return Ok(()),
            Err(_)=>{
                line(match answer{
                    0x80000001=>b"RAR-BLOCK:IO",
                    0x80000002=>b"RAR-BLOCK:STALE",
                    0x80000003=>b"RAR-BLOCK:UNCERTAIN",
                    0x80000004=>b"RAR-BLOCK:CORRUPT",
                    0x80000005=>b"RAR-BLOCK:INVALID",
                    _=>b"RAR-BLOCK:LOST",
                });
                return Err(FileError::Uncertain);
            }
        }
    }
}

/// Independent lab user journey. The second guest knows no old in-memory
/// state and receives a new serial challenge and the same public volume seed.
pub fn journey(mode:u8,challenge:&[u8]) {
    assert_eq!(call(DISK,0,0),DENIED);
    exchange_fixture().unwrap();
    // Separate static object in each task's own address space. Called once.
    let storage=unsafe{&mut *core::ptr::addr_of_mut!(STAGING)};
    if mode==b'P' {
        send(1,CREATE);
        assert_eq!(receive(1),1);
        let mut t=Tree::fresh(storage).unwrap();
        let docs=t.mkdir(0,"Documents").unwrap();
        let plan=t.create(docs,"Outline",b"Planning session").unwrap();
        let draft=t.create(docs,"Draft",b"").unwrap();
        save(&t).unwrap();
        line(b"RAR-DATA:COMMIT-1");
        let archive=t.mkdir(0,"Archive").unwrap();
        let copy=t.copy(plan,archive,"Prior").unwrap();
        t.trash(copy).unwrap();
        t.restore(copy).unwrap();
        t.rename(draft,docs,"Session").unwrap();
        let value=[b'x';16384];
        t.write(plan,1,&value).unwrap();
        let mut editing=[0;65536];
        let mut w=Workspace::new(1,t,&mut editing,draft,false).unwrap();
        let start=ticks();
        w.commit_text(1,TOUCH,core::str::from_utf8(challenge).unwrap(),start).unwrap();
        assert!(!w.autosave(start,save).unwrap());
        loop {
            let now=ticks();
            assert!(now-start<500);
            if w.autosave(now,save).unwrap(){break;}
            crate::native::park(1);
        }
        assert!(!w.dirty());
        line(b"RAR-DATA:AUTOSAVED");
        line(b"RAR-DATA:COMMIT-2");
    } else {
        assert_eq!(mode,b'R');
        send(1,MOUNT);
        let size=receive(1) as usize;
        assert!(size>16384 && size<=MAX);
        inbox(&mut storage[..size]);
        let t=Tree::open(storage,size).unwrap();
        assert_eq!(t.count(),5);
        assert_eq!(t.get(t.resolve(ROOT,"Archive/Prior").unwrap()).unwrap().data,b"Planning session");
        assert_eq!(t.get(t.resolve(ROOT,"Documents/Outline").unwrap()).unwrap().data,&[b'x';16384]);
        let loaded=t.get(t.resolve(ROOT,"Documents/Session").unwrap()).unwrap();
        assert_eq!(loaded.version,3);
        let value=loaded.data;
        assert!(value.len()==8 && value.iter().all(u8::is_ascii_hexdigit));
        let mut proof=*b"RAR-DATA:PRIOR=00000000";
        proof[15..].copy_from_slice(value);
        line(&proof);
    }
    send(1,STOP);
}
use crate::services::{display::TOUCH, workspace::Workspace,tree::{ROOT,Error as FileError}};

fn exchange_fixture()->Result<(),FileError>{
    let mut seed=[0;32];
    for i in 0..4 {
        let mut trigger=*b"RAR-LAB:VOLUME-0";
        trigger[15]+=i as u8;
        line(&trigger);
        let deadline=ticks()+500;
        for v in &mut seed[8*i..8*i+8] {
            *v=read(deadline).filter(u8::is_ascii_hexdigit).ok_or(FileError::Uncertain)?;
        }
        if read(deadline)!=Some(b'\n'){return Err(FileError::Uncertain);}
    }
    outbox(&seed);
    Ok(())
}

pub fn start_session()->Result<(),FileError>{
    SAVES.submit(||{
        exchange_fixture()?;
        if call(SEND,1,CREATE.into())!=0{return Err(FileError::Uncertain);}
        acknowledge(1,u64::MAX)
    })
}
pub fn finish_session(){send(1,STOP);}

#[cfg(not(rar_compat))]
pub fn continue_session(storage:&mut[u8])->Tree<'_>{
    exchange_fixture().unwrap();
    send(1,CONTINUE);
    let len=receive(1)as usize;
    assert!((16..=storage.len()).contains(&len));
    inbox(&mut storage[..len]);
    Tree::open(storage,len).unwrap()
}

pub fn reopen(storage:&mut[u8])->Tree<'_>{
    reopen_with(storage,REOPEN)
}
pub fn reopen_pair(storage:&mut[u8],received:bool)->Tree<'_>{
    reopen_with(storage,if received{RECEIVED}else{MOUNT})
}
fn reopen_with(storage:&mut[u8],command:u32)->Tree<'_>{
    exchange_fixture().unwrap();
    send(1,command);
    let len=receive(1)as usize;
    assert!((16..=storage.len()).contains(&len));
    inbox(&mut storage[..len]);
    send(1,STOP);
    Tree::open(storage,len).unwrap()
}

#[cfg(rar_compat)] const DUAL:u32=5;
#[cfg(rar_compat)] const RESUME:u32=6;
#[cfg(rar_compat)] const PRIVATE:u32=0x20000000;

#[cfg(rar_compat)]
fn serve_two(command:u32,mut medium:Media,key:[u8;32],scratch:&mut[u8])->Result<(),Error>{
    use crate::services::partition::Area;
    let (mut docs,mut apps)=if command==DUAL{
        let docs=Area::Documents.provision(&mut medium,key)?;
        let apps=Area::Apps.provision(&mut medium,key)?;
        send(0,1);
        (docs,apps)
    }else{
        let (docs,n)=Area::Documents.mount(&mut medium,key,scratch)?;
        outbox(&scratch[..n]); send(0,n as u32);
        if request()!=RESUME{return Err(Error::Invalid);}
        let (apps,n)=Area::Apps.mount(&mut medium,key,scratch)?;
        outbox(&scratch[..n]); send(0,n as u32);
        (docs,apps)
    };
    loop {
        let word=request();
        if word==STOP{return Ok(());}
        let volume=match word&0xf0000000 {
            SAVE=>&mut docs, PRIVATE=>&mut apps, _=>return Err(Error::Invalid),
        };
        let size=(word&0x0fffffff)as usize;
        let bytes=scratch.get_mut(..size).ok_or(Error::Capacity)?;
        inbox(bytes);
        let tree=Tree::open(bytes,size).map_err(|_|Error::Corrupt)?;
        volume.commit(&mut medium,&tree)?;
        send(0,size as u32);
    }
}

#[cfg(rar_compat)]
pub fn private(t:&Tree<'_>)->crate::contract::types::Result<()>{
    save_as(t,PRIVATE).map_err(|_|crate::contract::types::Error::Uncertain)
}

/// Slot 0 has a private staging array, distinct from slot 1's array.
/// Lend it only within the selected entry case, once per boot.
#[cfg(rar_compat)]
pub fn volumes(resume:bool,run:impl FnOnce(&mut[u8],usize,&mut[u8],usize)){
    use core::sync::atomic::{AtomicBool,Ordering};
    static USED:AtomicBool=AtomicBool::new(false);
    assert!(!USED.swap(true,Ordering::AcqRel));
    exchange_fixture().unwrap();
    // SAFETY: entry cases are exclusive, no references escape to another
    // case, no threads and the slot never restarts. The two slices cannot
    // alias. Neither is mapped into the optional service.
    let storage=unsafe{&mut *core::ptr::addr_of_mut!(STAGING)};
    let (docs,apps)=storage.split_at_mut(MAX/2);
    let (size,n)=if resume{
        let open=|slot:&mut[u8]|{
            send(1,RESUME);
            let len=receive(1)as usize;
            assert!((16..=slot.len()).contains(&len));
            inbox(&mut slot[..len]);
            len
        };
        (open(docs),open(apps))
    }else{
        send(1,DUAL);assert_eq!(receive(1),1);
        (0,0)
    };
    run(docs,size,apps,n);
    finish_session();
}
