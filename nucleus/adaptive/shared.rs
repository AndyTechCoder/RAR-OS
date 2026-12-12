//! Mechanisms common to the ARM64 and x86-64 lab profiles.
//! One processor, one generation per task and no caller-provided addresses.
#![forbid(unsafe_code)]
#[path="../../sdk/adaptive/abi.rs"]
pub mod abi;
#[path="../../core/adaptive/elf.rs"]
pub mod elf;
#[cfg(any(test,target_arch="x86_64"))] #[path="ata_policy.rs"] pub mod ata_policy;
#[cfg(any(test,target_arch="aarch64"))] #[path="completion.rs"] pub mod completion;
use abi::*;

pub const TASKS: usize = 4;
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
        let value = self.words[self.first];
        self.first = (self.first + 1) % self.words.len();
        self.count -= 1;
        u64::from(value)
    }
}

pub struct Scheduler {
    pub current: usize,
    live: u8,
    queues: [[Mailbox; TASKS]; TASKS],
    preemptions: [u64; TASKS],
    ticks: u64,
    idle:u64,
    wake:[u64;TASKS],
    remaining: u32,
}

impl Scheduler {
    pub const fn new() -> Self {
        Self {
            current:0, live:(1 << TASKS) - 1, queues:[[Mailbox::EMPTY; TASKS]; TASKS],
            preemptions:[0;TASKS], ticks:0, idle:0, wake:[0;TASKS], remaining:4096,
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
    pub fn next(&mut self) -> Option<usize> {
        for _ in 0..TASKS {
            self.current = (self.current + 1) % TASKS;
            if self.live & (1 << self.current) != 0 && self.wake[self.current]<=self.ticks { return Some(self.current); }
        }
        None
    }

    pub fn call(&mut self, op:u64, a:u64, b:u64, io:&mut impl Board) -> u64 {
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
            LIVE if from == 0 => u64::from(self.live),
            EXIT => { self.retire(); 0 }
            SEND | RECV if matches!((from,a), (0,1|3)|(1|3,0)) => {
                let to=a as usize;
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
            MODE if from==0 && matches!(a,320|640) && b==0 => io.mode(a as u32),
            DISK if from==1 => io.disk(a,b),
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
        for n in [2,3,0] {assert_eq!(s.next(),Some(n));}
        assert_eq!(s.call(PREEMPTIONS,0,0,&mut io),1);
        assert_eq!(s.call(SEND,1,0,&mut io),DEAD);
        assert_eq!(s.call(RECV,1,0,&mut io),DEAD);
        for _ in 0..3 {s.retire(); s.next();}
        assert_eq!(s.next(),None);
    }
    #[test]
    fn park_race_early_wake_and_idle_accounting(){
        let mut io=Probe(0);
        let mut s=Scheduler::new();
        for delay in [0,251,u64::MAX] {assert_eq!(s.call(PARK,delay,0,&mut io),DENIED);}
        for i in 0..4 {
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
