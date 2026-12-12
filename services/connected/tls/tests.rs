use super::*;
fn pair()->Pair{Pair::new(*b"Device01Service2",[19;32]).unwrap()}
fn begin()->(Handshake,Handshake,Vec<u8>){
    let mut m=vec![0;FLIGHT];
    let (a,n)=Handshake::client(pair(),[21;32],&mut m).unwrap();
    m.truncate(n);
    (a,Handshake::server(pair(),[22;32]).unwrap(),m)
}
fn handshake()->(Channel,Channel){
    let (mut a,mut b,mut first)=begin();
    let mut middle=[0;FLIGHT];
    let mut last=[0;FLIGHT];
    let n=b.receive(&mut first,&mut middle).unwrap();
    assert!(!b.ready());
    let mut pos=0;
    let mut sent=0;
    while pos<n{
        let size=record_len(&middle[pos..n]).unwrap().unwrap();
        sent+=a.receive(&mut middle[pos..pos+size],&mut last[sent..]).unwrap();
        pos+=size;
    }
    assert!(sent>0&&a.ready()&&!b.ready());
    assert_eq!(b.receive(&mut last[..sent],&mut []),Ok(0));
    (a.finish().unwrap(),b.finish().unwrap())
}
#[test]
fn handshake_traffic_rotation_and_bilateral_close(){
    let (mut a,mut b)=handshake();
    let mut frame=[0;MAX_RECORD];
    for i in 0..5{
        for len in [0,1,16,128,MAX_DATA]{
            let payload=vec![i;len];
            let n=a.write(&payload,&mut frame).unwrap();
            assert_eq!(b.receive(&mut frame[..n]),Ok(Incoming::Data(&payload)));
        }
        let n=a.key_update(true,&mut frame).unwrap();
        assert_eq!(b.receive(&mut frame[..n]),Ok(Incoming::KeyUpdate{reply_required:true}));
        let n=b.key_update(false,&mut frame).unwrap();
        assert_eq!(a.receive(&mut frame[..n]),Ok(Incoming::KeyUpdate{reply_required:false}));
        let n=b.write(b"reply",&mut frame).unwrap();
        assert_eq!(a.receive(&mut frame[..n]),Ok(Incoming::Data(b"reply")));
    }
    let n=a.close(&mut frame).unwrap();
    assert_eq!(b.receive(&mut frame[..n]),Ok(Incoming::Close));
    let n=b.close(&mut frame).unwrap();
    assert_eq!(a.receive(&mut frame[..n]),Ok(Incoming::Close));
    a.finish().unwrap();
    b.finish().unwrap();
}
#[test]
fn replay_aborts_both_directions(){
    let (mut a,mut b)=handshake();
    let mut frame=[0;128];
    let n=a.write(b"secret",&mut frame).unwrap();
    let mut repeat=frame;
    assert_eq!(b.receive(&mut frame[..n]),Ok(Incoming::Data(b"secret")));
    assert_eq!(b.receive(&mut repeat[..n]),Err(Error::Authentication));
    assert_eq!(b.write(b"more",&mut frame),Err(Error::State));
    assert_eq!(a.finish(),Err(Error::Truncated));
}

#[test]
fn handshake_requires_exact_binder_identity_and_service(){
    let (_,_,first)=begin();
    let mut out=[0;FLIGHT];
    for wrong in [Pair::new(*b"Device01Service3",[19;32]).unwrap(),
                  Pair::new(*b"Device01Service2",[18;32]).unwrap()]{
        let mut b=Handshake::server(wrong,[55;32]).unwrap();
        assert_eq!(b.receive(&mut first.clone(),&mut out),Err(Error::Authentication));
        assert_eq!(b.receive(&mut first.clone(),&mut out),Err(Error::State));
    }
    for i in 5..first.len(){
        let mut corrupt=first.clone();
        corrupt[i]^=1;
        let mut b=Handshake::server(pair(),[22;32]).unwrap();
        let reply=b.receive(&mut corrupt,&mut out);
        // Framing mutations can leave a partial message pending.
        assert!(!b.ready()&&reply.unwrap_or(0)==0);
        assert!(b.finish().is_err());
    }
    assert!(Pair::new(*b"Device01Service2",[0;32]).is_err());
    assert!(Pair::new([0;16],[1;32]).is_err());
    assert!(Handshake::server(pair(),[0;32]).is_err());
}

#[test]
fn record_truncation_and_corruption_fail_closed(){
    let mut exact=[0;128];
    let (mut a,_)=handshake();
    let size=a.write(b"only once",&mut exact).unwrap();
    for i in 0..size{
        let (_,mut b)=handshake();
        let mut bytes=exact;
        bytes[i]^=0x80;
        let copy=bytes;
        assert!(b.receive(&mut bytes[..size]).is_err());
        assert_eq!(copy,bytes);
        assert_eq!(b.receive(&mut exact[..size]),Err(Error::State));
        let (_,mut c)=handshake();
        assert!(c.receive(&mut exact[..i]).is_err());
        assert!(c.finish().is_err());
    }
}
#[test]
fn every_two_record_split_of_the_client_hello(){
    let (_,_,first)=begin();
    for split in 1..first.len()-5{
        let mut server=Handshake::server(pair(),[22;32]).unwrap();
        let mut response=[0;FLIGHT];
        for (i,p) in [&first[5..5+split],&first[5+split..]].iter().enumerate(){
            let mut r=vec![22,3,3,0,p.len()as u8];
            r.extend_from_slice(p);
            let size=server.receive(&mut r,&mut response).unwrap();
            assert_eq!(size==0,i==0);
        }
        assert!(!server.ready());
        assert!(server.finish().is_err());
    }
}
#[test]
fn client_finished_is_bound_to_the_new_ephemeral(){
    let (mut a,mut b,mut hello)=begin();
    let mut old=hello.clone();
    let mut other=Handshake::server(pair(),[91;32]).unwrap();
    let mut flight=[0;FLIGHT];
    let mut reply=[0;FLIGHT];
    other.receive(&mut old,&mut reply).unwrap();
    let n=b.receive(&mut hello,&mut flight).unwrap();
    let mut tail=&mut flight[..n];
    let mut used=0;
    while !tail.is_empty(){
        let len=record_len(tail).unwrap().unwrap();
        let (packet,next)=tail.split_at_mut(len);
        used+=a.receive(packet,&mut reply[used..]).unwrap();
        tail=next;
    }
    assert!(a.ready());
    assert_eq!(other.receive(&mut reply[..used],&mut []),Err(Error::Authentication));
    assert!(other.finish().is_err());
    assert_eq!(b.receive(&mut reply[..used],&mut []),Ok(0));
    assert!(b.ready());
}
#[test]
fn oversize_reassembly_and_repeated_dummy_messages_fail_closed(){
    let mut frame=vec![HS,3,3,0,4,1,1,0,0];
    let mut s=Handshake::server(pair(),[22;32]).unwrap();
    assert_eq!(s.receive(&mut frame,&mut []),Err(Error::Bounds));
    let (mut a,_,_)=begin();
    assert_eq!(a.receive(&mut [20,3,3,0,1,1],&mut []),Ok(0));
    assert!(a.receive(&mut [20,3,3,0,1,1],&mut []).is_err());
    for bytes in [[23,3,3,0xff,0xff],[23,3,3,0,0],[22,3,3,0x10,0x11]]{
        assert_eq!(record_len(&bytes),Err(Error::Bounds));
    }
}

#[test]
fn crossing_requests_and_stale_epoch_data(){
    let (mut a,mut b)=handshake();
    let mut left=[0;64];
    let mut right=[0;64];
    let n=a.key_update(true,&mut left).unwrap();
    let m=b.key_update(true,&mut right).unwrap();
    let mut stale=left;
    assert_eq!(b.receive(&mut left[..n]),Ok(Incoming::KeyUpdate{reply_required:true}));
    assert_eq!(a.receive(&mut right[..m]),Ok(Incoming::KeyUpdate{reply_required:true}));
    let len=a.key_update(false,&mut left).unwrap();
    let m=b.key_update(false,&mut right).unwrap();
    assert_eq!(b.receive(&mut left[..len]),Ok(Incoming::KeyUpdate{reply_required:false}));
    assert_eq!(a.receive(&mut right[..m]),Ok(Incoming::KeyUpdate{reply_required:false}));
    let len=a.write(b"next",&mut left).unwrap();
    assert_eq!(b.receive(&mut left[..len]),Ok(Incoming::Data(b"next")));
    assert_eq!(b.receive(&mut stale[..n]),Err(Error::Authentication));
}
#[test]
fn only_short_data_output_can_be_retried(){
    let (mut a,mut b)=handshake();
    assert_eq!(a.write(&[0;MAX_DATA+1],&mut []),Err(Error::Bounds));
    assert_eq!(a.close(&mut [0;24]),Err(Error::State));
    assert_eq!(b.key_update(false,&mut []),Err(Error::Bounds));
    assert_eq!(b.close(&mut [0;24]),Err(Error::State));
}
