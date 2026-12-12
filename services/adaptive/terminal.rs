//! File commands for the user's own workspace. No host paths, command
//! substitution, script execution or access to other application volumes.
#![forbid(unsafe_code)]
use super::tree::{CAP, Error, ROOT, Tree};
use core::{fmt::{self,Write},str};

#[derive(Clone,Debug,Eq,PartialEq)]
pub struct Text<const N:usize> { data:[u8;N], len:usize }
impl<const N:usize> Text<N>{
    pub const fn new()->Self{Self{data:[0;N],len:0}}
    pub fn as_str(&self)->&str{str::from_utf8(&self.data[..self.len]).unwrap()}
    pub fn push(&mut self,s:&str)->Result<(),Error>{
        if s.len()>N-self.len{return Err(Error::Full);}
        self.data[self.len..self.len+s.len()].copy_from_slice(s.as_bytes());
        self.len+=s.len();
        Ok(())
    }
    pub fn clear(&mut self){self.data[..self.len].fill(0); self.len=0;}
    pub fn pop(&mut self){
        let i=super::editor::without_last(self.as_str()).len();
        self.data[i..self.len].fill(0);
        self.len=i;
    }
}
impl<const N:usize> Write for Text<N>{
    fn write_str(&mut self,s:&str)->fmt::Result{self.push(s).map_err(|_|fmt::Error)}
}

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Effect { View, Open(u32), Modified(u32) }

// Each bin row has a decimal u32, two spaces, a name and a newline.
// Both directory listings and a full path fit in the same buffer.
const RESPONSE:usize=CAP*(10+2+62+1);
pub struct Terminal{
    cwd:u32,
    pub output:Text<RESPONSE>,
    document:Option<(u32,u32)>,
    pub input:Text<512>,
    last:Text<512>,
    pub(super) top:usize,
}
impl Terminal {
    pub const fn new()->Self{Self{cwd:ROOT,output:Text::new(),input:Text::new(),last:Text::new(),top:0,document:None}}
    pub fn directory(&self)->u32{self.cwd}
    pub fn view<'a>(&'a self,t:&'a Tree<'_>)->(&'a str,usize){
        let text=if let Some((id,revision))=self.document{
            let Some(data)=t.get(id).ok().filter(|f|f.version==revision)
                .and_then(|f|str::from_utf8(f.data).ok()) else{
                    return ("File changed or unavailable. Run cat again.",0);
                };
            data
        }else{self.output.as_str()};
        (text,if self.top<text.len()&&text.is_char_boundary(self.top){self.top}else{0})
    }
    pub fn can_recall(&self)->bool{self.input.as_str().is_empty()&&!self.last.as_str().is_empty()}
    pub fn recall(&mut self){
        if self.can_recall(){self.input=self.last.clone();}
    }
    pub fn submit(&mut self,t:&mut Tree<'_>,writable:bool)->Result<Effect,Error>{
        let input=core::mem::replace(&mut self.input,Text::new());
        let result=self.execute(t,input.as_str(),writable);
        self.last=input;
        result
    }
    pub fn execute(&mut self,t:&mut Tree<'_>,line:&str,writable:bool)->Result<Effect,Error>{
        self.top=0;
        self.document=None;
        self.output.clear();
        let result=self.run(t,line,writable);
        if let Err(e)=result {
            self.output.clear();
            let _=self.output.push(match e{
                Error::Missing=>"File or folder not found",
                Error::Full=>"The file or output is too large",
                Error::Conflict=>"Name in use or changes blocked",
                Error::WrongKind=>"That item has the wrong type",
                Error::NotEmpty=>"The folder still has items",
                Error::Cycle=>"A folder cannot contain itself",
                Error::Invalid=>"Check the command and its arguments",
                Error::Corrupt=>"Unable to read the workspace",
                Error::Uncertain=>"Storage unavailable. Edits are in memory.",
            });
        }
        result
    }
    fn run(&mut self,t:&mut Tree<'_>,line:&str,writable:bool)->Result<Effect,Error>{
        use Effect::*;
        if line.len()>512 || line.chars().any(char::is_control){return Err(Error::Invalid);}
        let mut words=["";3];
        let count=split(line,&mut words)?;
        if t.list(self.cwd).is_err(){self.cwd=ROOT;}
        let dir=self.cwd;
        match &words[..count]{
            ["help"]=>self.output.push("ls  pwd  cd  stat  cat  open\nmkdir  touch  write  cp  mv\ntrash  bin  restore  clear\nQuote names with spaces.")?,
            ["clear"]|[]=>(),
            ["pwd"]=>{
                let mut path=[ROOT;CAP];
                let mut n=0;
                let mut here=dir;
                while here!=ROOT{
                    path[n]=here;
                    n+=1;
                    here=t.get(here)?.parent;
                }
                if n==0{self.output.push("/")?;}
                for &id in path[..n].iter().rev(){
                    self.output.push("/")?;
                    self.output.push(t.get(id)?.name)?;
                }
            }
            ["cd",path]=>{
                let id=t.resolve(dir,path)?;
                let _entries=t.list(id)?;
                self.cwd=id;
            }
            ["ls"]|["ls",_]=>{
                let id=if count==1{dir}else{t.resolve(dir,words[1])?};
                for item in t.list(id)? {
                    self.output.push(item.name)?;
                    self.output.push(if item.directory {"/\n"}else{"\n"})?;
                }
            }
            ["bin"]=>{
                for item in t.trash_items(){
                    writeln!(&mut self.output,"{}  {}",item.id,item.name).map_err(|_|Error::Full)?;
                }
            }
            ["cat",path]=>{
                let f=t.get(t.resolve(dir,path)?)?;
                if f.directory{return Err(Error::WrongKind);}
                let data=str::from_utf8(f.data).map_err(|_|Error::Invalid)?;
                if data.chars().any(|c|c.is_control() && !matches!(c,'\n'|'\t'|'\r')){
                    return Err(Error::Invalid);
                }
                if data.len()<=RESPONSE{self.output.push(data)?;}
                else{self.document=Some((f.id,f.version));}
            }
            ["stat",path]=>{
                let f=t.get(t.resolve(dir,path)?)?;
                write!(&mut self.output,"{}  #{}\nRevision {}   {} bytes",f.name,f.id,
                       f.version,f.data.len()).map_err(|_|Error::Full)?;
            }
            ["open",path]=>return Ok(Open(t.resolve(dir,path)?)),
            _ if !writable=>return Err(Error::Conflict),
            ["mkdir",path]|["touch",path]=>{
                let (parent,name)=target(t,dir,path)?;
                return Ok(Modified(if words[0]=="mkdir" {t.mkdir(parent,name)?}
                    else {t.create(parent,name,&[])?}));
            }
            ["write",path,text]=>{
                let id=t.resolve(dir,path)?;
                let v=t.get(id)?.version;
                t.write(id,v,text.as_bytes())?;
                return Ok(Modified(id));
            }
            ["cp",source,dest]|["mv",source,dest]=>{
                let id=t.resolve(dir,source)?;
                let (p,name)=target(t,dir,dest)?;
                if words[0]=="cp"{return Ok(Modified(t.copy(id,p,name)?));}
                t.rename(id,p,name)?;
                return Ok(Modified(id));
            }
            ["trash",path]=>{
                let id=t.resolve(dir,path)?;
                t.trash(id)?;
                if t.list(self.cwd).is_err(){self.cwd=ROOT;}
                return Ok(Modified(id));
            }
            ["restore",id]=>{
                let id=id.parse::<u32>().map_err(|_|Error::Invalid)?;
                t.restore(id)?;
                return Ok(Modified(id));
            }
            _=>return Err(Error::Invalid),
        }
        Ok(View)
    }
}

fn target<'a>(tree:&Tree<'_>,cwd:u32,path:&'a str)->Result<(u32,&'a str),Error>{
    match path.rsplit_once('/') {
        Some(("",name))=>Ok((ROOT,name)),
        Some((base,name))=>Ok((tree.resolve(cwd,base)?,name)),
        None=>Ok((cwd,path)),
    }
}

/// Quoted words have a single unambiguous end, no interpolation or escapes.
fn split<'a>(mut text:&'a str,words:&mut[&'a str])->Result<usize,Error>{
    let mut n=0;
    loop {
        text=text.trim_start();
        if text.is_empty(){return Ok(n);}
        if n==words.len(){return Err(Error::Invalid);}
        if let Some(quote @ ('"'|'\''))=text.chars().next(){
            text=&text[1..];
            let end=text.find(quote).ok_or(Error::Invalid)?;
            words[n]=&text[..end];
            text=&text[end+1..];
            if !text.is_empty() && !text.starts_with(char::is_whitespace){return Err(Error::Invalid);}
        }else{
            let end=text.find(char::is_whitespace).unwrap_or(text.len());
            words[n]=&text[..end];
            text=&text[end..];
        }
        n+=1;
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn one_backspace_erases_one_supported_cluster_and_wipes_its_bytes(){
        let mut input=Text::<62>::new();
        for cluster in ["a\u{301}","🇵🇹","👩🏾\u{200d}🚀","ñ","x"]{
            input.push("hi ").unwrap();
            input.push(cluster).unwrap();
            input.pop();
            assert_eq!(input.as_str(),"hi ");
            assert!(input.data[3..].iter().all(|&v|v==0));
            input.clear();
            input.pop();
            assert_eq!(input.len,0);
        }
    }
    #[test]
    fn full_listings_and_large_document_views_do_not_truncate_or_switch_revisions(){
        let mut storage=vec![0u8;super::super::tree::MAX];
        let mut tree=Tree::fresh(&mut storage).unwrap();
        let content="é".repeat(super::super::tree::FILE_MAX/2);
        let id=tree.create(ROOT,"long",content.as_bytes()).unwrap();
        let mut term=Terminal::new();
        term.execute(&mut tree,"cat long",false).unwrap();
        term.top=600;
        assert_eq!(term.view(&tree),(content.as_str(),600));
        tree.rename(id,ROOT,"renamed").unwrap();
        assert_eq!(term.view(&tree),("File changed or unavailable. Run cat again.",0));
        let mut ids=vec![id];
        for i in 1..CAP{
            let name=format!("{i:03}{}x","é".repeat(29));
            assert_eq!(name.len(),62);
            ids.push(tree.create(ROOT,&name,b"").unwrap());
        }
        term.execute(&mut tree,"ls",false).unwrap();
        assert_eq!(term.top,0);
        assert_eq!(term.view(&tree).0.lines().count(),CAP);
        for id in ids{tree.trash(id).unwrap();}
        term.execute(&mut tree,"bin",false).unwrap();
        assert_eq!(term.view(&tree).0.lines().count(),CAP);
    }

    #[test]
    fn commands_share_one_tree(){
        let mut storage=[0;4096];
        let mut tree=Tree::fresh(&mut storage).unwrap();
        let mut term=Terminal::new();
        for cmd in ["mkdir Work","cd Work","touch 'Test note'","write 'Test note' 'Going out'",
                    "cp 'Test note' /Elsewhere","mv ../Elsewhere Copy","trash Copy","bin"]{
            term.execute(&mut tree,cmd,true).unwrap();
        }
        assert_eq!(term.output.as_str(),"3  Copy\n");
        term.execute(&mut tree,"restore 3",true).unwrap();
        term.execute(&mut tree,"cat Copy",false).unwrap();
        assert_eq!(term.output.as_str(),"Going out");
        assert_eq!(term.execute(&mut tree,"open Copy",false),Ok(Effect::Open(3)));
        term.execute(&mut tree,"pwd",false).unwrap();
        assert_eq!(term.output.as_str(),"/Work");
        assert_eq!(term.execute(&mut tree,"write Copy 'no'",false),Err(Error::Conflict));
        term.execute(&mut tree,"trash /Work",true).unwrap();
        assert_eq!(term.directory(),ROOT);
        assert!(term.execute(&mut tree,"open Work/Copy",true).is_err());
    }
    #[test]
    fn parser_rejects_malformed_and_oversize_utf8(){
        let mut words=["";3];
        for line in ["cat 'abc","rm 'test'x","a b c d"] {assert!(split(line,&mut words).is_err());}
        let mut s=Text::<4>::new();
        s.push("π").unwrap();
        assert_eq!(s.push("🍏"),Err(Error::Full));
        assert_eq!(s.as_str(),"π");
        s.pop();
        assert_eq!(s.as_str(),"");
    }
}
