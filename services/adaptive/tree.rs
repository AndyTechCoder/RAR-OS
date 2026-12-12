//! Compact, allocation-free workspace tree. Offsets are rebuilt on mount.
//! All fallible checks precede mutation. See adaptive-documents-v0.md.
#![forbid(unsafe_code)]
use core::str;

const HEADER:usize=16;
const RECORD:usize=80;
const NAME:usize=62;
pub const CAP:usize=128;
pub const FILE_MAX:usize=256*1024;
pub const MAX:usize=1024*1024;
pub const ROOT:u32=0;
const PREFERENCES:&str=".preferences";
const DIR:u8=1;
const TRASH:u8=2;

#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub enum Error { Uncertain, Corrupt, Invalid, Missing, Conflict, Full, Cycle, WrongKind, NotEmpty }

#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub struct Item<'a> {
    pub id:u32, pub parent:u32, pub version:u32, pub directory:bool,
    pub trashed:bool, pub name:&'a str, pub data:&'a [u8],
}

pub struct Tree<'a> {
    storage:&'a mut [u8],
    offsets:[usize; CAP],
    len:usize,
    used:usize,
}

fn number(bytes:&[u8], at:usize)->u32 {
    u32::from_le_bytes(bytes[at..at+4].try_into().unwrap())
}
fn put(bytes:&mut[u8],at:usize,value:u32){
    bytes[at..at+4].copy_from_slice(&value.to_le_bytes());
}
fn valid(name:&str)->bool {
    !matches!(name,""|"."|"..") && name.len()<=NAME && name.trim()==name &&
    !name.chars().any(|c| c.is_control() || matches!(c,'/'|'\\'|'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))
}

impl<'a> Tree<'a> {
    /// Initialize only in scratch. Mounting a volume never calls this on error.
    pub fn fresh(storage:&'a mut [u8])->Result<Self,Error> {
        if !(HEADER..=MAX).contains(&storage.len()) {return Err(Error::Full);}
        storage[..8].copy_from_slice(b"RARTREE0");
        put(storage,8,1);
        put(storage,12,0);
        Self::open(storage,HEADER)
    }

    pub fn open(storage:&'a mut [u8],used:usize)->Result<Self,Error> {
        if !(HEADER..=MAX).contains(&storage.len()) || !(HEADER..=storage.len()).contains(&used)
            || &storage[..8]!=b"RARTREE0" {return Err(Error::Corrupt);}
        let len=number(storage,12) as usize;
        if len>CAP {return Err(Error::Corrupt);}
        let mut offsets=[0;CAP];
        let mut cursor=HEADER;
        let mut last=0;
        for offset in &mut offsets[..len] {
            *offset=cursor;
            let record=storage[..used].get(cursor..cursor+RECORD).ok_or(Error::Corrupt)?;
            let id=number(record,0);
            let bytes=number(record,12) as usize;
            let flags=record[16];
            let n=record[17] as usize;
            if id<=last || number(record,8)==0 || flags & !(DIR|TRASH)!=0 ||
               bytes>FILE_MAX || flags&DIR!=0 && bytes!=0 || n>NAME ||
               !str::from_utf8(&record[18..18+n]).is_ok_and(valid) ||
               record[18+n..].iter().any(|&v|v!=0) {return Err(Error::Corrupt);}
            cursor+=RECORD+bytes;
            last=id;
        }
        if cursor!=used || number(storage,8)<=last {return Err(Error::Corrupt);}
        let tree=Self{storage,offsets,len,used};
        for i in 0..len {
            let item=tree.at(i);
            if item.parent==ROOT && item.name==PREFERENCES &&
                (item.directory||item.trashed||item.data.len()!=4){return Err(Error::Corrupt);}
            tree.ancestry(item.parent,item.id,false).map_err(|_|Error::Corrupt)?;
            if !item.trashed && tree.taken(item.parent,item.name,item.id) {return Err(Error::Corrupt);}
        }
        Ok(tree)
    }

    pub fn snapshot(&self)->&[u8]{&self.storage[..self.used]}
    pub fn available(&self)->usize{self.storage.len()-self.used}
    pub fn count(&self)->usize{self.len}

    fn at(&self,i:usize)->Item<'_>{
        let row=&self.storage[self.offsets[i]..];
        Item {
            id:number(row,0),parent:number(row,4),version:number(row,8),
            directory:row[16]&DIR!=0,trashed:row[16]&TRASH!=0,
            name:str::from_utf8(&row[18..18+row[17]as usize]).unwrap(),
            data:&row[RECORD..RECORD+number(row,12)as usize],
        }
    }

    fn pos(&self,id:u32)->Result<usize,Error>{
        self.offsets[..self.len].binary_search_by_key(&id,|&at|number(self.storage,at))
            .map_err(|_|Error::Missing)
    }

    fn ancestry(&self,mut dir:u32,except:u32,live:bool)->Result<(),Error>{
        for _ in 0..=self.len {
            if dir==ROOT {return Ok(());}
            if dir==except {return Err(Error::Cycle);}
            let item=self.at(self.pos(dir)?);
            if !item.directory {return Err(Error::WrongKind);}
            if live && item.trashed {return Err(Error::Missing);}
            dir=item.parent;
        }
        Err(Error::Cycle)
    }

    fn taken(&self,parent:u32,name:&str,except:u32)->bool{
        (0..self.len).any(|i| {
            let item=self.at(i);
            item.id!=except && item.parent==parent && !item.trashed && item.name==name
        })
    }

    pub(super) fn destination(&self,parent:u32,name:&str,except:u32)->Result<(),Error>{
        if !valid(name) || parent==ROOT && name==PREFERENCES {return Err(Error::Invalid);}
        self.ancestry(parent,except,true)?;
        if self.taken(parent,name,except) {return Err(Error::Conflict);}
        Ok(())
    }

    pub fn get(&self,id:u32)->Result<Item<'_>,Error>{
        let item=self.at(self.pos(id)?);
        if item.trashed || item.parent==ROOT && item.name==PREFERENCES {return Err(Error::Missing);}
        self.ancestry(item.parent,id,true)?;
        Ok(item)
    }

    pub fn list(&self,parent:u32)->Result<impl Iterator<Item=Item<'_>>,Error>{
        self.ancestry(parent,ROOT,true)?;
        Ok((0..self.len).map(|i|self.at(i)).filter(move |item|item.parent==parent&&!item.trashed&&!(parent==ROOT&&item.name==PREFERENCES)))
    }

    pub fn trash_items(&self)->impl Iterator<Item=Item<'_>>{
        (0..self.len).map(|i|self.at(i)).filter(|item|item.trashed)
    }

    pub fn find(&self,parent:u32,name:&str)->Result<u32,Error>{
        self.list(parent)?.find(|e|e.name==name).map(|e|e.id).ok_or(Error::Missing)
    }

    pub fn resolve(&self,start:u32,path:&str)->Result<u32,Error>{
        if path.is_empty() || path.len()>1024 {return Err(Error::Invalid);}
        let mut id=if path.starts_with('/') {ROOT} else {start};
        self.ancestry(id,ROOT,true)?;
        for part in path.split('/').filter(|p|!p.is_empty()) {
            self.ancestry(id,ROOT,true)?;
            id=match part {
                "."=>id, ".." if id==ROOT=>ROOT, ".."=>self.get(id)?.parent,
                name=>self.find(id,name)?,
            };
        }
        if path.ends_with('/') {self.ancestry(id,ROOT,true)?;}
        Ok(id)
    }

    fn set_name(&mut self,at:usize,name:&str){
        self.storage[at+17]=name.len() as u8;
        self.storage[at+18..at+RECORD].fill(0);
        self.storage[at+18..at+18+name.len()].copy_from_slice(name.as_bytes());
    }

    fn reserve(&mut self,parent:u32,name:&str,flags:u8,size:usize)->Result<u32,Error>{
        self.destination(parent,name,ROOT)?;
        self.append(parent,name,flags,size)
    }

    pub(super) fn preferences(&self)->Option<Item<'_>>{
        (0..self.len).map(|i|self.at(i)).find(|e|e.parent==ROOT && e.name==PREFERENCES)
    }

    pub(super) fn set_preferences(&mut self,bytes:[u8;4])->Result<(),Error>{
        if let Some(item)=self.preferences(){
            let i=self.pos(item.id)?;
            self.bump(i)?;
            let start=self.offsets[i]+RECORD;
            self.storage[start..start+4].copy_from_slice(&bytes);
        } else {
            self.append(ROOT,PREFERENCES,0,4)?;
            self.storage[self.used-4..self.used].copy_from_slice(&bytes);
        }
        Ok(())
    }

    fn append(&mut self,parent:u32,name:&str,flags:u8,size:usize)->Result<u32,Error>{
        if self.len==CAP || size>FILE_MAX || RECORD+size>self.available(){return Err(Error::Full);}
        let id=number(self.storage,8);
        let next=id.checked_add(1).ok_or(Error::Full)?;
        let at=self.used;
        self.offsets[self.len]=at;
        self.len+=1;
        self.used+=RECORD+size;
        put(self.storage,8,next);
        put(self.storage,12,self.len as u32);
        put(self.storage,at,id);
        put(self.storage,at+4,parent);
        put(self.storage,at+8,1);
        put(self.storage,at+12,size as u32);
        self.storage[at+16]=flags;
        self.set_name(at,name);
        Ok(id)
    }

    pub fn mkdir(&mut self,parent:u32,name:&str)->Result<u32,Error>{
        self.reserve(parent,name,DIR,0)
    }

    pub fn create(&mut self,parent:u32,name:&str,contents:&[u8])->Result<u32,Error>{
        let id=self.reserve(parent,name,0,contents.len())?;
        self.storage[self.used-contents.len()..self.used].copy_from_slice(contents);
        Ok(id)
    }

    pub fn copy(&mut self,id:u32,parent:u32,name:&str)->Result<u32,Error>{
        let item=self.get(id)?;
        if item.directory {return Err(Error::WrongKind);}
        let len=item.data.len();
        let start=self.offsets[self.pos(id)?]+RECORD;
        let new=self.reserve(parent,name,0,len)?;
        self.storage.copy_within(start..start+len,self.used-len);
        Ok(new)
    }

    fn bump(&mut self,i:usize)->Result<u32,Error>{
        let at=self.offsets[i]+8;
        let next=number(self.storage,at).checked_add(1).ok_or(Error::Full)?;
        put(self.storage,at,next);
        Ok(next)
    }

    pub fn rename(&mut self,id:u32,parent:u32,name:&str)->Result<(),Error>{
        self.get(id)?;
        self.destination(parent,name,id)?;
        let i=self.pos(id)?;
        self.bump(i)?;
        put(self.storage,self.offsets[i]+4,parent);
        self.set_name(self.offsets[i],name);
        Ok(())
    }

    fn slide(&mut self,i:usize,old_end:usize,new_end:usize) {
        self.storage.copy_within(old_end..self.used,new_end);
        for at in &mut self.offsets[i+1..self.len] {*at=*at-old_end+new_end;}
        let new_len=self.used-old_end+new_end;
        if new_len<self.used {self.storage[new_len..self.used].fill(0);}
        self.used=new_len;
    }

    pub fn write(&mut self,id:u32,version:u32,data:&[u8])->Result<u32,Error>{
        let old=self.get(id)?;
        if old.directory {return Err(Error::WrongKind);}
        if old.version!=version {return Err(Error::Conflict);}
        let size=old.data.len();
        if data.len()>FILE_MAX || data.len()>self.available()+size {return Err(Error::Full);}
        let i=self.pos(id)?;
        let at=self.offsets[i];
        let start=at+RECORD;
        let next=self.bump(i)?;
        if size!=data.len(){self.slide(i,start+size,start+data.len());}
        put(self.storage,at+12,data.len() as u32);
        self.storage[start..start+data.len()].copy_from_slice(data);
        Ok(next)
    }

    pub fn trash(&mut self,id:u32)->Result<(),Error>{
        self.get(id)?;
        let i=self.pos(id)?;
        self.bump(i)?;
        self.storage[self.offsets[i]+16]|=TRASH;
        Ok(())
    }

    pub fn restore(&mut self,id:u32)->Result<(),Error>{
        let i=self.pos(id)?;
        let item=self.at(i);
        if !item.trashed {return Err(Error::Invalid);}
        self.destination(item.parent,item.name,id)?;
        self.bump(i)?;
        self.storage[self.offsets[i]+16]&=!TRASH;
        Ok(())
    }

    pub fn purge(&mut self,id:u32)->Result<(),Error>{
        let i=self.pos(id)?;
        let item=self.at(i);
        if !item.trashed {return Err(Error::Invalid);}
        if (0..self.len).any(|j|self.at(j).parent==id){return Err(Error::NotEmpty);}
        let start=self.offsets[i];
        self.slide(i,start+RECORD+item.data.len(),start);
        self.offsets.copy_within(i+1..self.len,i);
        self.len-=1;
        put(self.storage,12,self.len as u32);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn folders_edits_and_recovery() {
        let mut storage=[0;4096];
        let mut tree=Tree::fresh(&mut storage).unwrap();
        let a=tree.mkdir(0,"Trips").unwrap();
        let b=tree.mkdir(a,"Japan").unwrap();
        let c=tree.create(b,"新しいノート",b"day one").unwrap();
        let d=tree.copy(c,a,"Plan").unwrap();
        assert_eq!(tree.rename(a,b,"loop"),Err(Error::Cycle));
        assert_eq!(tree.resolve(a,"Japan/新しいノート"),Ok(c));
        assert_eq!(tree.resolve(b,"../Plan"),Ok(d));
        let next=tree.write(c,1,b"a much longer note").unwrap();
        assert_eq!(tree.write(c,1,b"stale"),Err(Error::Conflict));
        tree.write(c,next,b"ok").unwrap();
        assert_eq!(tree.get(d).unwrap().data,b"day one");
        tree.trash(a).unwrap();
        assert_eq!(tree.get(c),Err(Error::Missing));
        assert_eq!(tree.purge(a),Err(Error::NotEmpty));
        let other=tree.mkdir(ROOT,"Trips").unwrap();
        assert_eq!(tree.restore(a),Err(Error::Conflict));
        tree.rename(other,ROOT,"Other").unwrap();
        tree.restore(a).unwrap();
        tree.trash(b).unwrap();
        tree.restore(b).unwrap();
        tree.rename(d,b,"moved").unwrap();
        tree.trash(c).unwrap();
        tree.purge(c).unwrap();
        assert_eq!(tree.restore(c),Err(Error::Missing));
        let n=tree.snapshot().len();
        let tree=Tree::open(&mut storage,n).unwrap();
        assert_eq!(tree.resolve(0,"/Trips/Japan/moved"),Ok(d));
        assert_eq!(tree.get(d).unwrap().data,b"day one");
    }
    #[test]
    fn invalid_mutations_are_atomic() {
        let mut storage=[0;100];
        let mut tree=Tree::fresh(&mut storage).unwrap();
        let id=tree.create(0,"a",b"1234").unwrap();
        let before=tree.snapshot().to_vec();
        for name in ["","..",".","a/b","a\\b","bad ","\n","\u{202e}abc"] {
            assert_eq!(tree.rename(id,0,name),Err(Error::Invalid));
        }
        assert_eq!(tree.write(id,1,b"12345"),Err(Error::Full));
        assert_eq!(tree.create(0,"extra",b""),Err(Error::Full));
        assert_eq!(tree.snapshot(),before);
    }
    #[test]
    fn canonical_decoding_and_random_edits() {
        let mut storage=vec![0;65536];
        let mut tree=Tree::fresh(&mut storage).unwrap();
        let mut expected=Vec::new();
        for i in 0..80 {
            let item=tree.create(0,&format!("File{i}"),&[i]).unwrap();
            expected.push((item,vec![i]));
        }
        let mut seed=17u32;
        for _ in 0..1000 {
            seed=seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let (id,content)=&mut expected[(seed%80)as usize];
            let bytes=vec![seed as u8;((seed>>9)%480)as usize];
            let v=tree.get(*id).unwrap().version;
            tree.write(*id,v,&bytes).unwrap();
            *content=bytes;
        }
        let used=tree.snapshot().len();
        let tree=Tree::open(&mut storage,used).unwrap();
        for (id,content) in expected {assert_eq!(tree.get(id).unwrap().data,content);}
        let mut buf=tree.snapshot().to_vec();
        for length in (0..buf.len()).step_by(19){assert!(Tree::open(&mut buf,length).is_err());}
        buf[HEADER+17]=255;
        assert!(Tree::open(&mut buf,used).is_err());
    }
    #[test]
    fn rejects_persisted_cycles_and_invalid_parents() {
        let mut storage=[0;1024];
        let mut t=Tree::fresh(&mut storage).unwrap();
        let first=t.mkdir(0,"first").unwrap();
        let second=t.mkdir(first,"second").unwrap();
        let file=t.create(0,"file",b"").unwrap();
        let size=t.snapshot().len();
        for bad in [first,second,file,99] {
            put(&mut storage,HEADER+4,bad);
            assert!(Tree::open(&mut storage,size).is_err());
        }
    }
}
