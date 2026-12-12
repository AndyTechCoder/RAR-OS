//! Sole scanout owner. All composition is in private RAM. Only validated
//! regions of the fixed, non-executable mapping are written to the board.
use crate::{native::{abi::*,call,line,read,ticks}, services::{
    connector::{self,Event,Frame},font::Cache,input::{self,Dispatch},layout::Scene,
    render,terminal::Text,ui::{Rect,Theme},workspace::Workspace,
}};
use core::fmt::Write;

#[cfg(all(rar_seat,not(rar_compat)))] #[path="seat.rs"] pub mod seat;
pub const MAX_PIXELS:usize=640*480;
pub fn mode(width:u16){
    let packed=u64::from(width)|(1u64<<32);
    assert!(matches!(width,320|640));
    assert_eq!(call(MODE,width.into(),0),packed);
    assert_eq!(call(DISPLAY,0,0),packed);
}

#[cfg(any(rar_compat,rar_seat))]
pub fn switch(blank:&[u32],width:u16){
    // Both modes use the same fixed mapping. Overwrite the full span
    // before a new stride could expose an earlier user's pixels.
    present(blank,640,Rect::new(0,0,640,480));
    mode(width);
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
    assert_eq!(d.height,480);
    assert!(matches!(d.width,320|640));
    assert!(render::physical(w,buffer,cache,dirty));
    scan(d,buffer,dirty);
    ticks()-start
}
pub fn scan(d:crate::services::display::Display,buffer:&[u32],dirty:Rect){
    let grid=crate::services::scanout::Grid::new(d).unwrap();
    assert_eq!(d.height,480);
    present(buffer,d.width,grid.map(dirty));
}

fn next(packet:&mut [u8;connector::MAX_PACKET])->Frame<'_>{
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
    crate::storage::start_session().unwrap();
    w.save(crate::storage::save).unwrap();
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
    let mut packet=[0;connector::MAX_PACKET];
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

// A truncated connector frame cannot be resynchronized at a trusted
// boundary. Keep already requested native autosaves alive until shutdown.
fn input_lost(w:&mut Workspace<'_>)->!{
    w.leave_surface();
    line(b"RAR-LAB:DISCONNECTED");
    loop{
        crate::native::park(10);
        let now=ticks();
        if w.due(now){let _=w.autosave(now,crate::storage::save);}
    }
}

/// A general input loop. The approved launcher acts as the only test user.
/// No knowledge of the event order, click positions or application names
/// is needed to render, edit, dock or automatically commit a session.
#[inline(never)]
fn run(w:&mut Workspace<'_>,mut commits:u64){
    let mut buffer=[0;MAX_PIXELS];
    let mut cache=Cache::new();
    let mut packet=[0;connector::MAX_PACKET];
    let mut autosaves=0u64;
    let mut events=0u64;
    let mut reports=connector::Reports::default();
    let mut max_ticks=0;
    mode(w.seat.active().width);
    paint(w,&mut buffer,&mut cache,Scene::new(w).g.screen);
    loop {
        if let Some(prompt)=reports.prompt(){line(prompt);}
        let mut size=0;
        let mut clock=connector::PacketClock::default();
        loop {
            let now=ticks();
            if w.due(now){
                match w.autosave(now,crate::storage::save){
                    Ok(true)=>{commits+=1;autosaves+=1;}
                    Err(_)=>if reports.admit(b"RAR-WORK:UNSAVED"){line(b"RAR-WORK:UNSAVED");},
                    _=>(),
                }
                paint(w,&mut buffer,&mut cache,Scene::new(w).g.screen);
            }
            let Some(until)=clock.until(ticks())else{input_lost(w);};
            if let Some(byte)=read(until){
                if !clock.received(ticks()){input_lost(w);}
                let Some(next)=packet.get_mut(size)else{input_lost(w);};
                *next=byte;
                size+=1;
                let Ok(want)=connector::expected(&packet[..size])else{input_lost(w);};
                if want==Some(size){break;}
            }
        }
        let start=ticks();
        let Ok(event)=connector::parse(&packet[..size])else{input_lost(w);};
        events+=1;
        let result=match input::frame(w,event,start){
            Ok(action)=>action,
            Err(_)=>{
                if reports.admit(b"RAR-WORK:REFUSED"){line(b"RAR-WORK:REFUSED");}
                Dispatch::Redraw(Scene::new(w).g.screen)
            }
        };
        match result{
            Dispatch::Edit(regions)=>{
                for r in regions {if !r.empty(){paint(w,&mut buffer,&mut cache,r);}}
            }
            Dispatch::Redraw(r)=>{paint(w,&mut buffer,&mut cache,r);}
            Dispatch::Mode=>{
                mode(w.seat.active().width);
                paint(w,&mut buffer,&mut cache,Scene::new(w).g.screen);
            }
            Dispatch::Save|Dispatch::Finish=>{
                if w.dirty(){
                    if w.save(crate::storage::save).is_ok(){commits+=1;}
                    else if reports.admit(b"RAR-WORK:UNSAVED"){line(b"RAR-WORK:UNSAVED");}
                }
                paint(w,&mut buffer,&mut cache,Scene::new(w).g.screen);
                if result==Dispatch::Finish && !w.dirty(){
                    max_ticks=max_ticks.max(ticks()-start);
                    break;
                }
            }
            Dispatch::Applications|Dispatch::Nearby=>unreachable!(),
            Dispatch::Ignored=>(),
        }
        max_ticks=max_ticks.max(ticks()-start);
    }
    let mut info=Text::<128>::new();
    write!(&mut info,"RAR-WORK:SESSION={events},{commits},{autosaves},{max_ticks}").unwrap();
    line(info.as_str().as_bytes());
}

#[inline(never)]
pub fn session(token:u32){
    let mut store=[0;256*1024];
    let mut scratch=[0;128*1024];
    let mut w=Workspace::sample(u64::from(token),&mut store,&mut scratch).unwrap();
    let saved=w.save(|tree|{
        crate::storage::start_session()?;
        crate::storage::save(tree)
    }).is_ok();
    if !saved{line(b"RAR-WORK:UNSAVED");}
    run(&mut w,u64::from(saved));
    crate::storage::finish_session();
    proof(&w);
}

/// Booted without a compatibility worker. Continue a previously saved
/// native document with the same input and durability path as a session.
#[cfg(not(rar_compat))]
#[inline(never)]
pub fn continued(token:u32){
    #[cfg(not(rar_pad))]
    {
        assert_eq!(call(LIVE,0,0),0b1011);
        for op in [SEND,RECV]{assert_eq!(call(op,4,0),DENIED);}
    }
    #[cfg(rar_pad)]
    {
        assert_eq!(call(LIVE,0,0)&!(1<<CALCULATOR),0b1011);
        for op in [SEND,RECV]{assert_eq!(call(op,5,0),DENIED);}
    }
    line(b"RAR-CONTINUE:NATIVE");
    let mut store=[0;256*1024];
    let mut scratch=[0;128*1024];
    let docs=crate::storage::continue_session(&mut store);
    let id=docs.resolve(0,"Journal/Coast path").unwrap();
    let mut w=Workspace::new(u64::from(token)+1,docs,&mut scratch,id,false).unwrap();
    w.gallery=id;
    #[cfg(rar_pad)]
    crate::pad::attach(&mut w);
    proof(&w);
    run(&mut w,0);
    #[cfg(rar_pad)]
    {
        crate::pad::finish(&mut w);
        client_return(&mut w);
    }
    assert!(!w.dirty()&&w.save_error.is_none());
    crate::storage::finish_session();
    proof(&w);
}

#[cfg(all(rar_pad,not(rar_compat)))]
#[inline(never)]
fn client_return(w:&mut Workspace<'_>){
    w.switch(crate::services::ui::App::Notes).unwrap();
    let mut frame=[0;MAX_PIXELS];
    paint(w,&mut frame,&mut Cache::new(),Scene::new(w).g.screen);
    line(b"RAR-LAB:RETURN");
    assert_eq!(read(ticks()+500),Some(b'Y'));
    line(b"RAR-APP:NATIVE-RESUMED");
}

/// Grant one native action with the same semantic hit test as any Notes
/// session. A different gesture ends the flow with no network authority.
#[cfg(not(rar_compat))]
#[inline(never)]
pub fn share_action(w:&mut Workspace<'_>)->bool{
    if !w.share_available(){return false;}
    let mut frame=[0;MAX_PIXELS];
    mode(w.seat.active().width);
    paint(w,&mut frame,&mut Cache::new(),Scene::new(w).g.screen);
    let deadline=ticks().saturating_add(500);
    line(b"RAR-LAB:CHOOSE");
    let mut raw=[0u8;6];
    for byte in &mut raw{
        let Some(value)=read(deadline) else{return false;};
        *byte=value;
    }
    let Ok(f)=connector::parse(&raw) else{return false;};
    let Event::Touch(x,y)=f.event else{return false;};
    // The lab offers one action on the 100% panel. A tap elsewhere
    // cannot edit the document or activate a different command.
    if w.seat.active()!=crate::services::workspace::PANEL ||
       Scene::new(w).hit(x.into(),y.into())!=Some(crate::services::ui::Action::Nearby){return false;}
    input::frame(w,f,ticks())==Ok(Dispatch::Nearby)
}

pub fn proof(w:&Workspace<'_>){
    let mut result=Text::<128>::new();
    let hash=crate::services::sha256::sha256(w.docs().snapshot()).unwrap();
    result.push("RAR-WORK:SNAPSHOT=").unwrap();
    for b in hash{write!(&mut result,"{b:02x}").unwrap();}
    line(result.as_str().as_bytes());
}

/// Independent reader. No prior challenge is present in RAM after reboot.
#[inline(never)]
pub fn reopened(){
    let mut store=[0;256*1024];
    let mut scratch=[0;128*1024];
    let t=crate::storage::reopen(&mut store);
    assert_eq!(t.count(),9);
    let id=t.resolve(0,"Journal/Logbook").unwrap();
    let w=Workspace::new(1,t,&mut scratch,id,true).unwrap();
    let reference=w.note.text().strip_prefix("Train ").unwrap();
    assert!(reference.len()==8 && reference.bytes().all(|b|b.is_ascii_hexdigit()));
    let docs=w.docs();
    let copied=docs.get(docs.resolve(0,"A/Path").unwrap()).unwrap();
    assert_eq!(copied.data,w.note.text().as_bytes());
    assert_eq!(copied.version,4);
    let first=docs.get(docs.resolve(0,"Journal/Coast path").unwrap()).unwrap();
    assert_eq!(core::str::from_utf8(first.data).unwrap().lines().nth(1).unwrap()
        .strip_prefix("Route  "),Some(reference));
    assert_eq!(w.preferences.theme,Theme::Ink);
    assert!(w.preferences.large_text);
    let mut msg=Text::<64>::new();
    write!(&mut msg,"RAR-WORK:LOGBOOK={reference}").unwrap();
    line(msg.as_str().as_bytes());
    proof(&w);
}

#[inline(never)]
pub fn shared(w:&Workspace<'_>,alert:&str){
    let mut buffer=[0;MAX_PIXELS];
    let mut cache=Cache::new();
    let screen=Scene::new(w).g.screen;
    mode(w.seat.active().width);
    assert!(render::physical(w,&mut buffer,&mut cache,screen));
    assert!(render::delivery(w,&mut buffer,&mut cache,alert));
    scan(w.seat.active(),&buffer,screen);
}

/// The shell keeps the review buffer in private RAM. The worker submits
/// no pixels and receives no display or input authority.
#[inline(never)]
pub fn nearby(scene:crate::services::share::Scene)->bool{
    let mut buffer=[0;MAX_PIXELS];
    let mut cache=Cache::new();
    let Some(g)=scene.layout()else{return false;};
    if crate::services::nearby::render(scene,&mut buffer,&mut cache).is_none(){return false;}
    if call(DISPLAY,0,0)!=u64::from(scene.display.width)|(1u64<<32){
        mode(scene.display.width);
    }
    scan(scene.display,&buffer,g.screen);
    true
}
