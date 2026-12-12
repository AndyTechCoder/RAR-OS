//! Device-neutral input routing. Controller frames and keyboard shortcuts
//! share the normal semantic action path. Hit testing uses rendered bounds.
#![forbid(unsafe_code)]
use super::{
    connector::{Frame,Event},display::{Contact,Error,Phase,TOUCH,POINTER,KEYBOARD},
    editor::Movement, layout::Scene, ui::{Action,App,Rect},
    workspace::{Failure,Focus,Resulting,Workspace},
};

#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub enum Key {
    Tab(bool), Enter, Escape, Backspace, Undo, Redo, Save, New, Switch(App),
    Move(Movement,bool), Scroll(bool), Recall, Delete,
}
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub enum Dispatch { Redraw(Rect), Mode, Save, Finish, Ignored }

fn activate(w:&mut Workspace<'_>,action:Action,now:u64,point:Option<(i32,i32)>)->Result<Dispatch,Failure>{
    let change=w.perform(action,now)?;
    match change{
        Resulting::Save=>return Ok(Dispatch::Save),
        Resulting::Unchanged=>return Ok(Dispatch::Ignored),
        Resulting::PlaceCaret=>if let Some((x,y))=point{
            let offset=Scene::new(w).position(x,y);
            w.note.select(offset,offset)?;
        },
        _=>(),
    }
    Ok(Dispatch::Redraw(Scene::new(w).g.screen))
}

pub fn contact(w:&mut Workspace<'_>,event:Contact,now:u64)->Result<Dispatch,Failure>{
    let old=w.cursor;
    if let Some(pos)=w.contact(event)?{
        let (x,y)=(i32::from(pos.x),i32::from(pos.y));
        if let Some(action)=Scene::new(w).hit(x,y){
            return activate(w,action,now,Some((x,y)));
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
        Event::Touch(x,y)|Event::Pointer(x,y)=>{
            let touch=matches!(frame.event,Event::Touch(..));
            let mut c=Contact{epoch,display:w.seat.active().id,device:if touch{TOUCH}else{POINTER},
                   slot:0,phase:if touch{Phase::Down}else{Phase::Move},position:super::display::Point{x,y}};
            if touch{contact(w,c,now)?;c.phase=Phase::Up;}
            contact(w,c,now)
        }
        Event::Text(device,text)=>{
            w.commit_text(epoch,device,text,now)?;
            Ok(Dispatch::Redraw(Scene::new(w).g.main))
        }
        Event::Change(change)=>{w.change(epoch,change)?;Ok(Dispatch::Mode)}
        Event::Stop=>Ok(Dispatch::Finish),
    }
}
pub fn key(w:&mut Workspace<'_>,epoch:u64,k:Key,now:u64)->Result<Dispatch,Failure>{
    if w.seat.epoch()!=epoch{return Err(Error::Stale.into());}
    if w.seat.inputs()&KEYBOARD==0{return Err(Error::Input.into());}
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
        Key::Move(m,extend)=>{
            w.navigate(epoch,m,extend)?;
            return Ok(Dispatch::Redraw(Scene::new(w).g.body));
        }
        Key::Scroll(up)=>if up{Action::Up}else{Action::Down},
        Key::Recall if w.focus==Focus::Command=>{
            w.terminal.recall();
            return Ok(Dispatch::Redraw(Scene::new(w).g.footer));
        }
        Key::Delete if w.focus==Focus::Editor && !w.read_only()=>{
            w.may_edit()?;
            w.note.delete(false,now)?;
            return Ok(Dispatch::Redraw(Scene::new(w).g.main));
        }
        _=>return Err(Failure::Unsupported),
    };
    activate(w,action,now,None)
}
