//! Fixed virtio 1.2 MMIO network queue mediation. No protocol parsing.
//! Only the approved coherent virtual machine may own these DMA regions.
//! No IOMMU is provided for physical devices. No caller-supplied descriptor.
use crate::{virt::{BLOCK,DMA},shared::{abi::{PACKET,RETRY},wire_gate::Command}};
use core::{arch::asm,ptr};

const RX:u64=DMA+0x8000;
const TX:u64=DMA+0x10000;
pub const END:u64=DMA+0x17000;
const AVAIL:u64=0x1000;
const USED:u64=0x2000;
const DATA:u64=0x3000;
const COUNT:u16=8;
const SLOT:u64=2048;
const MAC:u32=1<<5;
// VERSION_1 header includes num_buffers even without MRG_RXBUF.
const HEAD:usize=12;
const MAX:usize=1514;
const _:()=assert!(RX+DATA+SLOT*COUNT as u64<=TX&&TX+DATA+SLOT*COUNT as u64<=END);

// These private helpers only receive fixed or ring-indexed addresses. The
// board permanently reserves all queue pages, even after reset or timeout.
fn fence(){unsafe{asm!("dmb sy",options(nostack));}}
fn r8(p:u64)->u8{unsafe{(p as *const u8).read_volatile()}}
fn r16(p:u64)->u16{unsafe{(p as *const u16).read_volatile()}}
fn r32(p:u64)->u32{unsafe{(p as *const u32).read_volatile()}}
fn w16(p:u64,v:u16){unsafe{(p as *mut u16).write_volatile(v);}}
fn w32(p:u64,v:u32){unsafe{(p as *mut u32).write_volatile(v);}}
fn w64(p:u64,v:u64){unsafe{(p as *mut u64).write_volatile(v);}}
fn data(base:u64,id:u16)->u64{base+DATA+u64::from(id)*SLOT}
fn desc(base:u64,id:u16,length:u32,flags:u16){
    let p=base+16*u64::from(id);
    w64(p,data(base,id));
    w32(p+8,length);
    w16(p+12,flags);
    w16(p+14,0);
}
fn slot(n:u16)->u64{u64::from(n%COUNT)}
fn publish(base:u64,cursor:u16,id:u16){
    w16(base+AVAIL+4+2*slot(cursor),id);
    fence();
    w16(base+AVAIL+2,cursor.wrapping_add(1));
    fence();
}

pub struct Adapter{
    mmio:u64,generation:u32,mac:[u8;6],rx:u16,tx:u16,pending:Option<u16>,polls:u32,
}
impl Adapter{
    pub const fn new()->Self{
        Self{mmio:0,generation:0,mac:[0;6],rx:0,tx:0,pending:None,polls:0}
    }
    fn configure(&self,index:u32,base:u64)->Option<()>{
        let m=self.mmio;
        w32(m+0x30,index);
        if r32(m+0x34)<COUNT.into()||r32(m+0x44)!=0{return None;}
        w32(m+0x38,COUNT.into());
        // NO_INTERRUPT. Poll using acquire/release barriers on the used/avail
        // indices. One permanent contiguous buffer per possible descriptor.
        w16(base+AVAIL,1);
        for (reg,at) in [(0x80,base),(0x90,base+AVAIL),(0xa0,base+USED)]{
            w32(m+reg,at as u32);
            w32(m+reg+4,0);
        }
        fence();
        w32(m+0x44,1);
        fence();
        (r32(m+0x44)==1).then_some(())
    }
    fn stable(&self)->bool{
        let m=self.mmio;
        m!=0&&r32(m+0x70)==15&&r32(m+0x60)&2==0&&r32(m+0xfc)==self.generation&&
        self.mac.iter().enumerate().all(|(i,&b)|b==r8(m+0x100+i as u64))&&r32(m+0xfc)==self.generation
    }
    fn start(&mut self,mac:[u8;6])->Option<u64>{
        if self.mmio!=0{return None;}
        let mut found=0;
        for i in 0..32{
            let at=BLOCK+i*512;
            if r32(at)==0x74726976&&r32(at+8)==1{
                if found!=0||r32(at+4)!=2{return None;}
                found=at;
            }
        }
        if found==0{return None;}
        self.mmio=found;
        self.mac=mac;
        let m=found;
        w32(m+0x70,0);
        fence();
        if r32(m+0x70)!=0{return None;}
        w32(m+0x70,1);
        w32(m+0x70,3);
        w32(m+0x14,0);
        if r32(m+0x10)&MAC==0{return None;}
        w32(m+0x14,1);
        if r32(m+0x10)&1==0{return None;}
        // No control queue, checksum, segmentation or guest offload features.
        w32(m+0x24,0);w32(m+0x20,MAC);
        w32(m+0x24,1);w32(m+0x20,1);
        w32(m+0x70,11);fence();
        if r32(m+0x70)!=11{return None;}
        self.generation=r32(m+0xfc);
        // SAFETY: fresh, disjoint reserved supervisor RAM before QueueReady.
        unsafe{ptr::write_bytes(RX as *mut u8,0,(END-RX)as usize);}
        self.configure(0,RX)?;
        self.configure(1,TX)?;
        for i in 0..COUNT{
            desc(RX,i,SLOT as u32,2);
            w16(RX+AVAIL+4+2*u64::from(i),i);
        }
        fence();
        w16(RX+AVAIL+2,COUNT);
        fence();
        w32(m+0x70,15);
        fence();
        if !self.stable(){return None;}
        w32(m+0x50,0);
        Some(0)
    }
    fn receive(&mut self)->Option<u64>{
        if self.pending.is_some(){return None;}
        let end=r16(RX+USED+2);
        if end==self.rx{return Some(RETRY);}
        if end.wrapping_sub(self.rx)>COUNT{return None;}
        fence();
        let entry=RX+USED+4+8*slot(self.rx);
        let id=u16::try_from(r32(entry)).ok()?;
        let n=(r32(entry+4)as usize).checked_sub(HEAD)?;
        if id>=COUNT||!(60..=MAX).contains(&n)||!self.stable(){return None;}
        let base=data(RX,id);
        // No partial checksum or segmentation metadata in this profile.
        if r8(base)!=0||r8(base+1)!=0||r16(base+10)>1{return None;}
        // SAFETY: role 3 is current. The fixed, private destination covers
        // a full page. Only the completed prefix of the 2048-byte DMA slot
        // belongs to the CPU, and we never copy unused tail bytes.
        unsafe{
            ptr::copy_nonoverlapping((base+HEAD as u64)as *const u8,PACKET as *mut u8,n);
        }
        publish(RX,self.rx.wrapping_add(COUNT),id);
        self.rx=self.rx.wrapping_add(1);
        w32(self.mmio+0x50,0);
        Some(n as u64)
    }
    fn transmit(&mut self,length:u16)->Option<u64>{
        let id=self.tx%COUNT;
        if let Some(active)=self.pending{
            if active!=length||self.polls>=65536{return None;}
            self.polls+=1;
        }else{
            if !(60..=1514).contains(&length){return None;}
            let base=data(TX,id);
            // SAFETY: fixed private source, device owns no TX slot yet.
            unsafe{
                ptr::write_bytes(base as *mut u8,0,HEAD);
                ptr::copy_nonoverlapping(PACKET as *const u8,(base+HEAD as u64)as *mut u8,length.into());
            }
            desc(TX,id,u32::from(length)+HEAD as u32,0);
            self.pending=Some(length);
            self.polls=0;
            publish(TX,self.tx,id);
            w32(self.mmio+0x50,1);
        }
        let end=r16(TX+USED+2);
        if end==self.tx{return Some(RETRY);}
        fence();
        let entry=TX+USED+4+8*slot(self.tx);
        if end!=self.tx.wrapping_add(1)||r32(entry)!=u32::from(id)||r32(entry+4)!=0||!self.stable(){
            return None;
        }
        self.tx=end;
        self.pending=None;
        Some(0)
    }
    pub fn apply(&mut self,c:Command)->Option<u64>{
        if let Command::Start(mac)=c{return self.start(mac);}
        if !self.stable(){return None;}
        match c{
            Command::Receive=>self.receive(),
            Command::Transmit(length)=>self.transmit(length),
            _=>None,
        }
    }
    pub fn close(&mut self){
        if self.mmio!=0{w32(self.mmio+0x70,0);fence();self.mmio=0;}
    }
}
