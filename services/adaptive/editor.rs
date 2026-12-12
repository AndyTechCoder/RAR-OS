//! UTF-8 editor with stable document identity and a bounded undo log.
//! The buffer is supplied by the owning task. There is no global clipboard.
#![forbid(unsafe_code)]
use super::tree::{Error, Tree, FILE_MAX};
use core::{ops::Range,str};

const HISTORY:usize=24;
pub const UNDO_BYTES:usize=12*1024;
pub const SAVE_AFTER:u64=75; // 100 Hz lab clock, debounce for 750 ms
pub const MAX_DIRTY:u64=500;

#[derive(Clone,Copy,Debug,Default,PartialEq,Eq)]
pub struct Position {
    pub anchor:usize,
    pub caret:usize,
    pub top:usize,
}
impl Position {
    pub fn selection(self)->Range<usize>{
        self.anchor.min(self.caret)..self.anchor.max(self.caret)
    }
}

#[derive(Clone,Copy)]
struct Edit {
    prior:Position,
    offset:usize,
    old:usize,
    new:usize,
}
impl Edit {
    const EMPTY:Self=Self{prior:Position{anchor:0,caret:0,top:0},offset:0,old:0,new:0};
    fn end(self)->usize{self.offset+self.old+self.new}
}
enum Replacement<'a>{Input(&'a[u8]),Saved(Range<usize>)}

#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub enum Movement { Left,Right,Start,End,LineStart,LineEnd,Up,Down }

/// Cover combining marks, variation selectors, common join sequences,
/// CRLF, emoji modifiers and regional pairs. Bytes are never normalized.
/// A full UAX #29 engine can replace these helpers independently.
pub fn extending(c:char)->bool {
    matches!(c as u32, 0x300..=0x36f|0x483..=0x489|0x1ab0..=0x1aff|0x1dc0..=0x1dff|
             0x20d0..=0x20ff|0xfe00..=0xfe0f|0xfe20..=0xfe2f|0x1f3fb..=0x1f3ff|0xe0100..=0xe01ef)
}
fn regional(c:char)->bool { (0x1f1e6..=0x1f1ff).contains(&(c as u32)) }

pub fn cluster_len(s:&str)->usize {
    let mut chars=s.chars();
    let Some(first)=chars.next() else{return 0;};
    if first=='\r' && chars.as_str().starts_with('\n') {return 2;}
    if first.is_control(){return first.len_utf8();}
    let mut count=first.len_utf8();
    let mut join=false;
    let mut flag=regional(first);
    for c in chars {
        if c.is_control() || !(join || flag && regional(c) || extending(c) || c=='\u{200d}') {break;}
        join=c=='\u{200d}';
        flag=false;
        count+=c.len_utf8();
    }
    count
}
fn line_start(text:&str,at:usize)->usize {
    text[..at].rfind('\n').map_or(0,|i|i+1)
}
fn line_end(text:&str,at:usize)->usize {
    match text[at..].find('\n'){
        Some(i) if i>0 && text.as_bytes()[at+i-1]==b'\r'=>at+i-1,
        Some(i)=>at+i,
        None=>text.len(),
    }
}
/// Remove one supported text cluster without re-encoding the prefix.
pub fn without_last(text:&str)->&str{
    &text[..previous(text,text.len())]
}
fn previous(text:&str,at:usize)->usize {
    if at==0 {return 0;}
    let c=text[..at].chars().next_back().unwrap();
    let prior=at-c.len_utf8();
    if c=='\n' && text[..prior].ends_with('\r'){return prior-1;}
    if !(extending(c)||regional(c)||c=='\u{200d}'||text[..prior].ends_with('\u{200d}')) {return prior;}
    let mut pos=line_start(text,at);
    while pos<at {
        let next=pos+cluster_len(&text[pos..at]);
        if next==at {break;}
        pos=next;
    }
    pos
}

pub struct Editor<'a> {
    id:u32,
    version:u32,
    bytes:&'a mut[u8],
    len:usize,
    pos:Position,
    first_edit:Option<u64>,
    last_edit:u64,
    undo:[Edit;HISTORY],
    log:[u8;UNDO_BYTES],
    start:usize,
    used:usize,
    current:usize,
}
impl<'a> Editor<'a> {
    pub fn new(bytes:&'a mut[u8])->Self {
        Self{id:0,version:0,bytes,len:0,pos:Position::default(),first_edit:None,last_edit:0,
             undo:[Edit::EMPTY;HISTORY],log:[0;UNDO_BYTES],start:0,used:0,current:0}
    }
    pub fn open(&mut self,tree:&Tree<'_>,id:u32)->Result<(),Error>{
        if self.dirty(){return Err(Error::Conflict);}
        let file=tree.get(id)?;
        if file.directory {return Err(Error::WrongKind);}
        if file.data.len()>self.bytes.len(){return Err(Error::Full);}
        str::from_utf8(file.data).map_err(|_|Error::Invalid)?;
        self.bytes[..self.len].fill(0);
        self.bytes[..file.data.len()].copy_from_slice(file.data);
        self.len=file.data.len();
        self.id=id;
        self.version=file.version;
        self.pos=Position::default();
        self.used=0;
        self.start=0;
        self.current=0;
        self.undo.fill(Edit::EMPTY);
        self.log.fill(0);
        Ok(())
    }
    pub fn text(&self)->&str{str::from_utf8(&self.bytes[..self.len]).unwrap()}
    pub fn document(&self)->u32{self.id}
    pub fn version(&self)->u32{self.version}
    pub fn position(&self)->Position{self.pos}
    pub fn dirty(&self)->bool{self.first_edit.is_some()}
    pub fn due(&self,now:u64)->bool {
        self.first_edit.is_some_and(|first|now.saturating_sub(self.last_edit)>=SAVE_AFTER ||
                                     now.saturating_sub(first)>=MAX_DIRTY)
    }
    pub fn select(&mut self,anchor:usize,caret:usize)->Result<(),Error>{
        let s=self.text();
        if !s.is_char_boundary(anchor) || !s.is_char_boundary(caret){return Err(Error::Invalid);}
        self.pos.anchor=anchor;
        self.pos.caret=caret;
        Ok(())
    }
    pub fn scroll_to(&mut self,at:usize)->Result<(),Error>{
        if !self.text().is_char_boundary(at) {return Err(Error::Invalid);}
        self.pos.top=at;
        Ok(())
    }
    pub fn scroll(&mut self,lines:i16) {
        let mut at=self.pos.top;
        let s=self.text();
        for _ in 0..lines.unsigned_abs() {
            if lines>0 {
                let Some(i)=s[at..].find('\n') else {break;};
                at+=i+1;
            } else if at>0 {
                at=line_start(s,previous(s,at));
            } else {break;}
        }
        self.pos.top=at;
    }
    pub fn navigate(&mut self,motion:Movement,extend:bool){
        use Movement::*;
        let s=self.text();
        let p=self.pos;
        let at=p.caret;
        self.pos.caret=match motion {
            Left if !extend && at!=p.anchor=>at.min(p.anchor),
            Right if !extend && at!=p.anchor=>at.max(p.anchor),
            Left=>previous(s,at),
            Right=>at+cluster_len(&s[at..]),
            Start=>0,End=>s.len(),
            LineStart=>line_start(s,at),LineEnd=>line_end(s,at),
            Up|Down=>{
                let current=line_start(s,at);
                let mut target=if motion==Up {
                    if current==0 {0} else {line_start(s,current-1)}
                } else {
                    s[at..].find('\n').map_or(s.len(),|i|at+i+1)
                };
                let limit=line_end(s,target);
                let mut from=current;
                while from<at && target<limit {
                    target+=cluster_len(&s[target..limit]);
                    from+=cluster_len(&s[from..at]);
                }
                target
            }
        };
        if !extend {self.pos.anchor=self.pos.caret;}
    }
    pub fn delete(&mut self,back:bool,now:u64)->Result<(),Error>{
        if self.id==0{return Err(Error::Missing);}
        let prior=self.pos;
        if self.pos.anchor==self.pos.caret {
            self.navigate(if back {Movement::Left} else {Movement::Right},true);
        }
        let result=self.insert("",now);
        if result.is_err(){self.pos=prior;}
        result
    }
    pub fn fits(&self,added:usize)->bool{
        let removed=self.pos.selection().len();
        added<=self.bytes.len().min(FILE_MAX)-(self.len-removed)&&removed+added<=UNDO_BYTES
    }
    pub fn insert(&mut self,content:&str,now:u64)->Result<(),Error>{
        if self.id==0{return Err(Error::Missing);}
        let range=self.pos.selection();
        let old=range.len();
        let new=content.len();
        if old==0 && new==0{return Ok(());}
        if !self.fits(new){return Err(Error::Full);}
        let size=old+new;
        // A branch reuses the redo tail. Entries remain contiguous in the
        // byte arena even when the metadata ring wraps. Compact only when
        // the incoming record cannot fit at the end.
        let mut end=if self.current==0{0}else{
            self.undo[(self.start+self.current-1)%HISTORY].end()
        };
        while self.current>0 && (self.current==HISTORY ||
            end-self.undo[self.start].offset+size>UNDO_BYTES){
            self.start=(self.start+1)%HISTORY;
            self.current-=1;
        }
        if self.current==0{
            end=0;
        }else if end+size>UNDO_BYTES{
            let begin=self.undo[self.start].offset;
            self.log.copy_within(begin..end,0);
            end-=begin;
            for i in 0..self.current{
                self.undo[(self.start+i)%HISTORY].offset-=begin;
            }
        }
        let delta=Edit{prior:self.pos,offset:end,old,new};
        self.log[end..end+old].copy_from_slice(&self.bytes[range.clone()]);
        self.log[end+old..delta.end()].copy_from_slice(content.as_bytes());
        self.undo[(self.start+self.current)%HISTORY]=delta;
        self.current+=1;
        self.used=self.current;
        self.splice(range,Replacement::Input(content.as_bytes()),now);
        Ok(())
    }
    fn splice(&mut self,range:Range<usize>,data:Replacement<'_>,now:u64){
        let data=match data{
            Replacement::Input(bytes)=>bytes,
            Replacement::Saved(saved)=>&self.log[saved],
        };
        let after=range.start+data.len();
        self.bytes.copy_within(range.end..self.len,after);
        self.bytes[range.start..after].copy_from_slice(data);
        let len=self.len-range.len()+data.len();
        if self.len>len {self.bytes[len..self.len].fill(0);}
        self.len=len;
        if self.pos.top>range.start {
            self.pos.top=after+self.pos.top.saturating_sub(range.end);
        }
        self.pos.caret=after;
        self.pos.anchor=after;
        self.first_edit.get_or_insert(now);
        self.last_edit=now;
    }
    pub fn can_undo(&self)->bool{self.current>0}
    pub fn can_redo(&self)->bool{self.current<self.used}
    pub fn undo(&mut self,now:u64)->bool{
        if !self.can_undo(){return false;}
        self.current-=1;
        let d=self.undo[(self.start+self.current)%HISTORY];
        let at=d.prior.selection().start;
        self.splice(at..at+d.new,Replacement::Saved(d.offset..d.offset+d.old),now);
        self.pos=d.prior;
        true
    }
    pub fn redo(&mut self,now:u64)->bool{
        if !self.can_redo(){return false;}
        let d=self.undo[(self.start+self.current)%HISTORY];
        self.current+=1;
        self.pos=d.prior;
        self.splice(d.prior.selection(),Replacement::Saved(d.offset+d.old..d.end()),now);
        true
    }

    /// The in-memory version advances even on a failed physical commit.
    /// Keep the unsaved indicator until the durable sink confirms acceptance.
    pub fn save(&mut self,tree:&mut Tree<'_>,commit:impl FnOnce(&Tree<'_>)->Result<(),Error>)->Result<(),Error>{
        if self.dirty() {
            let item=tree.get(self.id)?;
            if self.version!=item.version{return Err(Error::Conflict);}
            if item.data!=&self.bytes[..self.len] {
                self.version=tree.write(self.id,self.version,&self.bytes[..self.len])?;
            }
        }
        commit(tree)?;
        self.first_edit=None;
        Ok(())
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    fn fixture<'a>(storage:&'a mut[u8],text:&str)->Tree<'a>{
        let mut t=Tree::fresh(storage).unwrap();
        t.create(0,"Résumé",text.as_bytes()).unwrap();
        t
    }
    #[test]
    fn mixed_history_matches_a_full_snapshot_model_across_holes_wrap_and_branching(){
        let mut storage=[0u8;256];
        let tree=fixture(&mut storage,"seed");
        let mut scratch=vec![0;42000];
        let mut editor=Editor::new(&mut scratch);
        editor.open(&tree,1).unwrap();
        let mut seed=194146817u32;
        let mut rnd=||{seed=seed.wrapping_mul(1664525).wrapping_add(1013904223);seed};
        let mut states=vec![String::from("seed")];
        let mut costs=Vec::new();
        let mut cursor:usize=0;
        for step in 0..2200{
            match rnd()%11{
                0..=2=>{
                    assert_eq!(editor.undo(step),cursor>0);
                    cursor=cursor.saturating_sub(1);
                }
                3=>{
                    assert_eq!(editor.redo(step),cursor<costs.len());
                    cursor=(cursor+1).min(costs.len());
                }
                _=>{
                    let mut text=states[cursor].clone();
                    let at=rnd()as usize%(text.len()+1);
                    let old=(rnd()as usize%3200).min(text.len()-at);
                    let bytes=if step%101==0{UNDO_BYTES+1}else if step%17==0{1}else{rnd()as usize%1857+1};
                    let new=char::from(b'a'+(rnd()%26)as u8).to_string().repeat(bytes);
                    editor.select(at+old,at).unwrap();
                    let prior=editor.position();
                    let cost=old+bytes;
                    if cost>UNDO_BYTES||text.len()-old+bytes>42000{
                        assert_eq!(editor.insert(&new,step),Err(Error::Full));
                        assert_eq!(editor.position(),prior);
                    }else{
                        editor.insert(&new,step).unwrap();
                        text.replace_range(at..at+old,&new);
                        states.truncate(cursor+1);
                        costs.truncate(cursor);
                        states.push(text);
                        costs.push(cost);
                        while costs.len()>HISTORY||costs.iter().sum::<usize>()>UNDO_BYTES{
                            states.remove(0);
                            costs.remove(0);
                        }
                        cursor=costs.len();
                    }
                }
            }
            assert!(editor.text()==states[cursor],"content at {step}");
            assert_eq!(editor.can_undo(),cursor>0);
            assert_eq!(editor.can_redo(),cursor<costs.len());
        }
    }

    #[test]
    fn oversize_cluster_delete_is_atomic_in_both_directions(){
        let value=format!("e{}","\u{301}".repeat(UNDO_BYTES/2));
        let mut storage=vec![0;UNDO_BYTES+256];
        let tree=fixture(&mut storage,&value);
        let mut scratch=vec![0;UNDO_BYTES+64];
        let mut e=Editor::new(&mut scratch);
        e.open(&tree,1).unwrap();
        for back in [false,true]{
            let at=if back{value.len()}else{0};
            e.select(at,at).unwrap();
            let pos=e.position();
            assert_eq!(e.delete(back,5),Err(Error::Full));
            assert_eq!(e.position(),pos);
            assert_eq!(e.text(),value);
            assert!(!e.dirty()&&!e.can_undo());
        }
    }
    #[test]
    fn unicode_history_and_selection(){
        let mut store=[0;512];
        let s="e\u{301}👩🏿‍🚀🇬🇷\r\n🍎";
        let t=fixture(&mut store,s);
        let mut scratch=[0;256];
        let mut e=Editor::new(&mut scratch);
        e.open(&t,1).unwrap();
        assert_eq!(e.select(0,2),Err(Error::Invalid));
        for _ in 0..5 {e.navigate(Movement::Right,false);}
        assert_eq!(e.position().caret,s.len());
        for _ in 0..5 {e.delete(true,1).unwrap();}
        assert_eq!(e.text(),"");
        for _ in 0..5 {assert!(e.undo(2));}
        assert_eq!(e.text(),s);
        assert!(e.redo(3));
        e.insert("z",3).unwrap();
        assert!(!e.redo(3));
        assert!(e.text().ends_with("\r\nz"));
    }
    #[test]
    fn save_preserves_conflicts_and_failed_commits(){
        let mut store=[0;512];
        let mut t=fixture(&mut store,"a");
        let mut scratch=[0;8];
        let mut e=Editor::new(&mut scratch);
        e.open(&t,1).unwrap();
        e.insert("b",5).unwrap();
        assert!(!e.due(79) && e.due(80));
        assert_eq!(e.open(&t,1),Err(Error::Conflict));
        assert_eq!(e.save(&mut t,|_|Err(Error::Full)),Err(Error::Full));
        assert!(e.dirty());
        e.save(&mut t,|_|Ok(())).unwrap();
        assert!(!e.dirty());
        assert_eq!(t.get(1).unwrap().version,2);
        t.write(1,2,b"new").unwrap();
        e.insert("c",100).unwrap();
        assert_eq!(e.save(&mut t,|_|panic!()),Err(Error::Conflict));
        assert!(e.dirty());
        assert_eq!(e.text(),"bca");
    }
    #[test]
    fn undo_ring_and_scroll_are_bounded(){
        let mut store=[0;512];
        let t=fixture(&mut store,"a\nb\nc");
        let mut scratch=[0;96];
        let mut e=Editor::new(&mut scratch);
        e.open(&t,1).unwrap();
        e.scroll(2);
        e.navigate(Movement::End,false);
        for n in 0..40 {e.insert("λ",n).unwrap();}
        assert_eq!(e.position().top,4);
        for _ in 0..HISTORY {assert!(e.undo(43));}
        assert!(!e.undo(43));
        for _ in 0..HISTORY {assert!(e.redo(43));}
        assert_eq!(e.text().len(),85);
        let p=e.position();
        assert_eq!(e.insert("Hi everybody",50),Err(Error::Full));
        assert_eq!(e.position(),p);
        e.scroll(-2);
        assert_eq!(e.position().top,0);
    }
}
