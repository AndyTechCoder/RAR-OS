//! Byte-level replay of the synthetic connector fixture. The test only
//! uses public actions. Reopen from newly parsed document bytes.
use super::{connector, input::{self,Dispatch},tree::Tree,ui::{App,Theme}, workspace::Workspace};
pub(super) fn hex(data:&[u8])->String{
    super::sha256::sha256(data).unwrap().iter().map(|b|format!("{b:02x}")).collect()
}

// Compose a clean display from state. Produce physical pixels via
// the same display contract, without retaining an earlier frame or using
// the guest painter, its damage decision, video adapter or block backend.
pub(super) fn capture(w:&Workspace<'_>,step:usize){
    let global=super::layout::Scene::new(w).g.screen;
    let display=w.seat.active();
    let mut pixels=vec![u32::MAX;usize::from(display.width)*usize::from(display.height)];
    assert!(super::render::physical(w,&mut pixels,&mut super::font::Cache::new(),global));
    assert!(!pixels.contains(&u32::MAX));
    let mut image=format!("P6\n{} {}\n255\n",display.width,display.height).into_bytes();
    for p in pixels{image.extend_from_slice(&p.to_be_bytes()[1..]);}
    println!("RASTER {step} {}",hex(&image));
}

#[test]
fn roundtrip_user_session(){
    let jobs=std::env::var("RAR_NATIVE_REPLAY").unwrap_or_else(|_|"feedc0de".to_owned());
    let ids:Vec<_>=jobs.split(',').collect();
    assert!((1..=8).contains(&ids.len()));
    for token in ids {
        assert!(token.len()==8&&token.bytes().all(|b|b.is_ascii_hexdigit()&&!b.is_ascii_uppercase()));
        println!("NATIVE {token}");
        journey(token);
    }
}

fn journey(token:&str){
    let (mut docs,mut buf)=([0;8192],[0;4096]);
    let mut w=Workspace::sample(u64::from_str_radix(token,16).unwrap(),&mut docs,&mut buf).unwrap();
    let expected=format!("Train {token}");
    let mut snapshot=Vec::new();
    let mut committed=0;
    let mut persist=|t:&Tree<'_>|{
        snapshot=t.snapshot().to_vec();
        committed+=1;
        Ok(())
    };
    w.save(&mut persist).unwrap();
    for (i,s) in include_str!("session.hex").lines().enumerate(){
        let mut data:Vec<_>=(0..s.len()).step_by(2).map(|p|u8::from_str_radix(&s[p..p+2],16).unwrap()).collect();
        if matches!(i,1|7){
            assert_eq!(&data[3..],b"feedc0de");
            data[3..].copy_from_slice(token.as_bytes());
        }
        let event=connector::parse(&data).unwrap();
        let now=i as u64+if i>=2{115}else{0};
        assert_eq!(w.autosave(now,&mut persist).unwrap(),i==2);
        let action=input::frame(&mut w,event,now).unwrap_or_else(|e|panic!("step {i} {event:?}: {e:?}"));
        if matches!(action,Dispatch::Save|Dispatch::Finish){w.save(&mut persist).unwrap();}
        if matches!(i+1,3|5|14|35|36|38){capture(&w,i+1);}
        match i{
            2=>assert_eq!(w.app(),App::Files),
            5=>assert_eq!(w.title(),"Logbook"),
            13=>assert_eq!(w.terminal.output.as_str(),expected),
            34=>assert!(w.preferences.large_text&&w.preferences.theme==Theme::Ink),
            35=>assert_eq!(w.seat.layout().width,512),
            38=>assert_eq!(action,Dispatch::Finish),
            _=>(),
        }
    }
    assert_eq!(committed,4);
    let used=snapshot.len();
    let t=Tree::open(&mut snapshot,used).unwrap();
    assert_eq!(t.count(),9);
    assert_eq!(t.get(t.resolve(0,"A/Path").unwrap()).unwrap().data,expected.as_bytes());
    assert_eq!(t.get(t.resolve(0,"A/Path").unwrap()).unwrap().version,4);
    assert_eq!(w.docs().snapshot(),t.snapshot());
    println!("TREE {}",hex(t.snapshot()));
}

#[test]
fn uncertain_write_preserves_draft_without_a_second_silent_attempt(){
    use super::{display::TOUCH,tree::Error,workspace::Failure,ui::Action};
    let (mut docs,mut buf)=([0;4096],[0;4096]);
    let mut w=Workspace::sample(1,&mut docs,&mut buf).unwrap();
    w.commit_text(1,TOUCH,"draft",0).unwrap();
    assert_eq!(w.autosave(76,|_|Err(Error::Uncertain)),Err(Failure::Offline));
    assert!(w.dirty());
    w.perform(Action::Key('2'),80).unwrap();
    assert!(!w.autosave(1800,|_|panic!()).unwrap());
    assert_eq!(w.save(|_|panic!()),Err(Failure::Offline));
    assert!(w.note.text().starts_with("draft2"));
    assert_eq!(w.save_error,Some(Failure::Offline));
    w.switch(App::Files).unwrap();
    assert!(w.close(App::Notes).is_err());
}
#[test]
fn secondary_contact_cancels_the_old_target(){
    use super::{display::{Contact,Phase,TOUCH,Point},ui::Action,layout::Scene};
    let (mut docs,mut buf)=([0;4096],[0;4096]);
    let mut w=Workspace::sample(1,&mut docs,&mut buf).unwrap();
    w.switch(App::Files).unwrap();
    let mut target=Point{x:0,y:0};
    Scene::new(&w).visit(|c|if c.node.action==Action::Trash{
        let (x,y)=c.node.bounds.center();
        target=Point{x:x as u16,y:y as u16};
    });
    let event=Contact{epoch:1,display:1,device:TOUCH,slot:0,phase:Phase::Down,position:target};
    input::contact(&mut w,event,2).unwrap();
    for phase in [Phase::Down,Phase::Up]{
        input::contact(&mut w,Contact{position:Point{x:83,y:160},phase,slot:1,..event},3).unwrap();
    }
    assert_eq!(w.selected,3);
    input::contact(&mut w,Contact{phase:Phase::Up,..event},4).unwrap();
    assert!(w.docs().get(2).is_ok()&&w.docs().get(3).is_ok());
}

#[test]
fn first_provision_failure_is_never_an_acknowledged_snapshot(){
    use super::{tree::Error,workspace::Failure};
    let (mut docs,mut buf)=([0;4096],[0;4096]);
    let mut w=Workspace::sample(1,&mut docs,&mut buf).unwrap();
    assert_eq!(w.save(|_|Err(Error::Uncertain)),Err(Failure::Offline));
    assert!(w.dirty()&&w.continuity().unsaved);
    assert!(!w.autosave(5000,|_|panic!()).unwrap());
    assert_eq!(w.save(|_|panic!()),Err(Failure::Offline));
    w.switch(App::Files).unwrap();
    assert!(w.close(App::Notes).is_err());
    assert_eq!(w.title(),"Coast path");
}

#[test]
fn device_tiles_match_clean_native_frames_at_every_density(){
    use super::{
        connector::{Event,Frame},
        display::{Change,KEYBOARD,POINTER,Point},
        font::Cache,layout::Scene,render,scanout::Grid,ui::Rect,workspace::EXTERNAL,
    };
    for wide in [false,true]{
        for scale in [100,110,125]{
            let (mut docs,mut buf)=([0;8192],[0;8192]);
            let mut w=Workspace::sample(1,&mut docs,&mut buf).unwrap();
            if wide{w.change(1,Change::Dock(EXTERNAL,KEYBOARD|POINTER)).unwrap();}
            let epoch=w.seat.epoch();
            input::frame(&mut w,Frame{epoch,event:Event::Scale(scale)},1).unwrap();
            let d=w.seat.active();
            let grid=Grid::new(d).unwrap();
            let count=usize::from(d.width)*usize::from(d.height);
            let mut clean=vec![u32::MAX;count];
            let mut dirty=vec![u32::MAX;count+2];
            let mut cache=Cache::new();
            for theme in [Theme::Paper,Theme::Ink,Theme::Contrast]{
                w.preferences.theme=theme;
                w.preferences.large_text=theme!=Theme::Paper;
                w.keyboard=!wide && theme==Theme::Ink;
                let screen=Scene::new(&w).g.screen;
                if wide{w.cursor=Some(Point{x:(screen.w-2)as u16,y:(screen.h-1)as u16});}
                clean.fill(u32::MAX);
                dirty.fill(u32::MAX);
                assert!(!render::physical(&w,&mut clean[..count-1],&mut cache,screen));
                assert!(clean.iter().all(|&v|v==u32::MAX));
                assert!(render::physical(&w,&mut clean,&mut cache,screen));
                assert!(!clean.contains(&u32::MAX));
                if scale==100{
                    assert!(render::render(&w,&mut dirty[1..],&mut cache,screen));
                    assert!(dirty[1..=count]==clean);
                    dirty.fill(u32::MAX);
                }
                for y in (-3..screen.h).step_by(73){
                    for x in (-9..screen.w).step_by(101){
                        let tile=Rect::new(x,y,101,73);
                        let region=grid.map(tile);
                        assert!(render::physical(&w,&mut dirty[1..],&mut cache,tile));
                        let stride=usize::from(d.width);
                        for row in region.y..region.bottom(){
                            let start=row as usize*stride+region.x as usize;
                            let end=start+region.w as usize;
                            if let Some(i)=clean[start..end].iter().zip(&dirty[1+start..1+end])
                                .position(|(a,b)|a!=b){
                                panic!("tile {tile:?} in {d:?} {theme:?} at {},{row}",region.x+i as i32);
                            }
                            if region.right()<i32::from(d.width){assert_eq!(dirty[end+1],u32::MAX);}
                        }
                    }
                }
                assert_eq!(dirty[0],u32::MAX);
                assert_eq!(dirty[count+1],u32::MAX);
                assert!(dirty[1..=count]==clean);
            }
        }
    }
}
