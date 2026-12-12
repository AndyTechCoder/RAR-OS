//! Semantic layout. All pointer, keyboard, accessibility and drawing paths
//! consume the same nodes in the same order. No device addresses.
#![forbid(unsafe_code)]
use super::{
    display::TOUCH, editor::cluster_len, font::Face, theme::Style,
    ui::{App,Action,Node,Rect,Role,Theme}, workspace::{Dialog,Focus,Workspace},
};
use core::ops::Range;

#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub struct Geometry{
    pub screen:Rect,pub window:Rect,pub pane:Rect,pub main:Rect,
    pub nav:Rect,pub title:Rect,pub cover:Rect,pub body:Rect,pub footer:Rect,
    pub keyboard:Rect,pub modal:Rect,pub wide:bool,pub head:i32,pub hit:i32,
}
impl Geometry {
    pub fn new(w:&Workspace<'_>,style:Style)->Self{
        let l=w.seat.layout();
        let width=i32::from(l.width);
        let height=i32::from(l.height);
        let screen=Rect::new(0,0,width,height);
        let hit=i32::from(l.target);
        let wide=l.sidebar!=0 && height>=360;
        let key_h=if w.keyboard && w.seat.inputs()&TOUCH!=0{super::keyboard::bounds(screen).h}else{0};
        let keyboard=Rect::new(0,height-key_h,width,key_h);
        let usable=height-key_h;
        let dock_width=14+50*(w.applications().len()as i32+i32::from(w.app_library));
        let nav=if key_h>0{Rect::default()}
            else if wide {Rect::new((width-dock_width)/2,height-72,dock_width,58)}
            else {Rect::new(0,height-64,width,64)};
        let end=if key_h>0{usable}else{nav.y};
        let window=if wide{
            let ww=(width-width/10).clamp(512,1080);
            let wh=(end-60).clamp(174,782);
            Rect::new((width-ww)/2,(end-wh)/2+12,ww,wh)
        }else{Rect::new(0,0,width,end)};
        let side=if wide{i32::from(l.sidebar).min(window.w/3)}else{0};
        let pane=Rect::new(window.x,window.y,side,window.h);
        let main=Rect::new(window.x+side,window.y,window.w-side,window.h);
        let inset=if wide{style.inset+4}else{style.inset};
        let head=if wide{42}else{48};
        let base=main.y+head+if wide{1}else{4};
        let title=Rect::new(main.x+inset,base,main.w-2*inset,36);
        let controls=if main.h>=220 {hit.max(40)}else{0};
        let footer=Rect::new(main.x+4,main.bottom()-controls-4,main.w-8,controls);
        let show=style.cover&&w.app()==App::Notes&&w.gallery==w.note.document()&&
                 main.h>=304&&key_h==0 && !style.large;
        let cover=if show{
            let h=if wide{(main.h/4).clamp(70,174)}else{(main.h/5).clamp(70,140)};
            Rect::new(title.x,title.bottom()+10,title.w,h)
        }else{Rect::default()};
        let top=if !show{title.bottom()+style.gap}else{cover.bottom()+14};
        let body=Rect::new(title.x,top,title.w,(footer.y-top-1).max(0));
        let mw=width.min(388)-20;
        let mh=usable.min(162)-8;
        let modal=Rect::new((width-mw)/2,(usable-mh)/2,mw,mh);
        Self{screen,window,pane,main,nav,title,cover,body,footer,keyboard,modal,wide,head,hit}
    }
}
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub enum Look{
    Title,Label,Status,Tab(App),Library,Paper,Picture,Editor,Icon,Side,SideItem,Command,Output,Item,
    Switch,Button,Key,Dialog,TextField,Hint,Selection,
    #[cfg(rar_pad)] Pad,
}
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub struct Cell<'a>{pub node:Node<'a>,pub look:Look}
fn cell(name:&str,role:Role,bounds:Rect,action:Action,look:Look)->Cell<'_>{
    Cell{node:Node::new(name,role,bounds,action),look}
}
fn button(name:&str,bounds:Rect,action:Action)->Cell<'_>{
    cell(name,Role::Button,bounds,action,Look::Icon)
}
impl Cell<'_>{
    fn enabled(self,b:bool)->Self{Self{node:self.node.enabled(b),..self}}
    fn selected(self,b:bool)->Self{Self{node:self.node.selected(b),..self}}
    pub fn interactive(self)->bool{self.node.enabled&&self.node.action!=Action::None&&!self.node.bounds.empty()}
}

pub struct Scene<'a,'b>{
    pub w:&'a Workspace<'b>,pub style:Style,pub g:Geometry,
}
impl<'a,'b> Scene<'a,'b>{
    pub fn new(w:&'a Workspace<'b>)->Self{
        let style=Style::from(w.preferences);
        Self{w,style,g:Geometry::new(w,style)}
    }
    pub fn visit(&self,mut visit:impl FnMut(Cell<'a>)){
        let w=self.w;
        let g=self.g;
        let mut push=|mut c:Cell<'a>|{
            if w.dialog.is_some(){c.node.enabled=false;}
            if !c.node.bounds.empty(){visit(c);}
        };
        if !g.nav.empty(){
            let l=if g.wide{g.nav.inset(7,4)}else{g.nav};
            // The library also contains every installed client. At the
            // narrowest size keep full-width targets for the core four.
            let apps=w.applications();
            let visible=if w.app_library&&l.w<264{App::ALL.len()}else{apps.len()};
            let n=visible as i32+i32::from(w.app_library);
            let tab=|i:i32|Rect::new(l.x+l.w*i/n,l.y,l.w*(i+1)/n-l.w*i/n,l.h);
            if w.app_library{push(cell("Apps",Role::Button,tab(n-1),Action::Applications,Look::Library));}
            for &app in &apps[..visible]{
                let b=tab(app.index()as i32);
                push(cell(app.name(),Role::Button,b,Action::Switch(app),Look::Tab(app)).selected(w.app()==app));
            }
        }
        let m=g.main;
        let hit=g.hit.max(if g.wide{36}else{44});
        let top=|i:i32|Rect::new(m.right()-6-hit*(i+1),m.y+(g.head-hit)/2,hit,hit);
        let bottom=|i:i32|Rect::new(g.footer.right()-6-hit*(i+1),g.footer.y,hit,g.footer.h);
        let writable=!w.read_only();
        let editable=w.may_edit().is_ok();
        if g.wide{
            let p=g.pane.inset(10,6);
            let h=hit.max(35);
            push(cell(w.app().name(),Role::Heading,Rect::new(p.x+8,p.y,p.w-12,h),Action::None,Look::Side));
            if w.app()==App::Notes{
                let mut y=p.y+h+20;
                if let Ok(files)=w.docs().list(w.note_folder()){
                    for file in files.filter(|f|!f.directory){
                        if y+h+10>p.bottom()-h {break;}
                        push(cell(file.name,Role::Item,Rect::new(p.x,y,p.w,h+5),Action::Open(file.id),Look::SideItem)
                            .selected(file.id==w.note.document()));
                        y+=h+9;
                    }
                }
                push(cell("New note",Role::Button,Rect::new(p.x,p.bottom()-h,p.w,h),Action::New,Look::Button)
                    .enabled(writable&&!w.note.dirty()));
            }else{
                for &app in w.applications() {
                    let y=p.y+h+12+(h+3)*app.index()as i32;
                    if y+h>p.bottom(){break;}
                    push(cell(app.name(),Role::Item,Rect::new(p.x,y,p.w,h),Action::Switch(app),Look::SideItem).selected(w.app()==app));
                }
            }
        }
        let head=|count:i32|Rect::new(m.x+6,m.y,m.w-12-hit*count,g.head);
        match w.app(){
            #[cfg(rar_pad)]
            App::Calculator=>super::keypad::visit(w,g,&mut push),
            App::Notes=>{
                let n=w.note.position().selection().len();
                let selection=w.note_available()&&n>0;
                let mut title=g.title;
                if selection{
                    let available=n<=super::workspace::COPY_BYTES;
                    let actions=[
                        ("Cut",Action::CutText,editable&&available),
                        ("Copy",Action::CopyText,available),
                        ("Paste",Action::PasteText,w.can_paste()),
                        ("Select all",Action::SelectText,n<w.note.text().len()),
                        ("Done",Action::EndSelection,true),
                    ];
                    // Keep a full touch target for every action. Allocate
                    // remaining space to the two longest labels first.
                    let extra=(m.w-8-5*44).clamp(0,30);
                    let left=|i:i32|m.x+4+(m.w-8-extra)*i/5+
                        match i{0|1=>0,2=>extra/3,_=>extra};
                    for (i,(name,action,enabled)) in actions.into_iter().enumerate(){
                        let i=i as i32;
                        let r=Rect::new(left(i),m.y,left(i+1)-left(i),g.head);
                        push(cell(name,Role::Button,r,action,Look::Selection).enabled(enabled));
                    }
                }else{
                    push(cell(if g.wide{w.docs().get(w.note_folder()).map_or("Notes",|d|d.name)}else{"Notes"},
                              Role::Button,head(if g.wide{3}else{4}),Action::Switch(App::Files),Look::Label));
                    if !g.wide{
                        push(button("New note",top(3),Action::New).enabled(writable&&!w.note.dirty()));
                    }
                    push(button("Undo",top(2),Action::Undo).enabled(editable&&w.note.can_undo()));
                    push(button("Redo",top(1),Action::Redo).enabled(editable&&w.note.can_redo()));
                    push(button("Save",top(0),Action::Save).enabled(writable&&w.dirty()));
                    if w.share_available(){
                        let pad=if g.wide{0}else{4};
                        let r=Rect::new(title.right()-68,title.y-pad,68,title.h+pad*2);
                        push(cell("Share",Role::Button,r,Action::Nearby,Look::Selection));
                        title.w-=76;
                    }else if w.has_copy(){
                        let pad=if g.wide{0}else{4};
                        let r=Rect::new(title.right()-66,title.y-pad,66,title.h+pad*2);
                        push(cell("Paste",Role::Button,r,Action::PasteText,Look::Selection).enabled(w.can_paste()));
                        title.w-=74;
                    }
                }
                push(cell(w.title(),Role::Heading,title,Action::None,Look::Title));
                push(cell("Lighthouse on the coast",Role::Illustration,g.cover,Action::None,Look::Picture));
                if w.note_available(){
                    push(cell(w.note.text(),Role::Document,g.body,Action::Edit,Look::Editor).selected(w.focus==Focus::Editor));
                }else{
                    push(cell("Restore this note in Files to continue.",Role::Status,g.body,Action::None,Look::Output));
                }
                let touch=w.seat.inputs()&TOUCH!=0;
                let count=if touch{3}else{2};
                let status=if w.save_error==Some(super::workspace::Failure::Offline){"Offline draft"}
                           else if w.save_error.is_some(){"Save failed"}
                           else if selection&&n>super::workspace::COPY_BYTES{"Select less"}
                           else if w.error.is_some(){"Check changes"}else if !editable{"Read only"}
                           else if w.note.dirty(){"Unsaved"}else if w.dirty(){"Pending"}else{"Saved"};
                push(cell(status,Role::Status,Rect::new(g.body.x,g.footer.y,
                    (g.footer.w-count*hit-24).max(0),g.footer.h),Action::None,Look::Status));
                if touch{push(button("Keyboard",bottom(0),Action::Keyboard).selected(w.keyboard).enabled(editable));}
                push(button("Scroll up",bottom(count-1),Action::Up).enabled(w.note.position().top!=0));
                push(button("Scroll down",bottom(count-2),Action::Down)
                    .enabled(self.step(true)!=w.note.position().top));
            }
            App::Files=>{
                push(button("Back",Rect::new(m.x+6,m.y,hit,g.head),Action::Back));
                push(button("Trash",top(2),Action::ToggleTrash).selected(w.trash));
                push(button("New folder",top(1),Action::NewFolder).enabled(writable&&!w.trash&&!w.note.dirty()));
                push(button("New note",top(0),Action::New).enabled(writable&&!w.trash&&!w.note.dirty()));
                push(cell(w.directory(),Role::Heading,g.title,Action::None,Look::Title));
                let h=self.file_height();
                let (start,limit,n)=self.file_window();
                let mut visible=false;
                if w.trash{
                    for (i,item) in w.docs().trash_items().skip(start).take(n).enumerate(){
                        let row=Rect::new(g.body.x,g.body.y+i as i32*h,g.body.w,h);
                        push(cell(item.name,Role::Button,row,Action::Restore(item.id),Look::Item).enabled(writable));
                    }
                }else if let Ok(files)=w.docs().list(w.folder){
                    for (i,item) in files.skip(start).take(n).enumerate(){
                        visible|=item.id==w.selected;
                        let row=Rect::new(g.body.x,g.body.y+i as i32*h,g.body.w-hit,h);
                        push(cell(item.name,Role::Item,row,Action::Select(item.id),Look::Item).selected(w.selected==item.id));
                        push(button("Open",Rect::new(row.right(),row.y,hit,h),Action::Open(item.id)));
                    }
                }
                let selected=w.docs().get(w.selected).ok().filter(|item|item.parent==w.folder);
                let active=visible&&selected.is_some()&&writable&&!w.trash&&!w.note.dirty();
                push(button("Copy",bottom(4),Action::Copy).enabled(active&&selected.is_some_and(|f|!f.directory)));
                push(button("Rename",bottom(3),Action::Rename).enabled(active));
                push(button("Move to trash",bottom(2),Action::Trash).enabled(active));
                push(button("Scroll up",bottom(1),Action::Up).enabled(start>0));
                push(button("Scroll down",bottom(0),Action::Down).enabled(start<limit));
            }
            App::Terminal=>{
                push(cell("Workspace",Role::Heading,head(3),Action::None,Look::Label));
                push(button("Recall command",top(2),Action::Recall).enabled(w.terminal.can_recall()));
                let (output,at)=w.terminal.view(w.docs());
                push(button("Scroll up",top(1),Action::Up).enabled(at>0));
                push(button("Scroll down",top(0),Action::Down).enabled(self.row_step(output,at,true)!=at));
                push(cell("Terminal",Role::Heading,g.title,Action::None,Look::Title));
                push(cell(&output[at..],Role::Text,g.body,Action::None,Look::Output));
                let touch=w.seat.inputs()&TOUCH!=0;
                push(cell(w.terminal.input.as_str(),Role::TextField,Rect::new(g.footer.x+5,g.footer.y,
                     g.footer.w-12-hit*if touch{2}else{1},g.footer.h),Action::FocusCommand,Look::Command));
                if touch{push(button("Keyboard",bottom(1),Action::Keyboard).selected(w.keyboard));}
                push(button("Run command",bottom(0),Action::Submit));
            }
            App::Settings=>{
                push(cell("Personal",Role::Heading,head(0),Action::None,Look::Label));
                push(cell("Appearance",Role::Heading,g.title,Action::None,Look::Title));
                let p=w.preferences;
                let options=[
                    ("Dark theme",Action::ToggleTheme,p.theme==Theme::Ink),
                    ("High contrast",Action::ToggleContrast,p.theme==Theme::Contrast),
                    ("Large text",Action::ToggleSize,p.large_text),
                    ("Reduce motion",Action::ToggleMotion,p.reduced_motion),
                    ("Note covers",Action::ToggleArt,p.show_art),
                ];
                let h=((g.footer.bottom()-g.body.y)/5).clamp(30,58);
                for (i,(name,action,selected)) in options.into_iter().enumerate(){
                    let r=Rect::new(g.body.x,g.body.y+i as i32*h,g.body.w,h);
                    push(cell(name,Role::Toggle,r,action,Look::Switch).selected(selected).enabled(writable));
                }
            }
        }
        let problem=w.name_problem();
        if let Some(dialog)=w.dialog{
            let b=g.modal;
            visit(cell(match dialog{Dialog::NewNote=>"New note",Dialog::Folder=>"New folder",Dialog::Rename=>"Rename"},
                 Role::Heading,b,Action::None,Look::Dialog));
            let field=Rect::new(b.x+14,b.y+34,b.w-28,(b.h-110).max(32));
            visit(cell(w.field.as_str(),Role::TextField,field,Action::FocusField,Look::TextField));
            let hint=if let Some(message)=problem{Some(message)}
                else if w.error==Some(super::workspace::Failure::File(super::tree::Error::Full)){Some("No more room")}
                else{None};
            if let Some(message)=hint{
                visit(cell(message,Role::Status,Rect::new(field.x+4,field.bottom(),field.w-8,22),
                    Action::None,Look::Hint));
            }
            for (i,(name,action)) in [("Cancel",Action::Dismiss),("Done",Action::Submit)].into_iter().enumerate(){
                visit(cell(name,Role::Button,Rect::new(b.x+8+(b.w/2-4)*i as i32,b.bottom()-50,b.w/2-12,44),
                    action,Look::Button).enabled(i==0||problem.is_none()));
            }
        }
        if !g.keyboard.empty(){
            use super::keyboard::Return;
            let primary=if w.dialog.is_some(){Return::Done}
                else if w.app()==App::Terminal{Return::Send}else{Return::Enter};
            w.keys.visit(g.keyboard,primary,|node|{
                let enabled=node.action!=Action::Submit||problem.is_none();
                visit(Cell{node:node.enabled(enabled),look:Look::Key});
            });
        }
    }
    pub fn hit(&self,x:i32,y:i32)->Option<Action>{
        let mut result=None;
        self.visit(|c|if c.interactive()&&c.node.bounds.contains(x,y){result=Some(c.node.action)});
        result
    }
    /// One keyboard stop for each action. The side pane and the dock
    /// deliberately offer the same destinations, as can the touch keys.
    fn stops(&self,mut visit:impl FnMut(Action,usize)){
        let mut switches=[false;App::INSTALLED.len()];
        let mut keyboard=false;
        let mut submit=false;
        let mut i=0;
        self.visit(|c|{
            if !c.interactive(){return;}
            let action=c.node.action;
            let seen=match action{
                Action::Switch(app)=>Some(&mut switches[app.index()]),
                Action::Keyboard=>Some(&mut keyboard),
                Action::Submit=>Some(&mut submit),
                _=>None,
            };
            if let Some(flag)=seen {
                if *flag{return;}
                *flag=true;
            }
            visit(action,i);
            i+=1;
        });
    }
    pub fn index_of(&self,action:Action)->Option<usize>{
        let mut found=None;
        self.stops(|a,i|if action==a{found=Some(i)});
        found
    }
    pub fn action_at(&self,index:usize)->Option<Action>{
        let mut found=None;
        self.stops(|a,i|if index==i{found=Some(a)});
        found
    }
    pub fn count(&self)->usize{
        let mut n=0;
        self.stops(|_,_|n+=1);
        n
    }
    pub fn position(&self,x:i32,y:i32)->usize{
        let s=self.w.note.text();
        let face=self.style.body;
        let mut last=self.w.note.position().top;
        for (i,line) in self.rows().enumerate(){
            last=line.end;
            if y<self.g.body.y+(i as i32+1)*face.line(){
                return line.start+face.hit(&s[line],x-self.g.body.x);
            }
        }
        last
    }
    pub(super) fn file_height(&self)->i32{self.g.hit.max(if self.g.wide{41}else{44})}
    /// Visible start, last start and capacity. Fill the final page even
    /// after a resize or removal changes its length.
    pub(super) fn file_window(&self)->(usize,usize,usize){
        let w=self.w;
        let count=if w.trash{w.docs().trash_items().count()}
                  else{w.docs().list(w.folder).map_or(0,|files|files.count())};
        let row=self.file_height();
        let n=(self.g.body.h/row).max(0) as usize;
        let limit=count.saturating_sub(n);
        (w.first_visible.min(limit),limit,n)
    }
    pub(super) fn shows_file(&self,id:u32)->bool{
        if self.w.app()!=App::Files||self.w.trash{return false;}
        let (start,_,n)=self.file_window();
        self.w.docs().list(self.w.folder).is_ok_and(|items|items.skip(start).take(n).any(|item|item.id==id))
    }
    pub fn step(&self,down:bool)->usize{
        let (text,top)=if self.w.app()==App::Terminal{
            self.w.terminal.view(self.w.docs())
        }else{(self.w.note.text(),self.w.note.position().top)};
        self.row_step(text,top,down)
    }
    fn row_step(&self,text:&str,top:usize,down:bool)->usize{
        if !text.is_char_boundary(top){return 0;}
        if down{
            let mut rows=Rows::new(text,top,self.g.body,self.style.body);
            if rows.next().is_none(){return top;}
            let candidate=rows.at;
            // A trailing newline can add exactly one empty row.
            while rows.next().is_some(){}
            let end=if self.w.app()==App::Terminal && text.ends_with('\n'){
                text.len()-1
            }else{text.len()};
            return if rows.at<=end{candidate}else{top};
        }
        if top==0{return 0;}
        let previous=text[..top].strip_suffix('\n').unwrap_or(&text[..top]);
        let start=previous.rfind('\n').map_or(0,|i|i+1);
        Rows::through(text,start,self.g.body,self.style.body).take_while(|r|r.start<top)
            .last().map_or(start,|r|r.start)
    }
    pub fn rows(&self)->Rows<'a>{
        Rows::new(self.w.note.text(),self.w.note.position().top,self.g.body,self.style.body)
    }
}

/// Greedy line wrapping. Break at whitespace, then at cluster boundaries.
/// At most one extra empty row follows a trailing newline.
pub struct Rows<'a>{text:&'a str,at:usize,left:usize,width:i32,face:Face}
impl<'a> Rows<'a>{
    pub(super) fn through(text:&'a str,at:usize,area:Rect,face:Face)->Self{
        Self{left:text.len().saturating_add(1),..Self::new(text,at,area,face)}
    }
    pub fn new(text:&'a str,at:usize,area:Rect,face:Face)->Self{
        let valid=text.is_char_boundary(at) && area.w>0 && area.h>=face.height();
        Self{text,at,left:if valid{(1+(area.h-face.height())/face.line())as usize}else{0},
             width:area.w.saturating_sub(2),face}
    }
}
impl Iterator for Rows<'_>{
    type Item=Range<usize>;
    fn next(&mut self)->Option<Self::Item>{
        if self.left==0||self.at>self.text.len(){return None;}
        self.left-=1;
        let start=self.at;
        let mut width=0;
        let mut last=None;
        while let Some(c)=self.text[self.at..].chars().next(){
            let n=cluster_len(&self.text[self.at..]);
            if matches!(c,'\n'|'\r'){
                self.at+=n;
                return Some(start..self.at-n);
            }
            let w=self.face.advance(c);
            if self.at>start && width+w>self.width{
                self.at=last.unwrap_or(self.at);
                return Some(start..self.at);
            }
            width+=w;
            self.at+=n;
            if c.is_whitespace(){last=Some(self.at);}
        }
        self.at+=1;
        Some(start..self.text.len())
    }
}
