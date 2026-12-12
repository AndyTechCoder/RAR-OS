use super::*;
use super::super::wire::Host;
const A:Endpoint=Host{mac:[2,0,0,0,0,1],ip:[192,0,2,1]}.at(49152);
const B:Endpoint=Host{mac:[2,0,0,0,0,2],ip:[192,0,2,2]}.at(9443);
fn start()->(Connection,Connection){
    (Connection::client(A,B,u32::MAX-71,0,1_000_000).unwrap(),
     Connection::listener(B,A,u32::MAX,0,1_000_000).unwrap())
}
fn send(a:&mut Connection,now:u64)->Vec<u8>{
    let mut bytes=[0;wire::MAX_FRAME];
    let n=a.emit(now,now as u16,&mut bytes).unwrap().unwrap();
    bytes[..n].to_vec()
}
fn packet(b:&[u8])->Segment<'_>{Segment::parse(Datagram::parse(b).unwrap()).unwrap()}
fn deliver(b:&mut Connection,msg:&[u8],now:u64){b.receive(now,packet(msg)).unwrap();}
fn opened()->(Connection,Connection){
    let (mut a,mut b)=start();
    let syn=send(&mut a,0);
    assert_eq!(packet(&syn).mss,Some(MSS as u16));
    deliver(&mut b,&syn,1);
    deliver(&mut a,&send(&mut b,1),2);
    deliver(&mut b,&send(&mut a,2),3);
    assert!(a.connected()&&b.connected());
    (a,b)
}
#[test]
fn handshake_duplicate_ack_loss_and_backoff(){
    let (mut a,mut b)=start();
    let syn=send(&mut a,0);
    assert!(a.emit(99,1,&mut [0;1514]).unwrap().is_none());
    let repeat=send(&mut a,100);
    assert_eq!(packet(&syn),packet(&repeat));
    deliver(&mut b,&repeat,101);
    let response=send(&mut b,102);
    deliver(&mut a,&response,103);
    let ack=send(&mut a,104);
    assert!(!b.connected());
    deliver(&mut a,&send(&mut b,202),203);
    let again=send(&mut a,204);
    assert_eq!(packet(&ack),packet(&again));
    deliver(&mut b,&again,205);
    assert!(a.connected()&&b.connected());
    assert_eq!(b.counters.retries,1);
}
#[test]
fn gaps_duplicates_reordered_data_and_fin_wrap(){
    let (mut a,mut b)=opened();
    let data:Vec<_>=(0..2573).map(|i|(i%251)as u8).collect();
    a.write(3,&data).unwrap();
    let first=send(&mut a,4);
    let second=send(&mut a,4);
    let last=send(&mut a,4);
    assert!(packet(&second).seq<packet(&first).seq);
    deliver(&mut b,&last,4);
    deliver(&mut b,&second,5);
    deliver(&mut b,&second,5);
    assert_eq!(b.buffered(),0);
    assert_eq!(b.counters.out_of_order,3);
    deliver(&mut b,&first,6);
    deliver(&mut b,&first,7);
    assert_eq!(b.buffered(),data.len());
    let mut recovered=[0;3000];
    let n=b.read(7,&mut recovered).unwrap();
    assert_eq!(data,&recovered[..n]);
    assert_eq!(b.read(7,&mut recovered),Ok(0));
    deliver(&mut a,&send(&mut b,8),8);
    assert_eq!(a.counters.acknowledged,2573);
    a.close_write(9).unwrap();
    let fin=send(&mut a,9);
    deliver(&mut b,&fin,10);
    b.write(10,b"reply after half close").unwrap();
    b.close_write(10).unwrap();
    deliver(&mut a,&send(&mut b,10),11);
    deliver(&mut b,&send(&mut a,11),12);
    let fin=send(&mut b,12);
    deliver(&mut a,&fin,13);
    let _lost=send(&mut a,13);
    assert_eq!(a.phase(),Phase::TimeWait);
    deliver(&mut a,&send(&mut b,112),113);
    deliver(&mut b,&send(&mut a,113),114);
    assert_eq!(b.phase(),Phase::TimeWait);
    let n=a.read(114,&mut recovered).unwrap();
    assert_eq!(&recovered[..n],b"reply after half close");
    assert!(a.eof()&&b.eof());
}
#[test]
fn exact_endpoints_and_validated_resets(){
    let (mut a,mut b)=opened();
    a.write(4,b"private").unwrap();
    let p=send(&mut a,4);
    let valid=packet(&p);
    let mut altered=valid;
    altered.to.port=1;
    assert_eq!(b.receive(5,altered),Err(Error::Address));
    altered=valid;
    altered.ack=valid.ack.wrapping_add(1);
    b.receive(6,altered).unwrap();
    assert_eq!(b.buffered(),0);
    altered=Segment{payload:&[],flags:RST,ack:0,seq:valid.seq.wrapping_add(1),..valid};
    b.receive(7,altered).unwrap();
    assert!(b.connected());
    b.receive(8,valid).unwrap();
    assert_eq!(b.buffered(),7);
    altered.seq=valid.seq.wrapping_add(7);
    assert_eq!(b.receive(9,altered),Err(Error::Reset));
    assert_eq!(b.buffered(),0);
    assert_eq!(b.read(10,&mut [0;7]),Err(Error::Reset));
}
#[test]
fn cancellation_timing_limits_and_address(){
    let (mut a,mut b)=opened();
    a.write(5,&[0;WINDOW]).unwrap();
    assert_eq!(a.write(6,&[7]),Err(Error::Full));
    a.cancel();
    assert_eq!(a.unsent_or_unacknowledged(),0);
    assert_eq!(a.emit(7,0,&mut[0;1514]),Err(Error::Cancelled));
    assert_eq!(b.read(1,&mut[]),Err(Error::Timing));
    assert_eq!(b.write(6,&[0]),Err(Error::Timing));
    assert!(Connection::client(A,A,0,0,15).is_err());
    let (mut a,mut b)=start();
    assert_eq!(b.emit(1_000_000,0,&mut[0;1514]),Err(Error::Timeout));
    for tick in [0,100,300,700,1500,3100]{send(&mut a,tick);}
    assert_eq!(a.emit(6300,0,&mut[0;1514]),Err(Error::Timeout));
    assert_eq!(a.counters.retries,5);
}
#[test]
fn full_receive_window_reopens_after_lost_update(){
    let (mut a,mut b)=opened();
    a.write(4,&[7;WINDOW]).unwrap();
    for tick in 5..5+WINDOW/MSS{
        deliver(&mut b,&send(&mut a,tick as u64),tick as u64);
        deliver(&mut a,&send(&mut b,tick as u64),tick as u64);
    }
    assert_eq!(a.tx.window,0);
    a.write(14,b"more").unwrap();
    assert!(a.emit(15,0,&mut[0;1514]).unwrap().is_none());
    assert_eq!(b.read(16,&mut[0;2048]),Ok(2048));
    let _lost=send(&mut b,16);
    deliver(&mut b,&send(&mut a,115),115);
    deliver(&mut a,&send(&mut b,116),116);
    deliver(&mut b,&send(&mut a,117),118);
    assert_eq!(b.buffered(),WINDOW-2048+4);
}
#[test]
fn buffered_out_of_order_conflicts_abort(){
    let (mut a,mut b)=opened();
    a.write(4,&[7;WINDOW]).unwrap();
    let _first=send(&mut a,4);
    let next=send(&mut a,4);
    deliver(&mut b,&next,4);
    assert_eq!(b.receive(5,Segment{payload:b"conflict",..packet(&next)}),Err(Error::Protocol));
    assert_eq!(b.buffered(),0);
}
#[test]
fn malformed_options_and_bad_checksums(){
    let (mut a,_)=start();
    let mut syn=send(&mut a,1);
    for i in 34..58{
        syn[i]^=1;
        assert!(Datagram::parse(&syn).is_err());
        syn[i]^=1;
    }
    for option in [[2,0,0,0],[1,1,2,4],[2,4,0,0],[0,2,0,0],[1,1,1,9]]{
        let mut out=[0;1514];
        let n=wire::ipv4(&mut out,A.host,B.host,2,wire::TCP,24,|b|{
            b[..20].copy_from_slice(&syn[34..54]);
            put(b,16,0);
            b[20..].copy_from_slice(&option);
        }).unwrap();
        assert!(Segment::parse(Datagram::parse(&out[..n]).unwrap()).is_err());
    }
}

#[test]
fn lossy_bidirectional_transfer_across_many_ring_wraps(){
    let (a,b)=start();
    let mut peers=[a,b];
    let mut seq=0x5a19377cu32;
    let mut random=||{seq^=seq<<13;seq^=seq>>17;seq^=seq<<5;seq};
    let mut expected=[Vec::new(),Vec::new()];
    let mut received=[Vec::new(),Vec::new()];
    let mut faults=[0;2];
    let mut network:Vec<(u64,usize,Vec<u8>)>=Vec::new();
    const TOTAL:usize=512*1024;
    for now in 0..250000{
        let mut i=0;
        while i<network.len(){
            if network[i].0>now{i+=1;continue;}
            let (_,to,msg)=network.swap_remove(i);
            deliver(&mut peers[to],&msg,now);
        }
        for (src,peer) in peers.iter_mut().enumerate(){
            let dest=1-src;
            if peer.connected()&&!peer.tx.closing{
                let remaining=TOTAL-expected[dest].len();
                if remaining==0{peer.close_write(now).unwrap();}
                else{
                    let n=(1+random()as usize%2048).min(remaining);
                    let block:Vec<_>=(0..n).map(|k|((expected[dest].len()+k+src*11)%251)as u8).collect();
                    match peer.write(now,&block){
                        Ok(())=>expected[dest].extend_from_slice(&block),
                        Err(Error::Full)=>(),
                        v=>panic!("send on {src} at {now}: {v:?}"),
                    }
                }
            }
            if peer.buffered()!=0&&random()%4!=0{
                let mut buf=[0;2000];
                let end=1+random()as usize%buf.len();
                let n=peer.read(now,&mut buf[..end]).unwrap();
                received[src].extend_from_slice(&buf[..n]);
            }
            for _ in 0..4{
                let mut f=[0;1514];
                let Some(n)=peer.emit(now,now as u16,&mut f).unwrap() else{break;};
                if random()%49==0{faults[0]+=1;continue;}
                let due=now+1+u64::from(random()%7);
                network.push((due,dest,f[..n].to_vec()));
                if random()%19==0{
                    network.push((due+4,dest,f[..n].to_vec()));
                    faults[1]+=1;
                }
            }
        }
        if peers.iter().all(|c|c.eof()&&matches!(c.phase(),Phase::TimeWait|Phase::Closed)){break;}
    }
    assert!(faults[0]>8&&faults[1]>20);
    assert!(peers.iter().any(|c|c.counters.out_of_order>100&&c.counters.retries>0));
    for (i,p) in peers.iter().enumerate(){
        assert_eq!(received[i].len(),TOTAL,"{i} {:?} {:?}",p.phase(),p.counters());
        assert!(p.eof()&&received[i]==expected[i]);
        assert_eq!(p.counters.acknowledged as usize,TOTAL);
    }
}
