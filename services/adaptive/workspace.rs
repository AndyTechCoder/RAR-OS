//! State shared by the native clients. Geometry, font and colors live
//! entirely in presentation. A display transition never reopens a document.
#![forbid(unsafe_code)]
use super::{
    display::{Change,Contact,Display,Error as SeatError,Point,Seat,KEYBOARD,POINTER,TOUCH},
    editor::{Editor,Movement,Position,SAVE_AFTER,MAX_DIRTY},
    keyboard::Keys,
    terminal::{Effect,Terminal,Text}, tree::{Error as FileError,Tree,ROOT},
    ui::{Action,App,Preferences,Theme},
};
use core::fmt::Write;

#[path="outbound.rs"] mod outbound;

pub const COPY_BYTES:usize=4096;
pub const PANEL:Display=Display{id:1,width:320,height:480,scale:100};
pub const EXTERNAL:Display=Display{id:2,width:640,height:480,scale:100};

#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub enum Failure { File(FileError), Device(SeatError), ReadOnly, Busy, Unsupported, Exhausted, Offline }
impl From<FileError> for Failure{fn from(value:FileError)->Self{Self::File(value)}}
impl From<SeatError> for Failure{fn from(value:SeatError)->Self{Self::Device(value)}}

#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub enum Life{Foreground,Background,Suspended,Closed}
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub struct Instance{pub id:u64,pub status:Life}
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub enum Focus{#[cfg(rar_pad)] Calculator,Editor,Command,Dialog,Control(Action)}
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub enum Dialog { NewNote,Folder,Rename }
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub struct Continuity{
    pub session:u64, pub app:App, pub instance:Instance, pub focus:Focus,
    pub note:u32, pub revision:u32, pub pos:Position, pub unsaved:bool,
}
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub enum Resulting{Changed,Unchanged,Save,PlaceCaret,Applications,Nearby}

pub struct Workspace<'a>{
    docs:Tree<'a>,
    pub seat:Seat,
    pub note:Editor<'a>,
    copy:Text<COPY_BYTES>,
    copied_from:u32,
    pub terminal:Terminal,
    pub preferences:Preferences,
    pub folder:u32,
    pub selected:u32,
    pub first_visible:usize,
    pub trash:bool,
    pub dialog:Option<Dialog>,
    pub field:Text<62>,
    pub keyboard:bool,
    pub keys:Keys,
    pub cursor:Option<Point>,
    pub(super) captured:[Option<super::gesture::Press>;11],
    pub focus:Focus,
    pub error:Option<Failure>,
    pub save_error:Option<Failure>,
    pub gallery:u32,
    pub app_library:bool,
    outgoing:Option<outbound::Invitation>,
    #[cfg(rar_pad)] pub pad:super::calc::Pad,
    session:u64,
    app:App,
    instances:[Instance;App::INSTALLED.len()],
    next_instance:u64,
    readonly:bool,
    changes:Option<(u64,u64)>,
    last_theme:Theme,
    note_folder:u32,
}
impl<'a> Workspace<'a>{
    pub fn new(session:u64,docs:Tree<'a>,scratch:&'a mut[u8],id:u32,readonly:bool)->Result<Self,Failure>{
        let mut note=Editor::new(scratch);
        note.open(&docs,id)?;
        let folder=docs.get(id)?.parent;
        let preferences=match docs.preferences() {
            Some(item)=>Preferences::decode(item.data).ok_or(Failure::Unsupported)?,
            None=>Preferences::STANDARD,
        };
        let mut instances=[Instance{id:0,status:Life::Closed};App::INSTALLED.len()];
        instances[0]=Instance{id:1,status:Life::Foreground};
        Ok(Self{session,docs,note,copy:Text::new(),copied_from:ROOT,seat:Seat::new(PANEL,TOUCH)?,terminal:Terminal::new(),
                preferences,folder,selected:id,first_visible:0,trash:false,dialog:None,
                field:Text::new(),keyboard:false,keys:Keys::Letters,cursor:None,captured:[None;11],focus:Focus::Editor,
                error:None,save_error:None,gallery:0,app_library:false,outgoing:None,app:App::Notes,instances,next_instance:2,readonly,
                #[cfg(rar_pad)] pad:super::calc::Pad::default(),
                changes:None,last_theme:Theme::Paper,note_folder:folder})
    }

    pub fn sample(session:u64,storage:&'a mut[u8],scratch:&'a mut[u8])->Result<Self,Failure>{
        let mut t=Tree::fresh(storage)?;
        let folder=t.mkdir(ROOT,"Journal")?;
        let id=t.create(folder,"Coast path",
            b"Saturday morning\nRoute  \nMeet by the jetty at nine.\nBring a flask and the red map.\n\nWalk north along the cliffs.\nTake the lower trail home.")?;
        t.create(folder,"Packing list",b"Windbreaker\nSketchbook\nWater bottle\nBinoculars")?;
        t.create(folder,"Books",b"The sea in winter\nCollected essays")?;
        t.create(folder,"Garden",b"Move the herbs to the sunny window.")?;
        let mut w=Self::new(session,t,scratch,id,false)?;
        w.gallery=id;
        w.note.scroll(1);
        Ok(w)
    }

    pub fn docs(&self)->&Tree<'a>{&self.docs}
    pub fn app(&self)->App{self.app}
    pub fn applications(&self)->&'static [App]{
        #[cfg(rar_pad)]
        if self.pad.installed(){return &App::INSTALLED;}
        &App::ALL
    }
    pub fn instance(&self,app:App)->Instance{self.instances[app.index()]}
    pub fn read_only(&self)->bool{self.readonly}
    fn clear_copy(&mut self){
        self.copy.clear();
        self.copied_from=ROOT;
    }
    pub fn has_copy(&self)->bool{
        self.app==App::Notes&&self.copied_from==self.note.document()&&
            !self.copy.as_str().is_empty()&&self.note_available()
    }
    pub fn can_paste(&self)->bool{
        self.has_copy()&&self.may_edit().is_ok()&&self.note.fits(self.copy.as_str().len())
    }
    pub fn note_available(&self)->bool {
        self.docs.get(self.note.document()).is_ok_and(|item|item.version==self.note.version())
    }
    pub fn may_edit(&self)->Result<(),Failure>{
        self.may_write()?;
        if !self.note_available(){return Err(Failure::ReadOnly);}
        Ok(())
    }
    fn reconcile(&mut self)->Result<(),Failure>{
        if self.docs.list(self.folder).is_err(){self.folder=ROOT;self.selected=ROOT;}
        if self.docs.list(self.note_folder).is_err(){self.note_folder=ROOT;}
        if let Ok(doc)=self.docs.get(self.note.document()){
            self.note_folder=doc.parent;
            if doc.version!=self.note.version(){
                self.note.open(&self.docs,doc.id)?;
                self.clear_copy();
            }
        }
        let count=if self.trash{self.docs.trash_items().count()}else{self.docs.list(self.folder)?.count()};
        self.first_visible=self.first_visible.min(count.saturating_sub(1));
        Ok(())
    }
    pub fn dirty(&self)->bool{self.changes.is_some()||self.note.dirty()}
    pub fn continuity(&self)->Continuity {
        Continuity{session:self.session,app:self.app,instance:self.instance(self.app),
            focus:self.focus,note:self.note.document(),revision:self.note.version(),
            pos:self.note.position(),unsaved:self.dirty()}
    }
    pub fn note_folder(&self)->u32{self.note_folder}
    pub fn title(&self)->&str{self.docs.get(self.note.document()).map_or("Unavailable",|i|i.name)}
    pub fn directory(&self)->&str{
        if self.trash{"Trash"}else{self.docs.get(self.folder).map_or("On this device",|i|i.name)}
    }
    pub fn due(&self,now:u64)->bool{
        self.save_error.is_none() && !self.readonly && (self.note.due(now)||self.changes.is_some_and(|(first,last)|
            now.saturating_sub(last)>=SAVE_AFTER||now.saturating_sub(first)>=MAX_DIRTY))
    }
    fn changed(&mut self,now:u64){
        self.changes=Some((self.changes.map_or(now,|v|v.0),now));
    }
    fn may_write(&self)->Result<(),Failure>{if self.readonly{Err(Failure::ReadOnly)}else{Ok(())}}
    pub fn save(&mut self,commit:impl FnOnce(&Tree<'_>)->Result<(),FileError>)->Result<(),Failure>{
        self.may_write()?;
        if self.save_error==Some(Failure::Offline){return Err(Failure::Offline);}
        if let Err(e)=self.note.save(&mut self.docs,commit){
            let reason=if e==FileError::Uncertain{Failure::Offline}else{Failure::File(e)};
            // The very first commit can fail before the first user edit.
            self.changes.get_or_insert((0,0));
            self.save_error=Some(reason);
            self.error=Some(reason);
            return Err(reason);
        }
        self.changes=None;
        self.save_error=None;
        self.error=None;
        Ok(())
    }
    pub fn autosave(&mut self,now:u64,commit:impl FnOnce(&Tree<'_>)->Result<(),FileError>)->Result<bool,Failure>{
        if !self.due(now){return Ok(false);}
        self.save(commit)?;
        Ok(true)
    }
    fn normal_focus(&self)->Focus {
        match self.app{App::Notes=>Focus::Editor,App::Terminal=>Focus::Command,
            #[cfg(rar_pad)] App::Calculator=>Focus::Calculator,_=>Focus::Control(Action::Switch(self.app))}
    }
    pub fn switch(&mut self,target:App)->Result<(),Failure>{
        if self.dialog.is_some(){return Err(Failure::Busy);}
        self.captured.fill(None);
        if self.app==target{self.focus=self.normal_focus();return Ok(());}
        #[cfg(rar_pad)]
        if target==App::Calculator&&!self.pad.installed(){return Err(Failure::Offline);}
        let dst=&mut self.instances[target.index()];
        if dst.status==Life::Closed {
            let id=self.next_instance;
            self.next_instance=id.checked_add(1).ok_or(Failure::Exhausted)?;
            dst.id=id;
        }
        dst.status=Life::Foreground;
        self.outgoing=None;
        self.instances[self.app.index()].status=Life::Background;
        self.clear_copy();
        self.app=target;
        #[cfg(rar_pad)]
        if target==App::Calculator{self.pad.open();}
        self.focus=self.normal_focus();
        self.keyboard=false;self.keys=Keys::Letters;
        Ok(())
    }
    pub fn suspend(&mut self,app:App)->Result<(),Failure>{
        let i=&mut self.instances[app.index()];
        if i.status!=Life::Background{return Err(Failure::Busy);}
        i.status=Life::Suspended;
        Ok(())
    }
    pub fn close(&mut self,app:App)->Result<(),Failure>{
        if self.app==app || self.dirty(){return Err(Failure::Busy);}
        #[cfg(rar_pad)]
        if app==App::Calculator&&self.instance(app).status!=Life::Closed{self.pad.reset();}
        self.instances[app.index()].status=Life::Closed;
        if app==App::Terminal {self.terminal=Terminal::new();}
        Ok(())
    }
    pub fn change(&mut self,epoch:u64,change:Change)->Result<(),Failure>{
        let at_end=if self.app==App::Files && self.dialog.is_none(){
            let (start,limit,n)=super::layout::Scene::new(self).file_window();
            n>0&&start>0&&start==limit
        }else{false};
        self.seat.change(epoch,change)?;
        self.outgoing=None;
        if at_end{self.first_visible=super::layout::Scene::new(self).file_window().1;}
        self.cursor=None;
        self.captured.fill(None);
        if self.seat.inputs()&TOUCH==0{self.keyboard=false;self.keys=Keys::Letters;}
        Ok(())
    }
    pub fn leave_surface(&mut self){
        self.outgoing=None;
        self.clear_copy();
        self.seat.cancel_contacts();
        self.captured.fill(None);
        self.cursor=None;
    }
    pub fn contact(&mut self,c:Contact)->Result<Option<Point>,Failure>{
        let p=self.seat.contact(c)?;
        if c.device==POINTER{self.cursor=p;}
        Ok(p)
    }
    pub fn commit_text(&mut self,epoch:u64,device:u8,text:&str,now:u64)->Result<(),Failure>{
        if epoch!=self.seat.epoch(){return Err(SeatError::Stale.into());}
        if self.seat.inputs()&device==0 || !matches!(device,KEYBOARD|TOUCH){
            return Err(SeatError::Input.into());
        }
        self.captured.fill(None);
        self.outgoing=None;
        if text.chars().any(|c|c.is_control() && !(self.focus==Focus::Editor && matches!(c,'\n'|'\t'))){
            return Err(FileError::Invalid.into());
        }
        match (self.app,self.focus){
            (_,Focus::Dialog) if self.dialog.is_some()=>self.field.push(text)?,
            #[cfg(rar_pad)]
            (App::Calculator,Focus::Calculator) if device==KEYBOARD=>self.pad.input(text)?,
            (App::Terminal,Focus::Command)=>self.terminal.input.push(text)?,
            (App::Notes,Focus::Editor)=>{
                self.may_edit()?;
                self.note.insert(text,now)?;
            }
            _=>return Err(Failure::Busy),
        }
        Ok(())
    }
    pub fn navigate(&mut self,epoch:u64,m:Movement,extend:bool)->Result<(),Failure>{
        if epoch!=self.seat.epoch(){return Err(SeatError::Stale.into());}
        if self.seat.inputs()&KEYBOARD==0 || self.focus!=Focus::Editor{return Err(SeatError::Input.into());}
        self.captured.fill(None);
        self.note.navigate(m,extend);
        Ok(())
    }
    fn open(&mut self,id:u32)->Result<(),Failure>{
        if self.dialog.is_some(){return Err(Failure::Busy);}
        let item=self.docs.get(id)?;
        if item.directory {
            self.folder=id;
            self.first_visible=0;
            self.trash=false;
            self.selected=ROOT;
            self.switch(App::Files)?;
        } else {
            if id!=self.note.document() || (!self.note.dirty() && item.version!=self.note.version()){
                self.note.open(&self.docs,id)?;
                self.note_folder=item.parent;
                self.clear_copy();
            }
            self.selected=id;
            self.switch(App::Notes)?;
            self.focus=Focus::Editor;
        }
        Ok(())
    }
    pub fn command(&mut self,line:&str,now:u64)->Result<(),Failure>{
        self.captured.fill(None);
        if self.app!=App::Terminal || self.dialog.is_some(){return Err(Failure::Busy);}
        let writable=!self.readonly&&!self.note.dirty();
        let effect=self.terminal.execute(&mut self.docs,line,writable)?;
        self.after_command(effect,now)
    }
    fn after_command(&mut self,effect:Effect,now:u64)->Result<(),Failure>{
        match effect{
            Effect::View=>(),
            Effect::Open(id)=>self.open(id)?,
            Effect::Modified(_)=>{
                self.changed(now);
                self.reconcile()?;
            }
        }
        Ok(())
    }
    fn begin(&mut self,dialog:Dialog)->Result<(),Failure>{
        self.may_write()?;
        if self.note.dirty()||self.dialog.is_some(){return Err(Failure::Busy);}
        self.field.clear();
        if dialog==Dialog::Rename{self.field.push(self.docs.get(self.selected)?.name)?;}
        self.focus=Focus::Dialog;
        self.dialog=Some(dialog);
        self.keyboard=self.seat.inputs()&TOUCH!=0;
        self.keys=Keys::Letters;
        Ok(())
    }
    fn dismiss(&mut self){
        self.dialog=None;
        self.field.clear();
        self.focus=self.normal_focus();
        self.keyboard=false;self.keys=Keys::Letters;
    }
    /// Use the same tree check as the eventual create/rename. Authorization
    /// and availability are still checked again by the mutating operation.
    pub fn name_problem(&self)->Option<&'static str>{
        let dialog=self.dialog?;
        let name=self.field.as_str();
        if name.is_empty(){return Some("Enter a name");}
        let (parent,except)=if dialog==Dialog::Rename{
            let Ok(item)=self.docs.get(self.selected)else{return Some("Item unavailable");};
            (item.parent,item.id)
        }else{
            (if self.app==App::Notes{self.note_folder}else{self.folder},ROOT)
        };
        match self.docs.destination(parent,name,except){
            Ok(())=>None,
            Err(FileError::Conflict)=>Some("Name already in use"),
            Err(FileError::Invalid)=>Some("Choose a different name"),
            Err(_)=>Some("Folder unavailable"),
        }
    }
    fn show_selection(&mut self){
        if self.app!=App::Files||self.trash{return;}
        let (start,_,n)=super::layout::Scene::new(self).file_window();
        if n==0{return;}
        if let Some(at)=self.docs.list(self.folder).ok()
            .and_then(|mut files|files.position(|f|f.id==self.selected)){
            self.first_visible=start.clamp((at+1).saturating_sub(n),at);
        }
    }
    /// Insert a separate, locally named document. This operation never
    /// reuses the current editor buffer, selection, clipboard or history.
    /// The caller must request a single immediate durable checkpoint.
    pub fn store_note_copy(&mut self,value:&str,now:u64)->Result<u32,Failure>{
        self.may_write()?;
        if self.save_error.is_some(){return Err(Failure::Offline);}
        if self.dirty()||self.dialog.is_some(){return Err(Failure::Busy);}
        if value.is_empty() || value.len()>256 || value.chars().any(|c|c!='\n' && c.is_control()){
            return Err(Failure::Unsupported);
        }
        for index in 1..=super::tree::CAP{
            let mut name=Text::<32>::new();
            name.push("Shared card")?;
            if index>1{write!(&mut name," {index}").map_err(|_|Failure::Exhausted)?;}
            match self.docs.create(ROOT,name.as_str(),value.as_bytes()){
                Ok(id)=>{self.changed(now);return Ok(id);}
                Err(FileError::Conflict)=>continue,
                Err(error)=>return Err(error.into()),
            }
        }
        Err(FileError::Full.into())
    }
    fn copy_selected(&mut self)->Result<u32,FileError>{
        let source=self.docs.get(self.selected)?;
        let mut base=source.name;
        for index in 1..=super::tree::CAP{
            let mut suffix=Text::<12>::new();
            suffix.push(" copy")?;
            if index>1{write!(&mut suffix," {index}").map_err(|_|FileError::Full)?;}
            while base.len()+suffix.as_str().len()>62{base=super::editor::without_last(base);}
            let mut name=Text::<62>::new();
            name.push(if base.is_empty(){"File"}else{base.trim_end()})?;
            name.push(suffix.as_str())?;
            match self.docs.destination(source.parent,name.as_str(),ROOT){
                Err(FileError::Conflict)=>continue,
                Err(error)=>return Err(error),
                Ok(())=>return self.docs.copy(source.id,source.parent,name.as_str()),
            }
        }
        Err(FileError::Full)
    }
    fn confirm(&mut self,dialog:Dialog,now:u64)->Result<(),Failure>{
        self.may_write()?;
        let name=self.field.as_str();
        let dir=if self.app==App::Notes{self.note_folder}else{self.folder};
        let id=match dialog{
            Dialog::NewNote=>self.docs.create(dir,name,b"")?,
            Dialog::Folder=>self.docs.mkdir(dir,name)?,
            Dialog::Rename=>{
                let id=self.selected;
                let parent=self.docs.get(id)?.parent;
                self.docs.rename(id,parent,name)?;
                if id==self.note.document(){self.note.open(&self.docs,id)?;self.clear_copy();}
                id
            }
        };
        self.dismiss();
        self.selected=id;
        self.show_selection();
        self.changed(now);
        if dialog==Dialog::NewNote{self.open(id)?;}
        Ok(())
    }
    fn preferences(&mut self,p:Preferences,now:u64)->Result<(),Failure>{
        self.may_write()?;
        self.docs.set_preferences(p.encode())?;
        self.preferences=p;
        self.changed(now);
        Ok(())
    }
    pub fn perform(&mut self,action:Action,now:u64)->Result<Resulting,Failure>{
        // A second finger or a keyboard shortcut may have changed the
        // target since a press. Cancel every other capture before mutation.
        self.captured.fill(None);
        if action!=Action::Nearby{self.outgoing=None;}
        let result=self.apply(action,now);
        self.error=result.as_ref().err().copied();
        result
    }
    fn apply(&mut self,action:Action,now:u64)->Result<Resulting,Failure>{
        use Action::*;
        if self.dialog.is_some() && !matches!(action,Key(_)|Erase|Submit|Dismiss|Back|Keyboard|Shift|Layer|FocusField){
            return Err(Failure::Busy);
        }
        match action{
            Nearby=>return self.request_share(now),
            Applications if self.app_library=>return Ok(Resulting::Applications),
            Switch(app)=>self.switch(app)?,
            Open(id)=>self.open(id)?,
            Select(id) if self.app==App::Files=>{self.docs.get(id)?;self.selected=id;}
            #[cfg(rar_pad)]
            Calculate(key) if self.app==App::Calculator=>{
                self.pad.key(key)?;
                self.focus=Focus::Calculator;
            }
            #[cfg(rar_pad)]
            InsertResult if self.app==App::Calculator=>{
                self.may_edit()?;
                if self.save_error.is_some(){return Err(Failure::Offline);}
                let value=self.pad.result().ok_or(Failure::Busy)?;
                if self.instance(App::Notes).status==Life::Closed&&self.next_instance==u64::MAX{
                    return Err(Failure::Exhausted);
                }
                self.note.insert(value,now)?;
                self.switch(App::Notes)?;
            }
            #[cfg(rar_pad)]
            Submit|Erase if self.app==App::Calculator&&self.dialog.is_none()=>{
                self.pad.key(if action==Submit{super::calculator_api::Key::Equals}
                             else{super::calculator_api::Key::Erase})?;
                self.focus=Focus::Calculator;
            }
            #[cfg(rar_pad)]
            Keyboard if self.app==App::Calculator&&self.dialog.is_none()=>return Err(Failure::Unsupported),
            New=>self.begin(Dialog::NewNote)?,
            NewFolder if self.app==App::Files=>self.begin(Dialog::Folder)?,
            Rename if self.app==App::Files=>{
                if !super::layout::Scene::new(self).shows_file(self.selected){return Err(Failure::Busy);}
                self.begin(Dialog::Rename)?;
            }
            Dismiss=>self.dismiss(),
            Submit=>{
                if let Some(dialog)=self.dialog {self.confirm(dialog,now)?;}
                else if self.app==App::Terminal {
                    let effect=self.terminal.submit(&mut self.docs,!self.readonly&&!self.note.dirty())?;
                    self.after_command(effect,now)?;
                }else if self.app==App::Notes {
                    let source=if self.seat.inputs()&KEYBOARD!=0{KEYBOARD}else{TOUCH};
                    self.commit_text(self.seat.epoch(),source,"\n",now)?;
                }else{return Err(Failure::Unsupported);}
            }
            Back if self.keyboard=>{self.keyboard=false;self.keys=Keys::Letters;}
            Back if self.dialog.is_some()=>self.dismiss(),
            Back if self.app==App::Files=>{
                if self.trash{self.trash=false;}
                else if self.folder!=ROOT{self.folder=self.docs.get(self.folder)?.parent;}
                self.selected=ROOT;
                self.first_visible=0;
            }
            Back=>self.switch(App::Notes)?,
            ToggleTrash if self.app==App::Files=>{
                self.trash=!self.trash;self.first_visible=0;self.selected=ROOT;
            }
            Copy|Trash|Restore(_) if self.app==App::Files=>{
                self.may_write()?;
                if self.note.dirty(){return Err(Failure::Busy);}
                if matches!(action,Copy|Trash) && !super::layout::Scene::new(self).shows_file(self.selected){
                    return Err(Failure::Busy);
                }
                match action{
                    Copy=>{
                        self.selected=self.copy_selected()?;
                        self.show_selection();
                    }
                    Trash=>{
                        self.docs.trash(self.selected)?;
                        self.selected=ROOT;
                    }
                    Restore(id)=>{self.docs.restore(id)?;}
                    _=>unreachable!(),
                }
                self.changed(now);
                self.reconcile()?;
            }
            ToggleTheme|ToggleContrast|ToggleSize|ToggleMotion|ToggleArt if self.app==App::Settings=>{
                let mut p=self.preferences;
                let mut prior=self.last_theme;
                match action{
                    ToggleTheme=>p.theme=if p.theme==Theme::Paper{Theme::Ink}else{Theme::Paper},
                    ToggleContrast if p.theme==Theme::Contrast=>p.theme=prior,
                    ToggleContrast=>{prior=p.theme;p.theme=Theme::Contrast;}
                    ToggleSize=>p.large_text=!p.large_text,
                    ToggleMotion=>p.reduced_motion=!p.reduced_motion,
                    ToggleArt=>p.show_art=!p.show_art,
                    _=>unreachable!(),
                }
                self.preferences(p,now)?;
                self.last_theme=prior;
            }
            Up|Down if self.app==App::Notes=>{
                let at=super::layout::Scene::new(self).step(action==Down);
                self.note.scroll_to(at)?;
            }
            Up|Down if self.app==App::Files=>{
                let (start,limit,_)=super::layout::Scene::new(self).file_window();
                self.first_visible=if action==Up {start.saturating_sub(1)}else{(start+1).min(limit)};
            }
            Up|Down if self.app==App::Terminal=>{
                self.terminal.top=super::layout::Scene::new(self).step(action==Down);
            }
            Recall if self.app==App::Terminal&&self.terminal.can_recall()=>{
                self.terminal.recall();
                self.focus=Focus::Command;
            }
            CutText|CopyText if self.app==App::Notes && self.note_available()=>{
                let pos=self.note.position();
                let selection=pos.selection();
                if selection.is_empty(){return Err(Failure::Busy);}
                let mut item=Text::<COPY_BYTES>::new();
                item.push(&self.note.text()[selection])?;
                if action==CutText{
                    self.may_edit()?;
                    self.note.delete(false,now)?;
                }else{
                    self.note.select(pos.caret,pos.caret)?;
                }
                self.copy=item;
                self.copied_from=self.note.document();
                self.focus=Focus::Editor;
            }
            PasteText if self.has_copy()=>{
                self.may_edit()?;
                self.note.insert(self.copy.as_str(),now)?;
                self.focus=Focus::Editor;
            }
            SelectText if self.app==App::Notes && self.note_available()=>{
                self.note.select(0,self.note.text().len())?;
                self.focus=Focus::Editor;
            }
            EndSelection if self.app==App::Notes=>{
                let at=self.note.position().caret;
                self.note.select(at,at)?;
                self.focus=Focus::Editor;
            }
            Undo|Redo if self.app==App::Notes=>{
                self.may_edit()?;
                let changed=if action==Undo{self.note.undo(now)}else{self.note.redo(now)};
                if !changed{return Ok(Resulting::Unchanged);}
            }
            Edit if self.app==App::Notes=>{self.focus=Focus::Editor;return Ok(Resulting::PlaceCaret);}
            FocusCommand if self.app==App::Terminal=>{
                self.focus=Focus::Command;
                self.keyboard=self.seat.inputs()&TOUCH!=0;
            }
            FocusField if self.dialog.is_some()=>{
                self.focus=Focus::Dialog;
                self.keyboard=self.seat.inputs()&TOUCH!=0;
            }
            Keyboard if self.seat.inputs()&TOUCH!=0=>{
                self.keyboard=!self.keyboard;
                self.keys=Keys::Letters;
                self.focus=if self.dialog.is_some(){Focus::Dialog}else{self.normal_focus()};
            }
            Shift|Layer if self.keyboard&&self.seat.inputs()&TOUCH!=0=>self.keys.toggle(action),
            Key(c)=>{
                self.commit_text(self.seat.epoch(),TOUCH,c.encode_utf8(&mut[0;4]),now)?;
                self.keys.consumed();
            }
            Erase=>match self.focus{
                Focus::Editor=>{self.may_edit()?;self.note.delete(true,now)?;}
                Focus::Command=>self.terminal.input.pop(),
                Focus::Dialog=>self.field.pop(),
                _=>return Err(Failure::Busy),
            }
            Save=>{self.may_write()?;return Ok(Resulting::Save);}
            None=>return Ok(Resulting::Unchanged),
            _=>return Err(Failure::Unsupported),
        }
        Ok(Resulting::Changed)
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn approved_copies_keep_editor_history_and_cannot_overwrite_existing_files(){
        let (mut storage,mut buf)=([0;2048],[0;512]);
        let mut w=Workspace::sample(47,&mut storage,&mut buf).unwrap();
        let first=w.note.text().to_owned();
        w.note.select(0,8).unwrap();
        w.note.insert("Tuesday",1).unwrap();
        assert_eq!(w.store_note_copy("busy",2),Err(Failure::Busy));
        w.save(|_|Ok(())).unwrap();
        w.note.select(0,7).unwrap();
        let previous=w.continuity();
        let selected=w.selected;
        let id=w.store_note_copy("River\n🌠",3).unwrap();
        assert_eq!(w.docs.find(ROOT,"Shared card"),Ok(id));
        assert_eq!(w.store_note_copy("stale",4),Err(Failure::Busy));
        w.save(|_|Ok(())).unwrap();
        let second=w.store_note_copy("North",5).unwrap();
        assert_eq!(w.docs.find(ROOT,"Shared card 2"),Ok(second));
        assert_eq!(w.docs.get(id).unwrap().data,"River\n🌠".as_bytes());
        w.save(|_|Ok(())).unwrap();
        assert_eq!(w.continuity(),previous);
        assert_eq!(w.selected,selected);
        assert!(w.note.undo(6));
        assert_eq!(w.note.text(),first);
        assert!(w.note.redo(7));
        assert!(w.note.text().starts_with("Tuesday"));
    }
    #[test]
    fn refused_or_uncertain_note_copy_does_not_retry(){
        let (mut storage,mut buf)=([0;2048],[0;512]);
        let mut w=Workspace::sample(1,&mut storage,&mut buf).unwrap();
        let count=w.docs.count();
        w.readonly=true;
        assert_eq!(w.store_note_copy("read only",1),Err(Failure::ReadOnly));
        w.readonly=false;
        for bad in ["","\r","\0",&"a".repeat(257)]{
            assert_eq!(w.store_note_copy(bad,2),Err(Failure::Unsupported));
        }
        assert_eq!(count,w.docs.count());
        let id=w.store_note_copy("unconfirmed",3).unwrap();
        assert_eq!(w.save(|_|Err(FileError::Uncertain)),Err(Failure::Offline));
        assert_eq!(w.store_note_copy("again",4),Err(Failure::Offline));
        assert_eq!(w.save(|_|panic!()),Err(Failure::Offline));
        assert_eq!(w.autosave(1500,|_|panic!()),Ok(false));
        assert_eq!(w.docs.get(id).unwrap().data,b"unconfirmed");
        assert_eq!(count+1,w.docs.count());
    }
    #[test]
    fn docking_does_not_change_editing_state(){
        let (mut docs,mut buf)=([0;2048],[0;512]);
        let mut w=Workspace::sample(47,&mut docs,&mut buf).unwrap();
        w.note.select(19,22).unwrap();
        w.commit_text(1,TOUCH,"é",3).unwrap();
        w.note.select(19,21).unwrap();
        let old=w.continuity();
        assert_ne!(old.pos.top,0);
        let text=w.note.text().to_owned();
        w.change(1,Change::Dock(EXTERNAL,KEYBOARD|POINTER)).unwrap();
        assert_eq!(w.continuity(),old);
        assert!(w.commit_text(1,TOUCH,"X",4).is_err());
        assert!(w.commit_text(2,TOUCH,"X",4).is_err());
        assert_eq!(w.note.text(),text);
        w.commit_text(2,KEYBOARD,"λ",5).unwrap();
        let second=w.continuity();
        w.change(2,Change::Undock(2,TOUCH)).unwrap();
        assert_eq!(w.continuity(),second);
        assert!(w.note.text().contains("λ"));
        assert!(!w.autosave(79,|_|panic!()).unwrap());
        assert!(w.autosave(80,|_|Ok(())).unwrap());
        assert_eq!(w.docs().get(old.note).unwrap().data,w.note.text().as_bytes());
    }
    #[test]
    fn lifecycle_keeps_a_failed_save_open(){
        let (mut docs,mut buf)=([0;2048],[0;512]);
        let mut w=Workspace::sample(47,&mut docs,&mut buf).unwrap();
        let old=w.instance(App::Notes);
        w.commit_text(1,TOUCH,"!",3).unwrap();
        assert!(w.autosave(90,|_|Err(FileError::Corrupt)).is_err());
        w.switch(App::Files).unwrap();
        w.suspend(App::Notes).unwrap();
        assert_eq!(w.close(App::Notes),Err(Failure::Busy));
        assert_eq!(w.perform(Action::Trash,4),Err(Failure::Busy));
        w.switch(App::Terminal).unwrap();
        assert!(w.command("write 'Journal/Coast path' 'overwritten'",5).is_err());
        w.switch(App::Notes).unwrap();
        assert_eq!(w.instance(App::Notes),old);
        assert!(w.note.dirty());
        w.save(|_|Ok(())).unwrap();
        w.switch(App::Files).unwrap();
        w.close(App::Notes).unwrap();
        w.switch(App::Notes).unwrap();
        assert!(w.instance(App::Notes).id>old.id);
    }
    #[test]
    fn settings_are_reversible_and_private(){
        let (mut storage,mut buf)=([0;2048],[0;512]);
        let mut w=Workspace::sample(12,&mut storage,&mut buf).unwrap();
        w.switch(App::Settings).unwrap();
        for action in [Action::ToggleTheme,Action::ToggleContrast,Action::ToggleMotion,Action::ToggleSize]{
            w.perform(action,1).unwrap();
        }
        w.perform(Action::ToggleContrast,1).unwrap();
        assert_eq!(w.preferences.theme,Theme::Ink);
        w.switch(App::Terminal).unwrap();
        for cmd in ["touch .preferences","cat .preferences","trash .preferences","mv Journal .preferences"]{
            assert!(w.command(cmd,3).is_err());
        }
        let prefs=w.preferences;
        w.save(|_|Ok(())).unwrap();
        let n=w.docs().snapshot().len();
        let id=w.note.document();
        drop(w);
        let t=Tree::open(&mut storage,n).unwrap();
        let mut w=Workspace::new(13,t,&mut buf,id,true).unwrap();
        assert_eq!(w.preferences,prefs);
        assert_eq!(w.commit_text(1,TOUCH,"x",7),Err(Failure::ReadOnly));
        assert_eq!(w.perform(Action::New,7),Err(Failure::ReadOnly));
    }
    #[test]
    fn files_terminal_and_notes_share_one_revision(){
        let (mut docs,mut buf)=([0;2048],[0;512]);
        let mut w=Workspace::sample(10,&mut docs,&mut buf).unwrap();
        w.switch(App::Files).unwrap();
        w.perform(Action::New,1).unwrap();
        w.commit_text(1,TOUCH,"Book",2).unwrap();
        w.perform(Action::Submit,3).unwrap();
        w.commit_text(1,TOUCH,"Page 1",5).unwrap();
        w.save(|_|Ok(())).unwrap();
        w.switch(App::Terminal).unwrap();
        w.command("cat Journal/Book",6).unwrap();
        assert_eq!(w.terminal.output.as_str(),"Page 1");
        w.command("write Journal/Book 'Page 2'",7).unwrap();
        w.command("open Journal/Book",8).unwrap();
        assert_eq!(w.note.text(),"Page 2");
        assert_eq!(w.app(),App::Notes);
    }
}
