//! Host-only readback reference. Never linked into a guest. This selects
//! explicit expected views independently of the shell input state machine.
#[allow(dead_code,unused_attributes)]
#[path="../../../services/adaptive/lib.rs"]
mod services;

use services::{
    display::Display,font::Cache,layout,nearby,render,sha256::sha256,
    share::{Page,Scene},tree::Tree,ui::Preferences,workspace::{EXTERNAL,PANEL,Workspace},
};
use std::fmt::Write;

fn sample(token:&str)->String{
    let n=u32::from_str_radix(token,16).unwrap();
    let mut text=format!("North pier walk\nRoute  {token}\nMeet by the jetty at nine.\nBring a flask and the red map.\n\nTide samples\n");
    for i in 0..512{
        let height=120+(i*37+n%93)%189;
        writeln!(&mut text,"Point {i:03}  Tide {height:03} cm").unwrap();
    }
    assert_eq!(text.len(),11880);
    text
}
fn record(side:u8,label:&str,d:Display,pixels:Vec<u32>){
    assert!(!pixels.contains(&u32::MAX));
    let mut ppm=format!("P6\n{} {}\n255\n",d.width,d.height).into_bytes();
    for pixel in pixels{ppm.extend_from_slice(&pixel.to_be_bytes()[1..]);}
    let hex:String=sha256(&ppm).unwrap().iter().map(|b|format!("{b:02x}")).collect();
    println!("IMAGE {side} {label} {} {hex}",d.width);
}
fn panel(side:u8,name:&str,display:Display,page:Page,primary:bool,pointer:Option<(i32,i32)>){
    let mut pixels=vec![u32::MAX;display.width as usize*display.height as usize];
    let s=Scene{display,page,prefs:Preferences::STANDARD,primary,pointer};
    nearby::render(s,&mut pixels,&mut Cache::new()).unwrap();
    record(side,name,display,pixels);
}
fn delivered(side:u8,token:&str){
    let mut bytes=vec![0;65536];
    let mut backing=vec![0;32768];
    let mut tree=Tree::fresh(&mut bytes).unwrap();
    let folder=tree.mkdir(0,"Journal").unwrap();
    let id=tree.create(folder,"Field notes",sample(token).as_bytes()).unwrap();
    let w=Workspace::new(1,tree,&mut backing,id,false).unwrap();
    let mut pixels=vec![u32::MAX;320*480];
    let mut cache=Cache::new();
    assert!(render::physical(&w,&mut pixels,&mut cache,layout::Scene::new(&w).g.screen));
    let message=if side==1{"Saved on paired device"}else{"Saved in Journal"};
    assert!(render::delivery(&w,&mut pixels,&mut cache,message));
    record(side,"notice",PANEL,pixels);
}
fn job(mode:&str,token:&str){
    assert!(token.len()==8 && token.bytes().all(|b|b.is_ascii_hexdigit()&&!b.is_ascii_uppercase()));
    let delivered_state=match mode{
        "offline"|"localtimeout"=>Some([Page::Offline;2]),
        "decline"=>Some([Page::Declined;2]),
        "unpaired"|"silent"|"offertimeout"=>Some([Page::Stopped;2]),
        "lostreceipt"=>Some([Page::CheckPeer,Page::SavedHere]),
        "pair"=>None,
        _=>panic!("invalid profile"),
    };
    let offer=matches!(mode,"pair"|"lostreceipt"|"decline");
    for side in 1..=2{
        if side==1{
            panel(1,"send",PANEL,Page::Share(11880),false,None);
        }else{
            panel(2,"listen",PANEL,Page::Listen,false,None);
            if mode!="localtimeout"{
                panel(2,"default",EXTERNAL,Page::Listen,false,None);
            }
            if !matches!(mode,"offline"|"localtimeout"){
                panel(2,"focused",EXTERNAL,Page::Listen,true,None);
            }
            if offer||mode=="offertimeout"{
                panel(2,"proposal",EXTERNAL,Page::Review(11880),false,None);
            }
            if offer{
                panel(2,"pointer",EXTERNAL,Page::Review(11880),false,Some((390,393)));
                panel(2,"compact",PANEL,Page::Review(11880),false,None);
            }
        }
        if let Some(pages)=delivered_state{
            panel(side,"outcome",if side==1||offer||mode=="localtimeout"{PANEL}else{EXTERNAL},pages[side as usize-1],false,None);
        }else{
            delivered(side,token);
        }
    }
}
fn main(){
    let jobs=std::env::args().nth(1).unwrap();
    assert!(jobs.split(' ').count()<=32);
    for args in jobs.split(' '){
        let (mode,token)=args.split_once(',').unwrap();
        println!("JOB {mode} {token}");
        job(mode,token);
    }
}
