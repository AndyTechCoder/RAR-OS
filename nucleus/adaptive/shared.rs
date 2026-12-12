//! Mechanisms common to the ARM64 and x86-64 lab profiles.
//! One processor, one generation per task and no caller-provided addresses.
#![forbid(unsafe_code)]
#[path="../../sdk/adaptive/abi.rs"]
pub mod abi;
#[path="../../core/adaptive/elf.rs"]
pub mod elf;
#[cfg(any(test,target_arch="x86_64"))] #[path="ata_policy.rs"] pub mod ata_policy;
#[cfg(any(test,target_arch="aarch64"))] #[path="completion.rs"] pub mod completion;
#[path="wire_gate.rs"] pub mod wire_gate;
#[cfg(rar_seat)] #[path="../../sdk/adaptive/report.rs"] pub mod report;
#[cfg(rar_seat)] #[path="seat_gate.rs"] pub mod seat_gate;
#[cfg(rar_seat)] #[path="keymap.rs"] pub mod keymap;
#[cfg(all(rar_seat,any(test,target_arch="aarch64")))] #[path="virt_reports.rs"] pub mod virt_reports;
#[cfg(all(rar_seat,any(test,target_arch="aarch64")))] #[path="virt_seat.rs"] pub mod virt_seat;
#[cfg(all(rar_seat,any(test,target_arch="x86_64")))] #[path="ps2.rs"] pub mod ps2;
use abi::*;

pub const APP_SLOT:usize=4;
pub const PAD_SLOT:usize=APP_SLOT+cfg!(rar_compat) as usize;
pub const TASKS:usize=PAD_SLOT+cfg!(rar_pad) as usize;
#[cfg(rar_pad)]
const _:()=assert!(CALCULATOR==PAD_SLOT as u64 && TASKS<=8);
fn app(id:u64)->bool{
    (cfg!(rar_compat)&&id==APP_SLOT as u64)||(cfg!(rar_pad)&&id==PAD_SLOT as u64)
}
pub fn application_peer(from:usize,to:u64)->bool{
    (from==0&&app(to))||(to==0&&app(from as u64))
}

/// The loader and return gate share one selection. The supervisor sees
/// only statically linked RAR executables, never an installed application.
pub struct Images<'a>{
    bytes:[&'a[u8];TASKS],
    plans:[elf::Image;TASKS],
}
impl<'a> Images<'a>{
    pub fn parse(workspace:&'a[u8],worker:Option<&'a[u8]>,pad:Option<&'a[u8]>,machine:u16)->Result<Self,elf::Error>{
        let primary=elf::parse(workspace,machine)?;
        let mut bytes=[workspace;TASKS];
        let mut plans=[primary;TASKS];
        if worker.is_some()!=cfg!(rar_compat) || pad.is_some()!=cfg!(rar_pad)
            || worker.is_some() && worker==pad {return Err(elf::Error::Unsupported);}
        for (slot,source) in [(APP_SLOT,worker),(PAD_SLOT,pad)]{
            if let Some(data)=source{
                if data==workspace{return Err(elf::Error::Unsupported);}
                *plans.get_mut(slot).ok_or(elf::Error::Bounds)?=elf::parse(data,machine)?;
                *bytes.get_mut(slot).ok_or(elf::Error::Bounds)?=data;
            }
        }
        Ok(Self{bytes,plans})
    }
    pub fn task(&self,id:usize)->(&'a[u8],&elf::Image){(self.bytes[id],&self.plans[id])}
    #[cfg(any(target_arch="aarch64",test))]
    pub fn arm_frame(&self,id:usize,pc:u64,sp:u64)->bool{
        pc%4==0 && self.executable(id,pc) && self.executable(id,pc.saturating_add(3))
            && (STACK..=TOP).contains(&sp) && sp%16==0
    }
    #[cfg(any(target_arch="x86_64",test))]
    pub fn x86_frame(&self,id:usize,pc:u64,sp:u64,selectors:[u64;4])->bool{
        self.executable(id,pc) && (STACK..=TOP).contains(&sp)
            && selectors.iter().all(|s|matches!(s,0|0x1b|0x23))
    }
    pub fn executable(&self,id:usize,address:u64)->bool{
        self.plans.get(id).is_some_and(|image|image.executable(address))
    }
}
pub const STRIDE: u64 = 8 * 1024 * 1024;
pub const IMAGE: u64 = 0x100000;
pub const USER_STACK: u64 = 0x300000;
pub const KERNEL_STACK: u64 = 0x610000;
pub const KERNEL_TOP: u64 = 0x630000;
pub const SHARED: u64 = 0x640000;
pub const BUFFER: u64 = 0x740000;

pub trait Board {
    fn input(&mut self) -> Option<u8>;
    fn output(&mut self, value: u8);
    fn display(&self) -> u64;
    fn mode(&mut self, width:u32)->u64;
    fn disk(&mut self, _a:u64, _b:u64) -> u64 { DENIED }
    fn wire(&mut self,_command:wire_gate::Command)->Option<u64>{None}
    #[cfg(rar_seat)]
    fn start_seat(&mut self)->bool{false}
    #[cfg(rar_seat)]
    fn poll_seat(&mut self,_now:u64,_events:&mut seat_gate::Batch)->Option<()>{None}
    #[cfg(rar_seat)]
    fn seat_current(&mut self,_now:u64)->bool{false}
    #[cfg(rar_seat)]
    fn stop_seat(&mut self){}
    fn disconnect(&mut self){}
}

#[derive(Clone,Copy)]
struct Mailbox {
    words: [u32;4],
    first: usize,
    count: usize,
}

impl Mailbox {
    const EMPTY: Self = Self { words:[0;4], first:0, count:0 };

    fn send(&mut self, value:u64) -> u64 {
        let Ok(value) = u32::try_from(value) else { return DENIED; };
        if self.count == self.words.len() { return RETRY; }
        self.words[(self.first + self.count) % self.words.len()] = value;
        self.count += 1;
        0
    }

    fn receive(&mut self) -> u64 {
        if self.count == 0 { return RETRY; }
        let value = core::mem::take(&mut self.words[self.first]);
        self.first = (self.first + 1) % self.words.len();
        self.count -= 1;
        u64::from(value)
    }
}

pub struct Scheduler {
    pub current: usize,
    live: u8,
    queues: [[Mailbox; TASKS]; TASKS],
    #[cfg(rar_pad)]
    native_closed:bool,
    preemptions: [u64; TASKS],
    #[cfg(any(rar_compat,rar_pad))]
    samples:[u64;TASKS],
    ticks: u64,
    idle:u64,
    wake:[u64;TASKS],
    remaining: u32,
    link:wire_gate::Gate,
    #[cfg(rar_seat)] seat:seat_gate::Gate,
}

impl Scheduler {
    pub const fn new() -> Self {
        Self {
            current:0, live:(1 << TASKS) - 1, queues:[[Mailbox::EMPTY; TASKS]; TASKS],
            #[cfg(any(rar_compat,rar_pad))]
            samples:[0;TASKS],
            #[cfg(rar_pad)]
            native_closed:false,
            preemptions:[0;TASKS], ticks:0, idle:0, wake:[0;TASKS], remaining:4096,link:wire_gate::Gate::new(),
            #[cfg(rar_seat)] seat:seat_gate::Gate::new(),
        }
    }

    #[cfg(any(rar_compat,rar_pad))]
    pub fn sample(&mut self,sp:u64){
        if (STACK..=TOP).contains(&sp)&&(self.current==0||app(self.current as u64)){
            let high=&mut self.samples[self.current];
            *high=(*high).max(TOP-sp);
        }
    }
    pub fn retire(&mut self) {
        let id=self.current;
        self.live &= !(1 << id);
        self.wake.fill(0);
        self.queues[id] = [Mailbox::EMPTY; TASKS];
        for row in &mut self.queues { row[id] = Mailbox::EMPTY; }
    }

    pub fn interrupt(&mut self) {
        self.ticks = self.ticks.saturating_add(1);
        let n=&mut self.preemptions[self.current];
        *n=n.saturating_add(1);
    }

    pub fn idle_tick(&mut self){
        self.ticks=self.ticks.saturating_add(1);
        self.idle=self.idle.saturating_add(1);
    }
    pub fn running(&self)->bool{self.live!=0}
    pub fn alive(&self,id:usize)->bool{id<TASKS && self.live&(1<<id)!=0}
    pub fn next(&mut self) -> Option<usize> {
        for _ in 0..TASKS {
            self.current = (self.current + 1) % TASKS;
            if self.alive(self.current) && self.wake[self.current]<=self.ticks { return Some(self.current); }
        }
        None
    }

    pub fn reconcile(&mut self,io:&mut impl Board){
        self.link.reconcile(self.live,self.ticks,io);
        #[cfg(rar_seat)] self.seat.reconcile(self.live,self.ticks,io);
    }
    pub fn call(&mut self, op:u64, a:u64, b:u64, io:&mut impl Board) -> u64 {
        self.reconcile(io);
        let from = self.current;
        match op {
            YIELD => 0,
            TICKS => self.ticks,
            IDLE if from==0 && a==0 && b==0=>self.idle,
            PARK if (1..=250).contains(&a)&&b==0=>{
                if self.queues.iter().all(|row|row[from].count==0){
                    self.wake[from]=self.ticks.saturating_add(a);
                }
                0
            }
            PREEMPTIONS => self.preemptions[from],
            #[cfg(any(rar_compat,rar_pad))]
            STACK_SAMPLE if from==0&&(a==0||app(a))&&b==0=>self.samples[a as usize],
            // Only the workspace can abandon its dedicated client pair.
            // No target selection, process termination or reassignment.
            #[cfg(rar_pad)]
            CLOSE_NATIVE if from==0 && a==CALCULATOR && b==0=>{
                if !self.native_closed{
                    self.native_closed=true;
                    self.queues[0][PAD_SLOT]=Mailbox::EMPTY;
                    self.queues[PAD_SLOT][0]=Mailbox::EMPTY;
                    self.wake[PAD_SLOT]=0;
                }
                0
            }
            LIVE if from == 0 => u64::from(self.live),
            EXIT => { self.retire(); 0 }
            SEND | RECV if matches!((from,a), (0,1|3)|(1|3,0)) || application_peer(from,a) => {
                let to=a as usize;
                #[cfg(rar_pad)]
                if self.native_closed && (from==PAD_SLOT||to==PAD_SLOT){return DEAD;}
                if self.live & (1<<to) == 0 {return DEAD;}
                if op == SEND {
                    let result=self.queues[from][to].send(b);
                    if result==0 {self.wake[to]=0;}
                    result
                }
                else { self.queues[to][from].receive() }
            }
            INPUT if from==0 => io.input().map(u64::from).unwrap_or(RETRY),
            OUTPUT if from==0 && self.remaining>0 && matches!(a,10|32..=126) => {
                self.remaining -= 1;
                io.output(a as u8);
                0
            }
            DISPLAY if from==0 => io.display(),
            #[cfg(rar_seat)]
            SEAT if from==0 && self.alive(0) => self.seat.call(a,b,self.ticks,io),
            #[cfg(rar_seat)]
            MODE if from==0 => self.seat.mode(a,b,io),
            #[cfg(not(rar_seat))]
            MODE if from==0 && matches!(a,320|640) && b==0 => io.mode(a as u32),
            DISK if from==1 => io.disk(a,b),
            LINK if matches!(from,0|3)&&a==0&&b==0=>self.link.close(io),
            LINK if from==0&&self.live&9==9&&b==0=>self.link.grant(a,self.ticks),
            WIRE if from==3=>self.link.operate(a,b,io),
            _ => DENIED,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Probe(u32);
    impl Board for Probe {
        fn input(&mut self)->Option<u8> { self.0+=1; Some(10) }
        fn output(&mut self,_:u8){self.0+=1;}
        fn display(&self)->u64{640}
        fn mode(&mut self,w:u32)->u64{w.into()}
        fn disk(&mut self,_:u64,_:u64)->u64{42}
    }
    #[test]
    fn program_selection_and_independent_return_gate(){
        let workspace=elf::tests::file();
        let mut other=workspace.clone();
        let start=elf::BASE+2*elf::PAGE;
        for offset in [24,80]{
            other[offset..offset+8].copy_from_slice(&start.to_le_bytes());
        }
        let mut independent=workspace.clone();
        let native=elf::BASE+4*elf::PAGE;
        for offset in [24,80]{independent[offset..offset+8].copy_from_slice(&native.to_le_bytes());}
        let worker=cfg!(rar_compat).then_some(&other[..]);
        let pad=cfg!(rar_pad).then_some(&independent[..]);
        for invalid in [Some(&workspace[..]),Some(&other[..120])]{
            assert!(Images::parse(&workspace,worker,invalid,183).is_err());
        }
        assert!(Images::parse(&workspace,Some(&other),Some(&other),183).is_err());
        assert!(Images::parse(&workspace,Some(&workspace),pad,183).is_err());
        assert!(Images::parse(&workspace,Some(&other[..120]),pad,183).is_err());
        assert!(Images::parse(&workspace,worker,pad,62).is_err());
        for has_compat in [false,true]{
            for has_pad in [false,true]{
                let result=Images::parse(&workspace,has_compat.then_some(&other[..]),
                                         has_pad.then_some(&independent[..]),183);
                assert_eq!(result.is_ok(),has_compat==cfg!(rar_compat)&&has_pad==cfg!(rar_pad));
            }
        }
        let selected=Images::parse(&workspace,worker,pad,183).unwrap();
        for id in 0..TASKS{
            let (source,image)=selected.task(id);
            let compat=cfg!(rar_compat)&&id==APP_SLOT;
            let is_pad=cfg!(rar_pad)&&id==PAD_SLOT;
            assert_eq!(source,if compat{&other}else if is_pad{&independent}else{&workspace});
            assert_eq!(selected.executable(id,elf::BASE),!compat&&!is_pad);
            assert_eq!(selected.executable(id,start),compat);
            assert_eq!(selected.executable(id,native),is_pad);
            assert!(selected.arm_frame(id,image.entry+60,TOP));
            assert!(!selected.arm_frame(id,image.entry+61,TOP));
            assert!(!selected.arm_frame(id,image.entry,TOP+16));
            assert!(!selected.arm_frame(id,image.entry,TOP-1));
            assert!(selected.x86_frame(id,image.entry+63,STACK,[0,0x1b,0x23,0]));
            assert!(!selected.x86_frame(id,image.entry+64,STACK,[0;4]));
            assert!(!selected.x86_frame(id,image.entry,STACK,[0,0,0,8]));
            assert!(!selected.x86_frame(id,image.entry,STACK-1,[0;4]));
            assert!(selected.executable(id,image.entry+63));
            assert!(!selected.executable(id,image.entry+64));
        }
        assert!(!selected.executable(TASKS,elf::BASE));
        assert!(!selected.executable(usize::MAX,start));
        other[96]=3;
        assert_eq!(elf::parse(&other,183),Err(elf::Error::Entry));
    }
    #[test]
    #[cfg(any(rar_compat,rar_pad))]
    fn sample_is_a_read_only_shell_diagnostic(){
        let mut s=Scheduler::new();let mut board=Probe(0);
        s.sample(TOP-128);
        s.sample(TOP+1);s.sample(STACK-1);
        assert_eq!(s.call(STACK_SAMPLE,0,0,&mut board),128);
        for id in 1..TASKS{
            s.current=id;
            s.sample(TOP-2048-id as u64);
            s.sample(TOP-128);
            for target in [0,4,5]{assert_eq!(s.call(STACK_SAMPLE,target,0,&mut board),DENIED);}
        }
        s.retire();s.current=0;
        for i in APP_SLOT..TASKS{
            assert_eq!(s.call(STACK_SAMPLE,i as u64,0,&mut board),2048+i as u64);
        }
        for other in [1,2,3,TASKS as u64,u64::MAX]{assert_eq!(s.call(STACK_SAMPLE,other,0,&mut board),DENIED);}
        assert_eq!(s.call(STACK_SAMPLE,0,1,&mut board),DENIED);
        assert_eq!(board.0,0);
    }

    #[cfg(rar_pad)]
    #[test]
    fn abandoned_client_cannot_keep_the_shell_awake(){
        let mut io=Probe(0);
        let mut s=Scheduler::new();
        for id in 0..TASKS{
            s.current=id;
            for target in [0,1,2,3,4,5,6,u64::MAX]{
                if id==0 && target==CALCULATOR{continue;}
                assert_eq!(s.call(CLOSE_NATIVE,target,0,&mut io),DENIED);
            }
        }
        s.current=0;
        assert_eq!(s.call(CLOSE_NATIVE,CALCULATOR,1,&mut io),DENIED);
        assert_eq!(s.call(SEND,CALCULATOR,513,&mut io),0);
        assert_eq!(s.call(SEND,1,96,&mut io),0);
        s.current=PAD_SLOT;
        for value in [127,128,129,130]{assert_eq!(s.call(SEND,0,value,&mut io),0);}
        s.current=0;
        assert_eq!(s.call(PARK,40,0,&mut io),0);
        assert_eq!(s.wake[0],0);
        for _ in 0..2{assert_eq!(s.call(CLOSE_NATIVE,CALCULATOR,0,&mut io),0);}
        assert!(s.alive(PAD_SLOT));
        assert_eq!(s.call(PARK,40,0,&mut io),0);
        assert_eq!(s.wake[0],40);
        for (from,to) in [(0,PAD_SLOT),(PAD_SLOT,0)]{
            assert_eq!(s.queues[from][to].words,[0;4]);
            s.current=from;
            for op in [RECV,SEND]{assert_eq!(s.call(op,to as u64,0,&mut io),DEAD);}
        }
        assert_eq!(s.wake[0],40);
        s.current=1;
        assert_eq!(s.call(RECV,0,0,&mut io),96);
        assert_eq!(s.call(SEND,0,171,&mut io),0);
        assert_eq!(s.wake[0],0);
        #[cfg(rar_compat)]
        {
            s.current=APP_SLOT;
            assert_eq!(s.call(SEND,0,994,&mut io),0);
        }
    }

    #[test]
    fn optional_channel_owner_wakeup_and_purge(){
        let mut io=Probe(0);
        for id in 0..TASKS{
            for op in [SEND,RECV]{
                for target in [0,1,2,3,4,5,6,u64::MAX] {
                    let mut s=Scheduler::new();
                    s.current=id;
                    let expected=matches!((id,target),(0,1|3)|(1|3,0))
                        || (id==0&&(4..TASKS as u64).contains(&target))
                        || (id>=4&&target==0);
                    let status=s.call(op,target,0,&mut io);
                    assert_eq!(status,if !expected{DENIED}else if op==SEND{0}else{RETRY},
                               "from {id} to {target}, op {op}");
                }
            }
        }
        for endpoint in APP_SLOT..TASKS{
            for owner in [0,endpoint]{
                let mut s=Scheduler::new();
                s.current=endpoint;
                for op in [INPUT,OUTPUT,DISPLAY,MODE,LIVE,IDLE,DISK,LINK,WIRE]{
                    assert_eq!(s.call(op,0,0,&mut io),DENIED);
                }
                assert_eq!(s.call(PARK,99,0,&mut io),0);
                assert_eq!(s.wake[endpoint],99);
                s.current=0;
                for n in 0..4 { assert_eq!(s.call(SEND,endpoint as u64,n,&mut io),0); }
                assert_eq!(s.call(SEND,endpoint as u64,4,&mut io),RETRY);
                assert_eq!(s.wake[endpoint],0);
                s.current=endpoint;
                assert_eq!(s.call(RECV,0,0,&mut io),0);
                assert_eq!(s.call(SEND,0,5,&mut io),0);
                s.current=owner;
                s.retire();
                assert!(!s.alive(owner));
                assert!(!s.alive(usize::MAX));
                s.current=endpoint-owner;
                assert!(s.alive(s.current));
                for op in [SEND,RECV]{assert_eq!(s.call(op,owner as u64,0,&mut io),DEAD);}
                assert!(s.queues.iter().flatten().all(|q|q.count==0&&q.words==[0;4]));
            }
        }
        assert_eq!(io.0,0);
    }

    #[test]
    fn bounded_channels_revocation_and_preemption() {
        let mut io=Probe(0);
        let mut s=Scheduler::new();
        assert_eq!(s.call(SEND,1,1<<32,&mut io),DENIED);
        assert_eq!(s.call(SEND,u64::MAX,0,&mut io),DENIED);
        for n in 0..4 {assert_eq!(s.call(SEND,1,n,&mut io),0);}
        assert_eq!(s.call(SEND,1,5,&mut io),RETRY);
        s.interrupt();
        assert_eq!(s.next(),Some(1));
        assert_eq!(s.call(PREEMPTIONS,0,0,&mut io),0);
        for n in 0..3 {assert_eq!(s.call(RECV,0,0,&mut io),n);}
        assert_eq!(s.call(SEND,0,55,&mut io),0);
        s.retire();
        for n in (2..TASKS).chain([0]) {assert_eq!(s.next(),Some(n));}
        assert_eq!(s.call(PREEMPTIONS,0,0,&mut io),1);
        assert_eq!(s.call(SEND,1,0,&mut io),DEAD);
        assert_eq!(s.call(RECV,1,0,&mut io),DEAD);
        for _ in 1..TASKS {s.retire(); s.next();}
        assert_eq!(s.next(),None);
    }
    #[test]
    fn park_race_early_wake_and_idle_accounting(){
        let mut io=Probe(0);
        let mut s=Scheduler::new();
        for delay in [0,251,u64::MAX] {assert_eq!(s.call(PARK,delay,0,&mut io),DENIED);}
        for i in 0..TASKS as u64 {
            assert_eq!(s.call(PARK,2+i,0,&mut io),0);
            s.next();
        }
        assert!(s.running());
        assert_eq!(s.next(),None);
        s.idle_tick();
        assert_eq!(s.next(),None);
        s.idle_tick();
        assert_eq!(s.next(),Some(0));
        assert_eq!(s.call(IDLE,0,0,&mut io),2);
        assert_eq!(s.call(PREEMPTIONS,0,0,&mut io),0);
        assert_eq!(s.call(SEND,3,7,&mut io),0);
        assert_eq!(s.next(),Some(3));
        assert_eq!(s.call(IDLE,0,0,&mut io),DENIED);
        assert_eq!(s.call(PARK,5,0,&mut io),0);
        assert_eq!(s.next(),Some(0));
        assert_eq!(s.next(),Some(3));
        assert_eq!(s.call(RECV,0,0,&mut io),7);
    }

    #[test]
    fn no_ambient_io() {
        let mut io=Probe(0);
        let mut s=Scheduler::new();
        assert_eq!(s.call(MODE,320,0,&mut io),320);
        assert_eq!(s.call(MODE,0x100000280,0,&mut io),DENIED);
        assert_eq!(s.call(MODE,640,1,&mut io),DENIED);
        for _ in 1..TASKS {
            s.next();
            assert_eq!(s.call(MODE,640,0,&mut io),DENIED);
            for op in [INPUT,OUTPUT,DISPLAY,LIVE,999] {
                assert_eq!(s.call(op,65,0,&mut io),DENIED);
            }
            assert_eq!(s.call(SEND,2,40,&mut io),DENIED);
            assert_eq!(s.call(DISK,0,0,&mut io),if s.current==1 {42} else {DENIED});
        }
        assert_eq!(io.0,0);
        s.next();
        assert_eq!(s.call(DISK,0,0,&mut io),DENIED);
        for _ in 0..4096 { assert_eq!(s.call(OUTPUT,65,0,&mut io),0); }
        assert_eq!(s.call(OUTPUT,65,0,&mut io),DENIED);
        assert_eq!(io.0,4096);
    }
}

#[cfg(test)]
mod wire_tests{
    use super::*;
    use super::wire_gate::Command;
    #[derive(Default)]
    struct Io{starts:u8,stops:u8,requests:u32}
    impl Board for Io{
        fn input(&mut self)->Option<u8>{None}
        fn output(&mut self,_:u8){}
        fn display(&self)->u64{0}
        fn mode(&mut self,_:u32)->u64{0}
        fn wire(&mut self,command:Command)->Option<u64>{
            match command{
                Command::Start(CLIENT_MAC)=>self.starts+=1,
                Command::Start(_)=>return None,
                _=>self.requests+=1,
            }
            Some(0)
        }
        fn disconnect(&mut self){self.stops+=1;}
    }
    #[test]
    fn wire_is_exclusive_single_use_and_closes_on_either_death(){
        for owner in [0,3]{
            let mut s=Scheduler::new();
            let mut io=Io::default();
            for id in 0..4{
                s.current=id;
                assert_eq!(s.call(WIRE,0,0,&mut io),DENIED);
                if id!=0{assert_eq!(s.call(LINK,1,0,&mut io),DENIED);}
            }
            s.current=0;
            assert_eq!(s.call(LINK,1,1,&mut io),DENIED);
            assert_eq!(s.call(LINK,3,0,&mut io),DENIED);
            assert_eq!(s.call(LINK,1,0,&mut io),0);
            for id in 0..3{
                s.current=id;
                assert_eq!(s.call(WIRE,0,0,&mut io),DENIED);
            }
            s.current=3;
            assert_eq!(s.call(WIRE,0,0,&mut io),0);
            assert_eq!(s.call(WIRE,2,63,&mut io),0);
            s.current=owner;s.retire();s.reconcile(&mut io);
            s.current=3;
            assert_eq!(s.call(WIRE,2,80,&mut io),DENIED);
            s.current=0;
            assert_eq!(s.call(LINK,1,0,&mut io),DENIED);
            assert_eq!((io.starts,io.stops,io.requests),(1,1,1));
        }
    }
    #[test]
    fn purge_even_if_worker_dies_before_starting_nic(){
        let mut s=Scheduler::new();
        let mut io=Io::default();
        assert_eq!(s.call(LINK,1,0,&mut io),0);
        s.current=3;
        s.retire();
        s.current=1;
        s.reconcile(&mut io);
        s.reconcile(&mut io);
        assert_eq!((io.starts,io.stops,io.requests),(0,1,0));
    }
    #[test]
    fn expiry_and_malformed_ops_revoke_before_device_use(){
        for (now,op,value) in [(6000,1,0),(1,0,0),(0,1,1),(0,2,59),(0,2,1515),
            (0,3,16),(0,4,0x010f),(0,4,0x0300),(0,5,1),(0,6,65536),(0,7,1),(0,u64::MAX,0)]{
            let mut s=Scheduler::new();
            let mut io=Io::default();
            assert_eq!(s.call(LINK,1,0,&mut io),0);
            s.current=3;
            assert_eq!(s.call(WIRE,0,0,&mut io),0);
            s.ticks=now;
            assert_eq!(s.call(WIRE,op,value,&mut io),DENIED);
            assert_eq!(s.call(WIRE,1,0,&mut io),DENIED);
            assert_eq!((io.starts,io.stops,io.requests),(1,1,0));
        }
    }
}
