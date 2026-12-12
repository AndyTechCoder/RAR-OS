//! Host-only view inspection and pixel comparison. No device or live data.
#[path="../../services/adaptive/lib.rs"]
#[allow(dead_code,unused_attributes)]
mod services;
use services::{connector::{Event,Frame},display::{Change,KEYBOARD,POINTER,TOUCH},
              font::Cache,input::frame,layout::Scene,render::physical,ui::{App,Action},
              workspace::{Workspace,EXTERNAL}};
use std::io::Write;
fn snapshot(w:&Workspace<'_>,cache:&mut Cache){
    let area=Scene::new(w).g.screen;
    let d=w.seat.active();
    let mut pixels=vec![u32::MAX;usize::from(d.width)*usize::from(d.height)];
    assert!(physical(w,&mut pixels,cache,area));
    assert!(!pixels.contains(&u32::MAX));
    let mut out=std::io::BufWriter::new(std::io::stdout().lock());
    write!(out,"P6\n{} {}\n255\n",d.width,d.height).unwrap();
    for p in pixels{out.write_all(&p.to_be_bytes()[1..]).unwrap();}
    out.flush().unwrap();
}
fn main(){
    if std::env::args().nth(2).as_deref()==Some("--nearby"){return nearby_images();}
    let token=std::env::args().nth(1).unwrap_or_else(||"5e31ac2b".into());
    assert!(token.len()==8&&token.bytes().all(|b|b.is_ascii_hexdigit()));
    let mut cache=Cache::new();
    let (mut docs,mut buf)=([0;8192],[0;8192]);
    let mut w=Workspace::sample(123,&mut docs,&mut buf).unwrap();
    if std::env::args().nth(2).as_deref()==Some("--selection"){
        w.note.select(17,22).unwrap();
        snapshot(&w,&mut cache);
        w.perform(Action::CopyText,1).unwrap();
        snapshot(&w,&mut cache);
        w.switch(App::Settings).unwrap();
        w.perform(Action::ToggleSize,2).unwrap();
        w.switch(App::Notes).unwrap();
        frame(&mut w,Frame{epoch:1,event:Event::Scale(125)},2).unwrap();
        w.note.select(17,22).unwrap();
        w.perform(Action::Keyboard,3).unwrap();
        snapshot(&w,&mut cache);
        w.perform(Action::CopyText,4).unwrap();
        snapshot(&w,&mut cache);
        w.change(2,Change::Dock(EXTERNAL,KEYBOARD|POINTER)).unwrap();
        w.note.select(25,42).unwrap();
        snapshot(&w,&mut cache);
        return;
    }
    if std::env::args().nth(2).as_deref()==Some("--lists"){
        w.switch(App::Terminal).unwrap();
        for i in 0..20{w.command(&format!("touch Journal/résumé-{i}"),1).unwrap();}
        w.commit_text(1,TOUCH,"ls Journal",1).unwrap();
        w.perform(Action::Submit,1).unwrap();
        w.perform(Action::Down,1).unwrap();
        snapshot(&w,&mut cache);
        frame(&mut w,Frame{epoch:1,event:Event::Scale(125)},2).unwrap();
        w.switch(App::Settings).unwrap();
        w.perform(Action::ToggleSize,2).unwrap();
        w.switch(App::Terminal).unwrap();
        w.perform(Action::FocusCommand,2).unwrap();
        w.perform(Action::Recall,2).unwrap();
        snapshot(&w,&mut cache);
        w.switch(App::Files).unwrap();
        w.perform(Action::Down,3).unwrap();
        snapshot(&w,&mut cache);
        w.perform(Action::Up,3).unwrap();
        w.perform(Action::Copy,3).unwrap();
        snapshot(&w,&mut cache);
        return;
    }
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

fn nearby_images(){
    use services::{share::{Scene,Page},nearby::render,ui::{Preferences,Theme},workspace::PANEL};
    let mut cache=Cache::new();
    for (d,page,scale,theme,large_text) in [
        (PANEL,Page::Share(11880),100,Theme::Paper,false),
        (EXTERNAL,Page::Listen,100,Theme::Paper,false),
        (PANEL,Page::Review(11880),100,Theme::Paper,false),
        (EXTERNAL,Page::Review(11880),110,Theme::Ink,true),
        (PANEL,Page::Share(16384),125,Theme::Contrast,true),
        (PANEL,Page::CheckPeer,100,Theme::Paper,false),
        (PANEL,Page::SavedHere,100,Theme::Paper,false),
    ]{
        let mut pixels=vec![u32::MAX;d.width as usize*d.height as usize];
        let prefs=Preferences{theme,large_text,..Preferences::STANDARD};
        let scene=Scene{display:services::display::Display{scale,..d},page,prefs,primary:false,pointer:None};
        render(scene,&mut pixels,&mut cache).unwrap();
        assert!(!pixels.contains(&u32::MAX));
        let mut out=std::io::BufWriter::new(std::io::stdout().lock());
        write!(out,"P6\n{} {}\n255\n",d.width,d.height).unwrap();
        for p in pixels{out.write_all(&p.to_be_bytes()[1..]).unwrap();}
        out.flush().unwrap();
    }
}
