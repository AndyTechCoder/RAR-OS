//! Private two-bank snapshot store. One writer, no implicit initialization.
//! See docs/interfaces/adaptive-documents-v0.md. Lab keys only.
use super::{aead,sha256::{Sha256,sha256},tree::{Tree,MAX}};

pub type Sector=[u8;512];
const BANK:u32=8192;
const CHUNK:usize=496;
// Both native generations, even at the maximum admitted size, end
// strictly before the private half of their respective banks.
const _:()=assert!(MAX.div_ceil(CHUNK)<BANK as usize/2);
const ZERO:Sector=[0;512];
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub enum Error { Io, Corrupt, ReadOnly, Invalid, Stale, Uncertain, Capacity }

pub trait Block {
    fn read(&mut self,lba:u32,out:&mut Sector)->Result<(),Error>;
    fn write(&mut self,lba:u32,input:&Sector)->Result<(),Error>;
    fn flush(&mut self)->Result<(),Error>;
}

#[derive(Clone,Copy)]
struct Header {
    aad:[u8;64],
    generation:u64,
    transaction:u64,
    size:usize,
}

fn bank(generation:u64)->u32 {if generation&1==1 {0} else {BANK}}

impl Header {
    fn nonce(&self,index:u32)->[u8;12] {
        let mut nonce=[0;12];
        nonce[..8].copy_from_slice(&self.transaction.to_le_bytes());
        nonce[8..].copy_from_slice(&index.to_le_bytes());
        nonce
    }

    fn from_tree(tree:&Tree<'_>,generation:u64,transaction:u64)->Result<Self,Error>{
        let mut aad=[0;64];
        let size=tree.snapshot().len();
        aad[..8].copy_from_slice(b"RARVOL00");
        aad[8..16].copy_from_slice(&generation.to_le_bytes());
        aad[16..24].copy_from_slice(&transaction.to_le_bytes());
        aad[24..28].copy_from_slice(&(size as u32).to_le_bytes());
        aad[32..].copy_from_slice(&sha256(tree.snapshot()).map_err(|_|Error::Capacity)?);
        Ok(Self{aad,generation,transaction,size})
    }

    fn parse(sector:&Sector,key:&[u8;32],base:u32)->Result<Option<Self>,Error>{
        if *sector==ZERO {return Ok(None);}
        let generation=u64::from_le_bytes(sector[8..16].try_into().unwrap());
        let transaction=u64::from_le_bytes(sector[16..24].try_into().unwrap());
        let size=u32::from_le_bytes(sector[24..28].try_into().unwrap())as usize;
        if &sector[..8]!=b"RARVOL00" || generation==0 || transaction==0 ||
            bank(generation)!=base || !(16..=MAX).contains(&size) ||
            sector[28..32]!=[0;4] || sector[80..].iter().any(|&v|v!=0){
            return Err(Error::Corrupt);
        }
        let h=Self{aad:sector[..64].try_into().unwrap(),generation,transaction,size};
        let tag=sector[64..80].try_into().unwrap();
        aead::open(key,&h.nonce(0),&h.aad,&mut [],&tag).map_err(|_|Error::Corrupt)?;
        Ok(Some(h))
    }

    fn header(&self,key:&[u8;32])->Result<Sector,Error>{
        let mut out=ZERO;
        out[..64].copy_from_slice(&self.aad);
        out[64..80].copy_from_slice(&aead::seal(key,&self.nonce(0),&self.aad,&mut [])
            .map_err(|_|Error::Invalid)?);
        Ok(out)
    }

    fn visit(&self,disk:&mut impl Block,key:&[u8;32],mut emit:impl FnMut(usize,&[u8]))->Result<(),Error>{
        let mut hash=Sha256::new();
        for (i,start) in (0..self.size).step_by(CHUNK).enumerate(){
            let index=i as u32+1;
            let mut s=ZERO;
            disk.read(bank(self.generation)+index,&mut s)?;
            let tag=s[CHUNK..].try_into().unwrap();
            aead::open(key,&self.nonce(index),&self.aad,&mut s[..CHUNK],&tag)
                .map_err(|_|Error::Corrupt)?;
            let len=CHUNK.min(self.size-start);
            if s[len..CHUNK].iter().any(|&v|v!=0) {return Err(Error::Corrupt);}
            hash.update(&s[..len]).map_err(|_|Error::Capacity)?;
            emit(start,&s[..len]);
        }
        if hash.finalize()!=self.aad[32..] {return Err(Error::Corrupt);}
        Ok(())
    }
}

pub struct Volume {
    key:[u8;32],
    current:Option<Header>,
    read_only:bool,
    last_transaction:u64,
    headers:[Sector;2],
}

impl Volume {
    pub fn read_only(&self)->bool { self.read_only }
    pub fn generation(&self)->u64 { self.current.map_or(0,|h|h.generation) }
    pub fn last_transaction(&self)->u64 { self.last_transaction }

    fn headers(disk:&mut impl Block)->Result<[Sector;2],Error>{
        let mut raw=[ZERO;2];
        disk.read(0,&mut raw[0])?;
        disk.read(BANK,&mut raw[1])?;
        Ok(raw)
    }

    /// The caller attests that the whole medium was freshly provisioned.
    /// No implicit formatting on recovery, even when both headers are absent.
    pub fn provision_lab(disk:&mut impl Block,key:[u8;32])->Result<Self,Error>{
        let headers=Self::headers(disk)?;
        if headers!=[ZERO;2] {return Err(Error::Invalid);}
        Ok(Self{key,current:None,read_only:false,last_transaction:0,headers})
    }

    /// Staging storage is caller-owned scratch, never the active workspace.
    pub fn mount(disk:&mut impl Block,key:[u8;32],scratch:&mut[u8])->Result<(Self,usize),Error>{
        let headers=Self::headers(disk)?;
        let mut choices=[None;2];
        let mut read_only=false;
        for i in 0..2 {
            match Header::parse(&headers[i],&key,i as u32*BANK) {
                Ok(choice)=>choices[i]=choice,
                Err(_)=>read_only=true,
            }
        }
        choices.sort_unstable_by_key(|h|core::cmp::Reverse(h.map_or(0,|v|v.generation)));
        if let [Some(a),Some(b)]=choices {
            if a.generation!=b.generation+1 || a.transaction<=b.transaction {return Err(Error::Corrupt);}
        }
        // An erased newer header is indistinguishable from an unused bank.
        // Never resume writes across that ambiguity.
        if choices[1].is_none() {read_only=true;}
        // Authenticate the older tree before authorizing new writes.
        // Checking its header alone misses damage in a rollback sector.
        // Reuse the staging area, never leave the older tail behind.
        if let Some(old)=choices[1] {
            if old.size>scratch.len() || scratch.len()>MAX {return Err(Error::Capacity);}
            let loaded=old.visit(disk,&key,|at,data|scratch[at..at+data.len()].copy_from_slice(data));
            read_only|=loaded.is_err()||Tree::open(scratch,old.size).is_err();
            scratch[..old.size].fill(0);
            if let Err(e)=loaded && e!=Error::Corrupt{return Err(e);}
        }
        let last_transaction=choices[0].map_or(0,|h|h.transaction);
        for h in choices.into_iter().flatten(){
            if h.size>scratch.len() || scratch.len()>MAX {return Err(Error::Capacity);}
            let loaded=h.visit(disk,&key,|at,data|scratch[at..at+data.len()].copy_from_slice(data));
            if loaded.is_ok() && Tree::open(scratch,h.size).is_ok() {
                return Ok((Self{key,current:Some(h),read_only,last_transaction,headers},h.size));
            }
            scratch[..h.size].fill(0);
            if let Err(e)=loaded {
                if e!=Error::Corrupt {return Err(e);}
            }
            read_only=true;
        }
        Err(Error::Corrupt)
    }

    /// A unique, increasing transaction number must be supplied by the
    /// provisioning service, including across restart or abandoned writes.
    pub fn commit(&mut self,disk:&mut impl Block,tree:&Tree<'_>,transaction:u64)->Result<u64,Error>{
        if self.read_only {return Err(Error::ReadOnly);}
        if transaction<=self.last_transaction {return Err(Error::Stale);}
        let generation=self.generation().checked_add(1).ok_or(Error::Capacity)?;
        let h=Header::from_tree(tree,generation,transaction)?;
        if Self::headers(disk)?!=self.headers {
            self.read_only=true;
            return Err(Error::Stale);
        }
        // Verify current data before touching the only rollback copy.
        if let Some(active)=self.current {
            if let Err(e)=active.visit(disk,&self.key,|_,_|{}) {
                self.read_only=true;
                return Err(e);
            }
        }
        self.read_only=true;
        self.last_transaction=transaction;
        let header=h.header(&self.key)?;
        let base=bank(generation);
        disk.write(base,&ZERO).map_err(|_|Error::Uncertain)?;
        disk.flush().map_err(|_|Error::Uncertain)?;
        for (i,data) in tree.snapshot().chunks(CHUNK).enumerate(){
            let index=i as u32+1;
            let mut sector=ZERO;
            sector[..data.len()].copy_from_slice(data);
            let tag=aead::seal(&self.key,&h.nonce(index),&h.aad,&mut sector[..CHUNK])
                .map_err(|_|Error::Uncertain)?;
            sector[CHUNK..].copy_from_slice(&tag);
            disk.write(base+index,&sector).map_err(|_|Error::Uncertain)?;
        }
        disk.flush().map_err(|_|Error::Uncertain)?;
        disk.write(base,&header).map_err(|_|Error::Uncertain)?;
        disk.flush().map_err(|_|Error::Uncertain)?;
        let mut confirm=ZERO;
        disk.read(base,&mut confirm).map_err(|_|Error::Uncertain)?;
        if confirm!=header {return Err(Error::Uncertain);}
        h.visit(disk,&self.key,|_,_|{}).map_err(|_|Error::Uncertain)?;
        self.headers[(base/BANK)as usize]=header;
        self.current=Some(h);
        self.read_only=false;
        Ok(generation)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[derive(Clone,Default)]
    struct Medium {
        pages:BTreeMap<u32,Sector>,
        written:usize,
        fail:Option<(usize,usize)>,
    }
    impl Block for Medium {
        fn read(&mut self,lba:u32,out:&mut Sector)->Result<(),Error>{
            if lba>=2*BANK {return Err(Error::Io);}
            *out=*self.pages.get(&lba).unwrap_or(&ZERO);
            Ok(())
        }
        fn write(&mut self,lba:u32,data:&Sector)->Result<(),Error>{
            assert!(lba<2*BANK);
            self.written+=1;
            let sector=self.pages.entry(lba).or_insert(ZERO);
            if let Some((at,n))=self.fail {
                if self.written==at {
                    sector[..n].copy_from_slice(&data[..n]);
                    return Err(Error::Io);
                }
            }
            *sector=*data;
            Ok(())
        }
        fn flush(&mut self)->Result<(),Error>{
            self.written+=1;
            if self.fail.is_some_and(|(at,_)|at==self.written){return Err(Error::Io);}
            Ok(())
        }
    }
    const KEY:[u8;32]=[43;32];
    fn seeded()->(Medium,Volume){
        let mut disk=Medium::default();
        let mut v=Volume::provision_lab(&mut disk,KEY).unwrap();
        let mut storage=[0;2000];
        let mut t=Tree::fresh(&mut storage).unwrap();
        let id=t.create(0,"work",b"old").unwrap();
        v.commit(&mut disk,&t,1).unwrap();
        t.write(id,1,&[3;1111]).unwrap();
        v.commit(&mut disk,&t,2).unwrap();
        disk.written=0;
        (disk,v)
    }
    #[test]
    fn encrypted_roundtrip_wrong_key_and_tamper() {
        let (mut disk,mut v)=seeded();
        let mut storage=[0;2000];
        assert!(!disk.pages[&1].windows(4).any(|window|window==b"work"));
        assert!(Volume::mount(&mut disk,[0;32],&mut storage).is_err());
        assert!(Volume::provision_lab(&mut disk,KEY).is_err());
        disk.pages.get_mut(&(BANK+1)).unwrap()[303]^=1;
        let mut buf=[0;2000];
        let t=Tree::fresh(&mut buf).unwrap();
        assert_eq!(v.commit(&mut disk,&t,3),Err(Error::Corrupt));
        let (mut fallback,n)=Volume::mount(&mut disk,KEY,&mut storage).unwrap();
        assert!(fallback.read_only());
        let prior=Tree::open(&mut storage,n).unwrap();
        assert_eq!(prior.get(1).unwrap().data,b"old");
        assert_eq!(fallback.commit(&mut disk,&prior,4),Err(Error::ReadOnly));
        assert_eq!(disk.written,0);
    }
    #[test]
    fn every_sector_prefix_and_flush_failure_preserves_a_whole_version() {
        let mut storage=[0;2000];
        let mut next=Tree::fresh(&mut storage).unwrap();
        next.create(0,"after",&[19;777]).unwrap();
        let (original,mut v)=seeded();
        let mut complete=original.clone();
        assert_eq!(v.commit(&mut complete,&next,3),Ok(3));
        assert_eq!(v.commit(&mut complete,&next,3),Err(Error::Stale));
        for fail in 1..=complete.written {
            for prefix in 0..=512 {
                let mut disk=original.clone();
                let mut scratch=[0;2000];
                let (mut vol,_)=Volume::mount(&mut disk,KEY,&mut scratch).unwrap();
                disk.fail=Some((fail,prefix));
                assert_eq!(vol.commit(&mut disk,&next,3),Err(Error::Uncertain));
                assert!(vol.read_only());
                let (after,n)=Volume::mount(&mut disk,KEY,&mut scratch).unwrap();
                let tree=Tree::open(&mut scratch,n).unwrap();
                match after.generation(){
                    2=>assert_eq!(tree.get(1).unwrap().data,&[3;1111]),
                    3=>assert_eq!(tree.snapshot(),next.snapshot()),
                    _=>panic!("torn state at {fail}/{prefix}"),
                }
            }
        }
    }
    #[test]
    fn corrupted_older_body_preserves_newer_tree_but_prevents_writes(){
        let (mut disk,_)=seeded();
        disk.pages.get_mut(&1).unwrap()[267]^=1;
        let mut scratch=[0;2000];
        let (mut v,n)=Volume::mount(&mut disk,KEY,&mut scratch).unwrap();
        let t=Tree::open(&mut scratch,n).unwrap();
        assert_eq!(t.get(1).unwrap().data,&[3;1111]);
        assert!(v.read_only());
        assert_eq!(v.generation(),2);
        assert_eq!(v.commit(&mut disk,&t,3),Err(Error::ReadOnly));
        assert_eq!(disk.written,0);
    }
    #[test]
    fn zero_newest_header_is_not_a_writable_mount(){
        let (mut disk,_)=seeded();
        disk.pages.insert(BANK,ZERO);
        let mut scratch=[0;2000];
        let (after,_)=Volume::mount(&mut disk,KEY,&mut scratch).unwrap();
        assert_eq!(after.generation(),1);
        assert!(after.read_only());
    }
    #[test]
    fn stale_writer_and_cross_bank_replay() {
        let (mut disk,mut v)=seeded();
        let mut scratch=[0;2000];
        let (mut stale,n)=Volume::mount(&mut disk,KEY,&mut scratch).unwrap();
        let tree=Tree::open(&mut scratch,n).unwrap();
        v.commit(&mut disk,&tree,3).unwrap();
        assert_eq!(stale.commit(&mut disk,&tree,4),Err(Error::Stale));
        disk.pages.insert(1,disk.pages[&(BANK+1)]);
        let (after,_)=Volume::mount(&mut disk,KEY,&mut scratch).unwrap();
        assert!(after.read_only());
        assert_eq!(after.generation(),2);
    }
}
