//! Host-only view inspection and pixel comparison. No device or live data.
#[path="../../services/adaptive/lib.rs"]
#[allow(dead_code,unused_attributes)]
mod services;
use services::{connector::{Event,Frame},display::{Change,KEYBOARD,POINTER,TOUCH},
              font::Cache,input::frame,layout::Scene,render::render,ui::{App,Action},
              workspace::{Workspace,EXTERNAL}};
use std::io::Write;
fn snapshot(w:&Workspace<'_>,cache:&mut Cache){
    let area=Scene::new(w).g.screen;
    let mut pixels=vec![0;(area.w*area.h)as usize];
    assert!(render(w,&mut pixels,cache,area));
    let mut out=std::io::BufWriter::new(std::io::stdout().lock());
    write!(out,"P6\n{} {}\n255\n",area.w,area.h).unwrap();
    for p in pixels{out.write_all(&p.to_be_bytes()[1..]).unwrap();}
    out.flush().unwrap();
}
fn main(){
    let token=std::env::args().nth(1).unwrap_or_else(||"5e31ac2b".into());
    assert!(token.len()==8&&token.bytes().all(|b|b.is_ascii_hexdigit()));
    let mut cache=Cache::new();
    let (mut docs,mut buf)=([0;8192],[0;8192]);
    let mut w=Workspace::sample(123,&mut docs,&mut buf).unwrap();
    let events=[Event::Touch(277,208),Event::Text(TOUCH,&token),Event::Change(Change::Dock(EXTERNAL,KEYBOARD|POINTER)),
                Event::Pointer(526,219),Event::Text(KEYBOARD," ·"),Event::Change(Change::Undock(2,TOUCH))];
    for (i,event) in events.into_iter().enumerate(){
        let epoch=w.seat.epoch();
        frame(&mut w,Frame{epoch,event},i as u64).unwrap();
        if matches!(i,1|4|5){snapshot(&w,&mut cache);}
    }
    w.save(|_|Ok(())).unwrap();
    for app in [App::Files,App::Terminal,App::Settings,App::Notes]{
        w.switch(app).unwrap();
        if app==App::Terminal{w.command("ls Journal",30).unwrap();}
        if app==App::Settings{w.perform(Action::ToggleTheme,30).unwrap();}
        if app==App::Notes{w.perform(Action::Keyboard,30).unwrap();}
        snapshot(&w,&mut cache);
    }
}
