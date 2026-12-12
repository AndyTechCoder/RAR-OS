//! Network-service side of the private one-shot device grant. The caller
//! has no direct port, MMIO or descriptor access on either board.
use crate::{native::{self,call,ticks,abi::*},network::{Frame,Mac,MAX_FRAME,MIN_FRAME}};

#[cfg(target_arch="x86_64")]
mod pio{
    use super::*;
    use crate::ne2k::{Device,Io};
    pub struct Bus{page:u8}
    impl Io for Bus{
        fn read(&mut self,register:u8)->Result<u8,()>{u8::try_from(call(WIRE,3,register.into())).map_err(|_|())}
        fn write(&mut self,register:u8,mut value:u8)->Result<(),()>{
            // The M5 unicast profile left RCR broadcast off. This distinct
            // profile needs ARP and DHCP. Never alter page-1 multicast bytes.
            if self.page==0&&register==12&&value==0{value=4;}
            let word=u16::from_le_bytes([register,value]);
            if call(WIRE,4,word.into())!=0{return Err(());}
            if register==0{self.page=value>>6;}
            Ok(())
        }
        fn read_word(&mut self)->Result<u16,()>{u16::try_from(call(WIRE,5,0)).map_err(|_|())}
        fn write_word(&mut self,value:u16)->Result<(),()>{
            if call(WIRE,6,value.into())==0{Ok(())}else{Err(())}
        }
        fn reset(&mut self)->Result<(),()>{if call(WIRE,7,0)==0{Ok(())}else{Err(())}}
        fn ticks(&mut self)->Result<u64,()>{Ok(ticks())}
        fn yield_cpu(&mut self)->Result<(),()>{native::yield_now();Ok(())}
    }
    pub struct Port(Device<Bus>);
    impl Port{
        pub fn open(mac:Mac)->Option<Self>{
            if call(WIRE,0,0)!=0{return None;}
            Device::initialize(Bus{page:0},mac).ok().map(Self)
        }
        pub fn receive(&mut self,out:&mut Frame)->Result<Option<usize>,()>{
            self.0.receive(out).map_err(|_|())
        }
        pub fn send(&mut self,packet:&[u8])->Result<(),()>{
            if !(MIN_FRAME..=MAX_FRAME).contains(&packet.len()){return Err(());}
            self.0.transmit(packet).map_err(|_|())
        }
    }
}
#[cfg(target_arch="x86_64")] pub use pio::Port;

#[cfg(target_arch="aarch64")]
pub struct Port;
#[cfg(target_arch="aarch64")]
impl Port{
    pub fn open(mac:Mac)->Option<Self>{
        if !matches!(mac,CLIENT_MAC|SERVICE_MAC){return None;}
        (call(WIRE,0,0)==0).then_some(Self)
    }
    pub fn receive(&mut self,out:&mut Frame)->Result<Option<usize>,()>{
        let result=call(WIRE,1,0);
        if result==RETRY{return Ok(None);}
        let n=usize::try_from(result).map_err(|_|())?;
        if !(MIN_FRAME..=MAX_FRAME).contains(&n){return Err(());}
        // SAFETY: sole non-DMA mapping for task 3. The trap validates the
        // complete frame before copying exactly n initialized bytes.
        unsafe{core::ptr::copy_nonoverlapping(PACKET as *const u8,out.as_mut_ptr(),n);}
        Ok(Some(n))
    }
    pub fn send(&mut self,packet:&[u8])->Result<(),()>{
        let n=packet.len();
        if !(MIN_FRAME..=MAX_FRAME).contains(&n){return Err(());}
        unsafe{core::ptr::copy_nonoverlapping(packet.as_ptr(),PACKET as *mut u8,n);}
        let end=ticks().saturating_add(100);
        loop{
            match call(WIRE,2,n as u64){
                0=>return Ok(()),
                RETRY if ticks()<end=>native::yield_now(),
                _=>return Err(()),
            }
        }
    }
}
