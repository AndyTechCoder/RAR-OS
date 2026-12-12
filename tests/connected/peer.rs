//! Host-side RAR TLS interoperability endpoint. Binary records on stdio.
//! No networking, filenames, trust store, owner data or target authority.
#[allow(dead_code,unused_attributes)]
#[path="../../services/connected/lib.rs"] pub mod connected;
use connected::tls::*;
use std::io::{self,Write,Read};

fn output(b:&[u8]){
    let mut stream=io::stdout().lock();
    stream.write_all(&(b.len()as u16).to_be_bytes()).unwrap();
    stream.write_all(b).unwrap();
    stream.flush().unwrap();
}
fn input(b:&mut[u8])->usize{
    let mut stream=io::stdin().lock();
    stream.read_exact(&mut b[..5]).unwrap();
    let n=record_len(&b[..5]).unwrap().unwrap();
    stream.read_exact(&mut b[5..n]).unwrap();
    n
}

fn main(){
    let client=match std::env::args().nth(1).as_deref(){
        Some("client")=>true,Some("server")=>false,_=>panic!()
    };
    let pair=Pair::new(*b"Device01Service2",[19;32]).unwrap();
    let (mut frame,mut out)=([0;MAX_RECORD],[0;MAX_RECORD]);
    let (mut hs,n)=if client{Handshake::client(pair,[21;32],&mut out).unwrap()}
        else{(Handshake::server(pair,[22;32]).unwrap(),0)};
    output(&out[..n]);
    while !hs.ready(){
        let n=input(&mut frame);
        let sent=hs.receive(&mut frame[..n],&mut out).expect("handshake record");
        output(&out[..sent]);
    }
    let mut channel=hs.finish().unwrap();
    let n=input(&mut frame);
    let Ok(Incoming::Data(request))=channel.receive(&mut frame[..n]) else{panic!()};
    assert_eq!(request,b"an independent reference");
    let n=channel.key_update(true,&mut out).unwrap();
    let m=channel.write(b"sent by RAR OS",&mut out[n..]).unwrap();
    output(&out[..n+m]);
    let n=input(&mut frame);
    assert_eq!(channel.receive(&mut frame[..n]),Ok(Incoming::KeyUpdate{reply_required:false}));
    let n=input(&mut frame);
    assert_eq!(channel.receive(&mut frame[..n]),Ok(Incoming::Data(b"after key update")));
    let n=channel.close(&mut out).unwrap();
    output(&out[..n]);
    let n=input(&mut frame);
    assert_eq!(channel.receive(&mut frame[..n]),Ok(Incoming::Close));
    channel.finish().unwrap();
}
