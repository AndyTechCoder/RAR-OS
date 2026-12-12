//! Sole scanout owner. All composition is in private RAM. Only validated
//! regions of the fixed, non-executable mapping are written to the board.
use crate::{native::{abi::*,call,line,read,ticks}, services::{
    connector::{self,Event,Frame},font::Cache,input::{self,Dispatch},layout::Scene,
    render,terminal::Text,ui::Rect,workspace::Workspace,
}};
use core::fmt::Write;

pub const MAX_PIXELS:usize=640*480;
pub fn mode(width:u16){
    let packed=u64::from(width)|(1u64<<32);
    assert!(matches!(width,320|640));
    assert_eq!(call(MODE,width.into(),0),packed);
    assert_eq!(call(DISPLAY,0,0),packed);
}

pub fn present(buffer:&[u32],width:u16,dirty:Rect){
    let stride=usize::from(width);
    assert!(matches!(width,320|640) && buffer.len()>=stride*480);
    let r=dirty.clip(Rect::new(0,0,width.into(),480));
    if r.empty(){return;}
    // SAFETY: this task has the only user mapping of the framebuffer. Both
    // approved configurations map at least 640*480 XRGB pixels at this
    // page-aligned base. The display backend never receives the scratch.
    for y in r.y..r.bottom(){
        let left=y as usize*stride+r.x as usize;
        for (i,&p) in buffer[left..left+r.w as usize].iter().enumerate(){
            unsafe{(FRAMEBUFFER as *mut u32).add(left+i).write_volatile(p);}
        }
    }
    #[cfg(target_arch="aarch64")]
    unsafe{core::arch::asm!("dsb sy",options(nostack));}
    #[cfg(target_arch="x86_64")]
    unsafe{core::arch::asm!("sfence",options(nostack));}
}

fn paint(w:&Workspace<'_>,buffer:&mut [u32],cache:&mut Cache,dirty:Rect)->u64 {
    let start=ticks();
    let d=w.seat.active();
    assert_eq!((d.height,d.scale),(480,100));
    assert!(render::render(w,buffer,cache,dirty));
    present(buffer,d.width,dirty);
    ticks()-start
}

fn next(packet:&mut [u8;11])->Frame<'_>{
    let deadline=ticks()+500;
    for i in 0..packet.len(){
        packet[i]=read(deadline).unwrap();
        let data=&packet[..=i];
        if connector::expected(data).unwrap()==Some(data.len()){
            return connector::parse(&packet[..=i]).unwrap();
        }
    }
    panic!()
}
fn state(w:&Workspace<'_>){
    let c=w.continuity();
    assert_eq!(c.focus,crate::services::workspace::Focus::Editor);
    assert!(c.unsaved);
    let mut observation=Text::<128>::new();
    write!(&mut observation,"RAR-VIEW:{:08x},{},{},{},{},{},{},{},{}",c.session,c.instance.id,c.note,
           c.revision,c.pos.anchor,c.pos.caret,c.pos.top,w.seat.epoch(),w.seat.active().width).unwrap();
    line(observation.as_str().as_bytes());
}

#[inline(never)]
pub fn journey(token:u32){
    let launched=ticks();
    assert_eq!(call(MODE,321,0),DENIED);
    let mut frame=[0;MAX_PIXELS];
    let mut cache=Cache::new();
    let mut store=[0;32768];
    let mut scratch=[0;16384];
    let mut w=Workspace::sample(u64::from(token),&mut store,&mut scratch).unwrap();
    crate::storage::start_session();
    crate::storage::save(w.docs()).unwrap();
    mode(w.seat.active().width);
    let first=paint(&w,&mut frame,&mut cache,Scene::new(&w).g.screen);
    let launch=ticks()-launched;
    let idle_start=call(IDLE,0,0);
    let waited=ticks();
    crate::native::park(10);
    let slept=ticks()-waited;
    let idle=call(IDLE,0,0)-idle_start;
    assert!(slept>=10&&idle>0);
    let mut full=first;
    let mut input_ticks=0;
    let mut packet=[0;11];
    let requests:&[&[u8]]=&[b"RAR-LAB:TOUCH",b"RAR-LAB:COMPOSE",b"RAR-LAB:COMPACT",
        b"RAR-LAB:POINTER",b"RAR-LAB:KEYS",b"RAR-LAB:WIDE",b"RAR-LAB:RESUME"];
    for (i,&request) in requests.iter().enumerate(){
        if matches!(i,2|5|6){state(&w);}
        line(request);
        let event=next(&mut packet);
        let before=w.continuity();
        let began=ticks();
        let result=input::frame(&mut w,event,began).unwrap();
        match result{
            Dispatch::Mode=>{
                assert_eq!(w.continuity(),before);
                mode(w.seat.active().width);
                full=full.max(paint(&w,&mut frame,&mut cache,Scene::new(&w).g.screen));
            }
            Dispatch::Edit(regions)=>{
                for r in regions {if !r.empty(){paint(&w,&mut frame,&mut cache,r);}}
                input_ticks=input_ticks.max(ticks()-began);
            }
            Dispatch::Redraw(r)=>{
                paint(&w,&mut frame,&mut cache,r);
                if matches!(event.event,Event::Text(..)){input_ticks=input_ticks.max(ticks()-began);}
            }
            Dispatch::Finish=>{assert_eq!(i,6);}
            _=>panic!(),
        }
    }
    assert_eq!(w.seat.epoch(),3);
    let mut expected=Text::<64>::new();
    write!(&mut expected,"Route  {token:08x} ·").unwrap();
    assert_eq!(w.note.text().lines().nth(1),Some(expected.as_str()));
    w.save(crate::storage::save).unwrap();
    assert!(!w.dirty());
    crate::storage::finish_session();
    let mut metric=Text::<128>::new();
    write!(&mut metric,"RAR-PAINT:{launch},{first},{full},{input_ticks},{}",core::mem::size_of::<Cache>()+
           core::mem::size_of_val(&frame)).unwrap();
    line(metric.as_str().as_bytes());
    metric.clear();
    write!(&mut metric,"RAR-IDLE:{idle},{slept}").unwrap();
    line(metric.as_str().as_bytes());
}
