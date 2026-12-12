//! Device-neutral input routing. Controller frames and keyboard shortcuts
//! share the normal semantic action path. Hit testing uses rendered bounds.
#![forbid(unsafe_code)]
use super::{
    connector::{Frame,Event},display::{Contact,Error,Phase,TOUCH,POINTER,KEYBOARD},
    editor::Movement, gesture::{Change as Gesture,Press}, layout::Scene, ui::{Action,App,Rect},
    workspace::{Failure,Focus,Resulting,Workspace},
};

#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub enum Key {
    Tab(bool), Enter, Escape, Backspace, Undo, Redo, Save, New, Switch(App),
    Move(Movement,bool), Scroll(bool), Recall, Delete, SelectAll, Cut, Copy, Paste,
}
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub enum Dispatch { Redraw(Rect), Edit([Rect;4]), Mode, Save, Finish, Applications, Nearby, Ignored }

/// Keep insertion visible without renumbering logical offsets on resize.
/// For jumps across long paragraphs, scan the affected text once.
fn reveal(w:&mut Workspace<'_>)->Result<(),Failure>{
    let s=Scene::new(w);
    let at=w.note.position().caret;
    if s.rows().any(|r|r.start<=at && at<=r.end){return Ok(());}
    let text=w.note.text();
    let line=text[..at].rfind('\n').map_or(0,|i|i+1);
    let mut top=line;
    for row in super::layout::Rows::through(text,line,s.g.body,s.style.body){
        if row.start>at {break;}
        top=row.start;
        if row.end>at {break;}
    }
    w.note.scroll_to(top)?;
    Ok(())
}

fn edit(w:&mut Workspace<'_>,epoch:u64,device:u8,text:&str,now:u64)->Result<Dispatch,Failure>{
    if w.focus!=Focus::Editor||w.app()!=App::Notes{
        w.commit_text(epoch,device,text,now)?;
        #[cfg(rar_pad)]
        if w.focus==Focus::Calculator{return Ok(Dispatch::Redraw(super::keypad::readout(Scene::new(w).g)));}
        return Ok(Dispatch::Redraw(Scene::new(w).g.screen));
    }
    let old=w.note.position();
    let offer=w.share_available();
    let paste=w.can_paste();
    let controls=(!w.note.dirty(),w.note.can_undo(),w.note.can_redo());
    let first=Scene::new(w).rows().enumerate().find(|(_,row)|row.end>=old.selection().start);
    w.commit_text(epoch,device,text,now)?;
    reveal(w)?;
    let scene=Scene::new(w);
    let g=scene.g;
    // Clearing the selection also restores the header and title controls.
    if offer||!old.selection().is_empty()||paste!=w.can_paste(){return Ok(Dispatch::Redraw(g.screen));}
    let mut damage=[Rect::default();4];
    let new=w.note.position();
    let mut body=g.body;
    if old.top==new.top && let Some((i,prior))=first{
        let advance=scene.style.body.line();
        let delta=i as i32*advance;
        let y=(body.y+delta-2).max(body.y);
        let mut bottom=body.bottom();
        // Reuse unchanged later rows only if this edit is contained in
        // one row, both wraps end at the same suffix and no line was split.
        if old.selection().end<=prior.end && !text.contains(['\n','\r']) &&
           let Some(after)=scene.rows().nth(i) &&
           after.start==prior.start && after.end==prior.end-old.selection().len()+text.len() {
            bottom=bottom.min(body.y+delta+advance+2);
        }
        // Wrapping at a word boundary can pull text up from the next row.
        let top=if i==0{y}else{y-advance};
        body=Rect::new(body.x,top,body.w,bottom-top).clip(g.body);
    }
    damage[0]=body;
    if controls!=(!w.note.dirty(),w.note.can_undo(),w.note.can_redo()) {
        damage[1]=Rect::new(g.main.x,g.main.y,g.main.w,g.head);
        if g.wide{damage[2]=Rect::new(g.pane.x,g.pane.bottom()-60,g.pane.w,60);}
    }
    damage[3]=g.footer;
    Ok(Dispatch::Edit(damage))
}

fn activate(w:&mut Workspace<'_>,action:Action,now:u64,point:Option<(i32,i32)>)->Result<Dispatch,Failure>{
    // On the stable letter/symbol pages a key does not change the
    // keyboard itself. Use the same wrapping and edit damage as a hardware
    // text commitment. A one-shot page also needs its labels repainted.
    if let Action::Key(ch)=action && w.keyboard && w.dialog.is_none() &&
       w.focus==Focus::Editor && w.cursor.is_none() &&
       matches!(w.keys,super::keyboard::Keys::Letters|super::keyboard::Keys::Symbols) {
        w.captured.fill(None);
        let result=edit(w,w.seat.epoch(),TOUCH,ch.encode_utf8(&mut [0;4]),now);
        w.error=result.as_ref().err().copied();
        return result;
    }
    #[cfg(rar_pad)]
    let pad_edit=w.focus==Focus::Calculator&&w.cursor.is_none()&&
        matches!(action,Action::Calculate(_)|Action::Submit|Action::Erase);
    let had_share=w.share_available();
    let change=w.perform(action,now)?;
    #[cfg(rar_pad)]
    if pad_edit{return Ok(Dispatch::Redraw(super::keypad::readout(Scene::new(w).g)));}
    #[cfg(rar_pad)]
    if action==Action::InsertResult{reveal(w)?;}
    match change{
        Resulting::Nearby=>return Ok(Dispatch::Nearby),
        Resulting::Applications=>return Ok(Dispatch::Applications),
        Resulting::Save=>return Ok(Dispatch::Save),
        Resulting::Unchanged if had_share=>return Ok(Dispatch::Redraw(Scene::new(w).g.screen)),
        Resulting::Unchanged=>return Ok(Dispatch::Ignored),
        Resulting::PlaceCaret=>if let Some((x,y))=point{
            let offset=Scene::new(w).position(x,y);
            w.note.select(offset,offset)?;
        },
        _=>(),
    }
    if w.focus==Focus::Editor&&matches!(action,Action::Key(_)|Action::Erase|Action::Submit|
                                        Action::Undo|Action::Redo|Action::Keyboard|Action::CutText|
                                        Action::CopyText|Action::PasteText|Action::EndSelection){
        reveal(w)?;
    }
    Ok(Dispatch::Redraw(Scene::new(w).g.screen))
}

pub fn contact(w:&mut Workspace<'_>,event:Contact,now:u64)->Result<Dispatch,Failure>{
    let old=w.cursor;
    let slot=if event.device==POINTER{10}else{usize::from(event.slot)};
    let logical=match w.contact(event){
        Ok(p)=>p,
        Err(e)=>{
            // Do not let a duplicate press or invalid motion activate
            // an earlier tap. Obsolete frames do not affect a live seat.
            if event.epoch==w.seat.epoch() && event.display==w.seat.active().id &&
               matches!((event.device,event.slot),(TOUCH,0..=9)|(POINTER,0)){
                w.captured[slot]=None;
            }
            return Err(e);
        }
    };
    match event.phase{
        Phase::Cancel=>w.captured[slot]=None,
        Phase::Down=>{
            // The seat clips both ends of the gesture to the same grid.
            w.captured[slot]=logical.map(|p|Press::begin(w,p,now));
        }
        Phase::Move|Phase::Up=>{
            if let (Some(pos),Some(mut press))=(logical,w.captured[slot].take()){
                let up=event.phase==Phase::Up;
                let result=press.update(w,pos,event.device==TOUCH,up,now)?;
                if !up{w.captured[slot]=Some(press);}
                match result{
                    Gesture::Tap(action)=>{
                        let change=activate(w,action,now,Some((pos.x.into(),pos.y.into())))?;
                        if change!=Dispatch::Ignored{return Ok(change);}
                    }
                    Gesture::View=>return Ok(Dispatch::Redraw(Scene::new(w).g.screen)),
                    Gesture::None=>(),
                }
            }
        }
    }
    if old!=w.cursor{
        let region=|p:super::display::Point|Rect::new(i32::from(p.x)-2,i32::from(p.y)-2,19,23);
        let damage=match (old,w.cursor){
            (Some(p),None)|(None,Some(p))=>region(p),
            (Some(a),Some(b))=>{
                let a=region(a);
                let b=region(b);
                let (x,y)=(a.x.min(b.x),a.y.min(b.y));
                Rect::new(x,y,a.right().max(b.right())-x,a.bottom().max(b.bottom())-y)
            }
            _=>return Ok(Dispatch::Ignored),
        };
        return Ok(Dispatch::Redraw(damage));
    }
    Ok(Dispatch::Ignored)
}
pub fn frame(w:&mut Workspace<'_>,frame:Frame<'_>,now:u64)->Result<Dispatch,Failure>{
    let epoch=frame.epoch;
    if w.seat.epoch()!=epoch{return Err(Error::Stale.into());}
    match frame.event {
        Event::Contact{device,slot,phase,position}=>{
            let display=w.seat.active().id;
            contact(w,Contact{epoch,display,device,slot,phase,position},now)
        }
        Event::Touch(x,y)|Event::Pointer(x,y)|Event::Click(x,y)=>{
            let touch=matches!(frame.event,Event::Touch(..));
            let click=!matches!(frame.event,Event::Pointer(..));
            let mut c=Contact{epoch,display:w.seat.active().id,device:if touch{TOUCH}else{POINTER},
                   slot:0,phase:if click{Phase::Down}else{Phase::Move},position:super::display::Point{x,y}};
            if !click{return contact(w,c,now);}
            // A bundled click can move the cursor on Down, then perform
            // no action on Up. Keep both old and new cursor bounds.
            let down=contact(w,c,now)?;
            c.phase=Phase::Up;
            match contact(w,c,now)?{
                Dispatch::Ignored=>Ok(down),
                changed=>Ok(changed),
            }
        }
        Event::Text(device,text)=>edit(w,epoch,device,text,now),
        Event::Change(change)=>{w.change(epoch,change)?;Ok(Dispatch::Mode)}
        Event::Scale(scale)=>{
            if !matches!(scale,100|110|125){return Err(Error::Mode.into());}
            let mut d=w.seat.active();
            d.scale=scale;
            w.change(epoch,super::display::Change::Mode(d))?;
            Ok(Dispatch::Mode)
        }
        Event::Key(code)=>{
            let k=match code{
                1=>Key::Enter,2=>Key::Escape,3=>Key::Tab(false),4=>Key::Tab(true),5=>Key::Backspace,
                6=>Key::Undo,7=>Key::Redo,8=>Key::Save,9=>Key::New,10..=15|21..=26=>Key::Move(
                    [Movement::Left,Movement::Right,Movement::Up,Movement::Down,Movement::Start,Movement::End]
                    [usize::from(code-if code>=21{21}else{10})],code>=21),
                27=>Key::SelectAll,28=>Key::Cut,29=>Key::Copy,30=>Key::Paste,
                16=>Key::Scroll(true),17=>Key::Scroll(false),18=>Key::Delete,19=>Key::Recall,
                #[cfg(rar_pad)] 35=>Key::Switch(App::Calculator),
                31..=34=>Key::Switch(App::ALL[usize::from(code-31)]),
                _=>return Err(Failure::Unsupported),
            };
            key(w,epoch,k,now)
        }
        Event::Stop=>Ok(Dispatch::Finish),
    }
}
pub fn key(w:&mut Workspace<'_>,epoch:u64,k:Key,now:u64)->Result<Dispatch,Failure>{
    if w.seat.epoch()!=epoch{return Err(Error::Stale.into());}
    if w.seat.inputs()&KEYBOARD==0{return Err(Error::Input.into());}
    w.captured.fill(None);
    let action=match k{
        Key::Tab(reverse)=>{
            let scene=Scene::new(w);
            let count=scene.count();
            if count==0{return Ok(Dispatch::Ignored);}
            let prior=match w.focus{
                Focus::Control(action)=>scene.index_of(action),
                _=>None,
            };
            let next=match prior{
                Some(i) if reverse=>(i+count-1)%count,
                Some(i)=>(i+1)%count,
                _ if reverse=>count-1,
                _=>0,
            };
            w.focus=Focus::Control(scene.action_at(next).ok_or(Failure::Busy)?);
            return Ok(Dispatch::Redraw(Scene::new(w).g.screen));
        }
        Key::Enter=>match w.focus{
            Focus::Control(action)=>{
                Scene::new(w).index_of(action).ok_or(Failure::Busy)?;
                action
            }
            _=>Action::Submit,
        }
        Key::Escape=>Action::Back,
        Key::Backspace=>Action::Erase,
        Key::Undo=>Action::Undo, Key::Redo=>Action::Redo, Key::Save=>Action::Save,
        Key::New=>Action::New,Key::Switch(a)=>Action::Switch(a),
        Key::SelectAll if w.focus==Focus::Editor=>Action::SelectText,
        Key::Cut if w.focus==Focus::Editor=>Action::CutText,
        Key::Copy if w.focus==Focus::Editor=>Action::CopyText,
        Key::Paste if w.focus==Focus::Editor=>Action::PasteText,
        Key::Move(m,extend)=>{
            let previous=w.note.position();
            let prior=previous.top;
            w.navigate(epoch,m,extend)?;
            reveal(w)?;
            let g=Scene::new(w).g;
            if !previous.selection().is_empty() || !w.note.position().selection().is_empty(){
                return Ok(Dispatch::Redraw(g.screen));
            }
            if w.note.position().top!=prior{
                return Ok(Dispatch::Edit([g.body,g.footer,Rect::default(),Rect::default()]));
            }
            return Ok(Dispatch::Redraw(g.body));
        }
        Key::Scroll(up)=>if up{Action::Up}else{Action::Down},
        Key::Recall if w.focus==Focus::Command=>{
            if !w.terminal.can_recall(){return Ok(Dispatch::Ignored);}
            Action::Recall
        }
        Key::Delete if w.focus==Focus::Editor && !w.read_only()=>{
            w.may_edit()?;
            w.note.delete(false,now)?;
            reveal(w)?;
            // A clean document becoming dirty also changes sidebar actions.
            return Ok(Dispatch::Redraw(Scene::new(w).g.screen));
        }
        _=>return Err(Failure::Unsupported),
    };
    activate(w,action,now,None)
}

#[cfg(test)]
mod tests{
    use super::*;
    use super::super::{display::{Change,Display,Point},font::Cache,render::render,workspace::EXTERNAL};
    fn order(w:&mut Workspace<'_>,event:Event<'_>,now:u64)->Result<Dispatch,Failure>{
        frame(w,Frame{epoch:w.seat.epoch(),event},now)
    }
    fn check_damage(w:&Workspace<'_>,cache:&mut Cache,prior:&mut [u32],d:Dispatch){
        let area=Scene::new(w).g.screen;
        match d{
            Dispatch::Edit(regions)=>for r in regions{
                if !r.empty(){assert!(render(w,prior,cache,r));}
            }
            Dispatch::Mode=>assert!(render(w,prior,cache,area)),
            Dispatch::Redraw(r)=>assert!(render(w,prior,cache,r)),
            _=>(),
        }
        let mut reference=vec![0;(area.w*area.h)as usize];
        assert!(render(w,&mut reference,cache,area));
        if let Some((i,_))=reference.iter().zip(prior).enumerate().find(|(_, (a,b))|**a!=**b){
            panic!("damage mismatch at {},{} for {d:?}",i%area.w as usize,i/area.w as usize);
        }
    }

    #[test]
    fn bundled_click_repaints_blank_destinations_without_pointer_motion(){
        let (mut docs,mut buf)=([0;4096],[0;4096]);
        let mut w=Workspace::sample(1,&mut docs,&mut buf).unwrap();
        let mut cache=Cache::new();
        let mut pixels=vec![0;640*480];
        order(&mut w,Event::Change(Change::Dock(EXTERNAL,KEYBOARD|POINTER)),1).unwrap();
        check_damage(&w,&mut cache,&mut pixels,Dispatch::Mode);
        for (x,y) in [(2,180),(620,340),(1,1),(639,479)]{
            let d=order(&mut w,Event::Click(x,y),2).unwrap();
            assert!(matches!(d,Dispatch::Redraw(_)));
            check_damage(&w,&mut cache,&mut pixels,d);
        }
        assert_eq!(order(&mut w,Event::Click(639,479),3),Ok(Dispatch::Ignored));
    }
    #[test]
    fn dirty_regions_match_repaint(){
        let (mut docs,mut buf)=([0;4096],[0;4096]);
        let mut w=Workspace::sample(1,&mut docs,&mut buf).unwrap();
        let mut cache=Cache::new();
        let mut pixels=vec![0;640*480];
        check_damage(&w,&mut cache,&mut pixels,Dispatch::Mode);
        for event in [Event::Touch(277,208),Event::Text(TOUCH,"74c28501"),
                      Event::Change(Change::Dock(EXTERNAL,KEYBOARD|POINTER)),
                      Event::Pointer(526,219),Event::Text(KEYBOARD," ·"),
                      Event::Pointer(6,7),Event::Pointer(88,430),Event::Text(KEYBOARD,"é ✨"),
                      Event::Change(Change::Undock(2,TOUCH)),Event::Text(TOUCH," here and there")]{
            let d=order(&mut w,event,3).unwrap();
            check_damage(&w,&mut cache,&mut pixels,d);
        }
        for i in 0..28{
            let fragment=if i%3==0{"added " }else{"words."};
            let d=order(&mut w,Event::Text(TOUCH,fragment),4).unwrap();
            check_damage(&w,&mut cache,&mut pixels,d);
        }
    }
    #[test]
    fn scrolling_a_long_note_and_deleting_refresh_the_surrounding_controls(){
        let (mut docs,mut buf)=([0;8192],[0;8192]);
        let mut w=Workspace::sample(1,&mut docs,&mut buf).unwrap();
        let mut cache=Cache::new();
        let mut pixels=vec![0;640*480];
        order(&mut w,Event::Change(Change::Dock(EXTERNAL,KEYBOARD|POINTER)),1).unwrap();
        w.commit_text(2,KEYBOARD,&"One line\n".repeat(60),2).unwrap();
        w.save(|_|Ok(())).unwrap();
        w.note.select(0,0).unwrap();
        check_damage(&w,&mut cache,&mut pixels,Dispatch::Mode);
        for code in [15,14,18,15,14]{
            let d=order(&mut w,Event::Key(code),3).unwrap();
            check_damage(&w,&mut cache,&mut pixels,d);
            assert_eq!(w.note.position().top>0,code==15);
        }
        assert!(w.note.dirty());
    }
    #[test]
    fn semantic_focus_does_not_move_to_another_action(){
        let (mut docs,mut buf)=([0;4096],[0;4096]);
        let mut w=Workspace::sample(1,&mut docs,&mut buf).unwrap();
        w.focus=Focus::Control(Action::Keyboard);
        order(&mut w,Event::Change(Change::Dock(EXTERNAL,KEYBOARD|POINTER)),1).unwrap();
        assert_eq!(key(&mut w,2,Key::Enter,2),Err(Failure::Busy));
        assert_eq!(w.app(),App::Notes);
        key(&mut w,2,Key::Tab(false),2).unwrap();
        assert_eq!(w.focus,Focus::Control(Action::Switch(App::Notes)));
        key(&mut w,2,Key::Tab(false),2).unwrap();
        key(&mut w,2,Key::Enter,2).unwrap();
        assert_eq!(w.app(),App::Files);
    }
    #[test]
    fn restore_a_file_or_ancestor_before_edit(){
        let (mut docs,mut buf)=([0;4096],[0;4096]);
        let mut w=Workspace::sample(1,&mut docs,&mut buf).unwrap();
        w.switch(App::Files).unwrap();
        w.perform(Action::Trash,2).unwrap();
        w.switch(App::Notes).unwrap();
        for a in [Action::Erase,Action::Redo,Action::Undo,Action::Key('x')]{
            assert_eq!(w.perform(a,2),Err(Failure::ReadOnly));
        }
        w.switch(App::Files).unwrap();
        w.perform(Action::Restore(2),3).unwrap();
        assert_eq!(w.note.version(),3);
        w.switch(App::Terminal).unwrap();
        w.command("trash Journal",4).unwrap();
        assert!(!w.note_available());
        w.command("restore 1",5).unwrap();
        w.command("open 'Journal/Coast path'",6).unwrap();
        w.perform(Action::Key('X'),6).unwrap();
        w.save(|_|Ok(())).unwrap();
        assert_eq!(w.docs().get(2).unwrap().version,4);
    }
    #[test]
    fn invalid_or_duplicate_names_disable_both_submit_buttons(){
        let (mut docs,mut buf)=([0;8192],[0;8192]);
        let mut w=Workspace::sample(1,&mut docs,&mut buf).unwrap();
        w.perform(Action::New,1).unwrap();
        for (name,hint) in [("",Some("Enter a name")),("Coast path",Some("Name already in use")),
                            (" / ",Some("Choose a different name")),("Another",None)]{
            w.field.clear();
            if !name.is_empty(){order(&mut w,Event::Text(TOUCH,name),2).unwrap();}
            let scene=Scene::new(&w);
            let mut buttons=vec![];
            let mut observed=None;
            scene.visit(|c|{
                if c.node.action==Action::Submit{buttons.push(c.node);}
                if c.look==super::super::layout::Look::Hint{observed=Some(c.node.name);}
            });
            assert_eq!(observed,hint);
            assert_eq!(buttons.len(),2);
            for n in buttons{
                assert_eq!(n.enabled,hint.is_none());
                let (x,y)=n.bounds.center();
                assert_eq!(scene.hit(x,y),hint.is_none().then_some(Action::Submit));
            }
        }
        w.perform(Action::Submit,3).unwrap();
        assert_eq!(w.title(),"Another");
    }

    #[test]
    fn ordinary_key_taps_skip_the_keyboard_pixels(){
        let (mut docs,mut buf)=([0;8192],[0;8192]);
        let mut w=Workspace::sample(1,&mut docs,&mut buf).unwrap();
        let mut cache=Cache::new();
        let mut prior=vec![0;320*480];
        w.save(|_|Ok(())).unwrap();
        w.perform(Action::Keyboard,0).unwrap();
        check_damage(&w,&mut cache,&mut prior,Dispatch::Mode);
        for ch in "type several words on screen and keep on going with a longer paragraph".chars(){
            let scene=Scene::new(&w);
            let keys=scene.g.keyboard;
            let mut target=Rect::default();
            scene.visit(|c|if c.node.action==Action::Key(ch){target=c.node.bounds});
            assert!(!target.empty());
            let (x,y)=target.center();
            let d=order(&mut w,Event::Touch(x as u16,y as u16),3).unwrap();
            let Dispatch::Edit(regions)=d else{panic!("full update");};
            assert!(regions.iter().all(|r|r.clip(keys).empty()));
            check_damage(&w,&mut cache,&mut prior,d);
        }
    }

    #[test]
    fn native_touch_fields_share_keys_without_carrying_state(){
        use super::super::keyboard::Keys;
        use Action::*;
        fn tap(w:&mut Workspace<'_>,a:Action,time:u64){
            let scene=Scene::new(w);
            let mut bounds=Rect::default();
            scene.visit(|c|if c.node.action==a&&c.interactive(){bounds=c.node.bounds});
            assert!(!bounds.empty(),"{a:?}");
            let (x,y)=bounds.center();
            assert_eq!(scene.hit(x,y),Some(a));
            let scale=w.seat.active().scale as i32;
            order(w,Event::Touch((x*scale/100) as u16,(y*scale/100) as u16),time).unwrap();
        }
        for scale in [100,110,125]{
            let (mut docs,mut buf)=([0;8192],[0;8192]);
            let mut w=Workspace::sample(1,&mut docs,&mut buf).unwrap();
            order(&mut w,Event::Scale(scale),1).unwrap();
            tap(&mut w,Keyboard,1);
            assert!(w.keyboard);
            for key in [Shift,Key('C'),Key('a'),Key('f'),Layer,Shift,Key('é'),Layer,Key('!'),Key('!'),Erase,Layer]{
                tap(&mut w,key,2);
            }
            assert!(w.note.text().starts_with("Café!"));
            let draft=w.continuity();
            assert_eq!(Scene::new(&w).index_of(New),Option::None);
            assert_eq!(w.perform(New,3),Err(Failure::Busy));
            assert_eq!(w.continuity(),draft);
            for i in 0..20{
                tap(&mut w,Submit,3+i);
                tap(&mut w,Key('x'),3+i);
                let at=w.note.position().caret;
                assert!(Scene::new(&w).rows().any(|r|r.start<=at&&r.end>=at));
            }
            tap(&mut w,Shift,24);
            let editing=w.continuity();
            order(&mut w,Event::Change(Change::Dock(EXTERNAL,KEYBOARD|POINTER)),25).unwrap();
            assert_eq!(editing,w.continuity());
            assert!(!w.keyboard&&w.keys==Keys::Letters);
            order(&mut w,Event::Change(Change::Undock(2,TOUCH)),26).unwrap();
            w.save(|_|Ok(())).unwrap();
            if scale==100 {tap(&mut w,Switch(App::Files),26);}
            tap(&mut w,New,27);
            tap(&mut w,Layer,27);
            tap(&mut w,Keyboard,27);
            assert!(!w.keyboard);
            tap(&mut w,FocusField,27);
            assert!(w.keyboard&&w.keys==Keys::Letters);
            for key in [Shift,Key('N'),Key('2'),Layer,Key('-'),Layer,Shift,Key('B'),Submit]{tap(&mut w,key,28);}
            assert_eq!(w.title(),"N2-B");
            assert!(!w.keyboard);
            tap(&mut w,Switch(App::Terminal),29);
            for key in [Keyboard,Key('p'),Key('w'),Key('d'),Submit,Layer,Keyboard]{tap(&mut w,key,30);}
            assert!(!w.terminal.output.as_str().is_empty());
            assert!(!w.keyboard&&w.keys==Keys::Letters);
            assert!(w.note.text().is_empty());
        }
    }

    #[test]
    fn only_the_visible_file_is_an_action_target(){
        for scale in [100,110,125]{
            let (mut docs,mut buf)=([0;16384],[0;4096]);
            let mut w=Workspace::sample(1,&mut docs,&mut buf).unwrap();
            w.switch(App::Terminal).unwrap();
            for i in 0..20{w.command(&format!("touch Journal/File{i}"),1).unwrap();}
            w.switch(App::Files).unwrap();
            order(&mut w,Event::Scale(scale),2).unwrap();
            assert_eq!(w.selected,2);
            assert!(Scene::new(&w).shows_file(2));
            for _ in 0..30{w.perform(Action::Down,3).unwrap();}
            let (start,limit,n)=Scene::new(&w).file_window();
            assert_eq!((start,start+n),(limit,24));
            assert_eq!(Scene::new(&w).index_of(Action::Down),None);
            for a in [Action::Rename,Action::Trash,Action::Copy]{
                assert_eq!(Scene::new(&w).index_of(a),None);
                assert_eq!(w.perform(a,4),Err(Failure::Busy));
            }
            assert_eq!(w.docs().get(2).unwrap().name,"Coast path");
            assert_eq!(w.docs().list(w.folder).unwrap().count(),24);
            order(&mut w,Event::Change(Change::Dock(EXTERNAL,KEYBOARD|POINTER)),5).unwrap();
            let (start,_,n)=Scene::new(&w).file_window();
            assert_eq!(start+n,24);
            for _ in 0..30{order(&mut w,Event::Key(16),6).unwrap();}
            assert_eq!(Scene::new(&w).index_of(Action::Up),None);
            let name="é".repeat(31);
            w.perform(Action::Rename,7).unwrap();
            w.field.clear();
            order(&mut w,Event::Text(KEYBOARD,&name),7).unwrap();
            w.perform(Action::Submit,8).unwrap();
            for end in [" copy"," copy 2"]{
                w.perform(Action::Select(2),9).unwrap();
                w.perform(Action::Copy,10).unwrap();
                assert!(Scene::new(&w).shows_file(w.selected));
                let file=w.docs().get(w.selected).unwrap();
                assert!(file.name.ends_with(end));
                assert_eq!(file.data,w.docs().get(2).unwrap().data);
                assert_eq!(w.docs().get(2).unwrap().name,name);
                for _ in 0..30{w.perform(Action::Up,11).unwrap();}
            }
            w.perform(Action::NewFolder,12).unwrap();
            order(&mut w,Event::Text(KEYBOARD,"New folder"),12).unwrap();
            w.perform(Action::Submit,12).unwrap();
            assert!(Scene::new(&w).shows_file(w.selected));
            w.perform(Action::Trash,13).unwrap();
            assert_eq!(Scene::new(&w).index_of(Action::Down),None);
            w.perform(Action::ToggleTrash,14).unwrap();
            let (start,limit,_)=Scene::new(&w).file_window();
            assert_eq!((start,limit),(0,0));
            for a in [Action::Rename,Action::Trash,Action::Copy,Action::Up,Action::Down]{
                assert!(Scene::new(&w).index_of(a).is_none());
            }
        }
    }

    #[test]
    fn terminal_scroll_recall_and_edit_cross_displays(){
        for scale in [100,110,125]{
            let (mut docs,mut buf)=([0;16384],[0;4096]);
            let mut w=Workspace::sample(1,&mut docs,&mut buf).unwrap();
            w.switch(App::Terminal).unwrap();
            for i in 0..21 {w.command(&format!("touch Journal/résumé-{i}"),1).unwrap();}
            order(&mut w,Event::Scale(scale),2).unwrap();
            order(&mut w,Event::Text(TOUCH,"ls Journal"),2).unwrap();
            w.perform(Action::Submit,2).unwrap();
            assert!(w.terminal.can_recall());
            let mut starts=vec![];
            while Scene::new(&w).index_of(Action::Down).is_some(){
                starts.push(w.terminal.top);
                w.perform(Action::Down,3).unwrap();
                assert!(w.terminal.output.as_str().is_char_boundary(w.terminal.top));
                assert!(starts.len()<26);
            }
            assert!(starts.len()>8);
            let mut text=None;
            Scene::new(&w).visit(|c|if c.look==super::super::layout::Look::Output{text=Some(c.node.name)});
            let s=Scene::new(&w);
            let text=text.unwrap();
            assert!(text.ends_with("résumé-20\n"));
            let last=super::super::layout::Rows::new(text,0,s.g.body,s.style.body).last().unwrap();
            assert_eq!(&text[last],"résumé-20");
            while let Some(prior)=starts.pop(){
                w.perform(Action::Up,4).unwrap();
                assert_eq!(w.terminal.top,prior);
            }
            w.perform(Action::Down,4).unwrap();
            let prior=w.terminal.top;
            order(&mut w,Event::Change(Change::Dock(EXTERNAL,KEYBOARD|POINTER)),5).unwrap();
            order(&mut w,Event::Key(19),6).unwrap();
            assert_eq!(w.terminal.input.as_str(),"ls Journal");
            assert_eq!(w.terminal.top,prior);
            assert!(Scene::new(&w).index_of(Action::Recall).is_none());
            order(&mut w,Event::Text(KEYBOARD,"/"),7).unwrap();
            assert_eq!(order(&mut w,Event::Key(19),8).unwrap(),Dispatch::Ignored);
            assert_eq!(w.terminal.input.as_str(),"ls Journal/");
            order(&mut w,Event::Key(5),9).unwrap();
            order(&mut w,Event::Key(1),10).unwrap();
            assert_eq!(w.terminal.top,0);
            assert_eq!(w.terminal.input.as_str(),"");
            assert!(w.terminal.can_recall());
        }
    }

    #[test]
    fn wrap_scroll_both_directions(){
        let (mut docs,mut buf)=([0;4096],[0;4096]);
        let mut w=Workspace::sample(1,&mut docs,&mut buf).unwrap();
        w.note.select(0,w.note.text().len()).unwrap();
        w.note.insert(&"α βϝ🚀 ".repeat(128),2).unwrap();
        w.note.scroll_to(0).unwrap();
        let mut positions=vec![0];
        while Scene::new(&w).step(true)!=w.note.position().top{
            w.perform(Action::Down,4).unwrap();
            positions.push(w.note.position().top);
            assert!(positions.len()<100);
        }
        assert!(positions.len()>10);
        positions.pop();
        while let Some(last)=positions.pop(){
            w.perform(Action::Up,5).unwrap();
            assert_eq!(w.note.position().top,last);
        }
    }
    #[test]
    fn scaled_targets_and_input_races(){
        let (mut docs,mut buf)=([0;4096],[0;4096]);
        let mut w=Workspace::sample(1,&mut docs,&mut buf).unwrap();
        let mut down=Contact{epoch:1,display:1,device:TOUCH,phase:Phase::Down,
                     position:Point{x:121,y:460},slot:0};
        contact(&mut w,down,1).unwrap();
        w.change(1,Change::Mode(Display{id:1,width:480,height:720,scale:150})).unwrap();
        down.phase=Phase::Up;
        assert!(contact(&mut w,down,2).is_err());
        assert_eq!(w.app(),App::Notes);
        let point=Point{x:181,y:690};
        for phase in [Phase::Down,Phase::Up]{
            contact(&mut w,Contact{epoch:2,phase,position:point,..down},3).unwrap();
        }
        assert_eq!(w.app(),App::Files);
    }

    #[test]
    fn tab_reaches_all_actions_and_fields_after_docking(){
        let (mut docs,mut buf)=([0;4096],[0;4096]);
        let mut w=Workspace::sample(1,&mut docs,&mut buf).unwrap();
        w.change(1,Change::Dock(EXTERNAL,KEYBOARD|POINTER)).unwrap();
        for app in App::ALL{
            w.switch(app).unwrap();
            let count=Scene::new(&w).count();
            for rev in [false,true]{
                let mut seen=Vec::new();
                for _ in 0..count {
                    key(&mut w,2,Key::Tab(rev),3).unwrap();
                    assert!(!seen.contains(&w.focus),"{app:?} {rev:?} {:?}",w.focus);
                    seen.push(w.focus);
                }
                assert_eq!(seen.len(),count);
            }
        }
        w.switch(App::Files).unwrap();
        key(&mut w,2,Key::New,2).unwrap();
        key(&mut w,2,Key::Tab(false),2).unwrap();
        assert_eq!(w.focus,Focus::Control(Action::FocusField));
        key(&mut w,2,Key::Enter,2).unwrap();
        assert_eq!(w.focus,Focus::Dialog);
        w.commit_text(2,KEYBOARD,"Title",4).unwrap();
        key(&mut w,2,Key::Enter,4).unwrap();
        assert_eq!(w.title(),"Title");
    }
    #[test]
    fn last_partial_column_receives_both_sides_of_a_tap(){
        let (mut docs,mut buf)=([0;4096],[0;4096]);
        let mut w=Workspace::sample(1,&mut docs,&mut buf).unwrap();
        order(&mut w,Event::Scale(110),1).unwrap();
        let g=Scene::new(&w).g;
        assert_eq!(g.screen.w,290);
        assert_eq!(Scene::new(&w).hit(289,g.nav.center().1),Some(Action::Switch(App::Settings)));
        order(&mut w,Event::Touch(319,453),2).unwrap();
        assert_eq!(w.app(),App::Settings);
    }

    #[test]
    fn drags_do_not_activate_another_target(){
        let (mut docs,mut buf)=([0;4096],[0;4096]);
        let mut w=Workspace::sample(1,&mut docs,&mut buf).unwrap();
        let event=Contact{epoch:1,display:1,device:TOUCH,slot:0,phase:Phase::Down,
                          position:Point{x:30,y:450}};
        contact(&mut w,event,2).unwrap();
        contact(&mut w,Contact{position:Point{x:100,y:450},phase:Phase::Up,..event},3).unwrap();
        assert_eq!(w.app(),App::Notes);
    }
}
