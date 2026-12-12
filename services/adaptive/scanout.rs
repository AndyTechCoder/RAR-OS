//! Fractional scaling for adaptive scanout. Pixel centers are sampled with
//! edge extension. The presenter sees only bounded physical pixel offsets.
#![forbid(unsafe_code)]
use super::{display::Display,paint::mix,ui::Rect};

#[derive(Default,Clone,Copy)]
struct Sample{left:usize,right:usize,weight:u32}
fn sample(i:usize,scale:usize,count:usize)->Sample{
    // Clamp a negative center on the first row or column to the edge.
    let phase=((2*i+1)*100).saturating_sub(scale);
    let whole=phase/(2*scale);
    let weight=(phase%(2*scale))*128/scale;
    Sample{left:whole.min(count-1),right:(whole+1).min(count-1),weight:weight as u32}
}

pub fn scaled(display:Display,pixels:&[u32],dirty:Rect,mut put:impl FnMut(usize,u32))->bool{
    if !matches!(display.scale,110|125)||display.width>640||display.height>480{return false;}
    let stride=usize::from(display.width);
    let rows=usize::from(display.height);
    let scale=usize::from(display.scale);
    let (w,h)=(stride*100/scale,rows*100/scale);
    if w==0||h==0||pixels.len()<w*h{return false;}
    let r=dirty.clip(Rect::new(0,0,w as i32,h as i32));
    if r.empty(){return true;}
    // Include a neighbor on each side so bilinear taps that straddle the
    // damage border and the clamped last pixel are both recomputed.
    let from=|i:i32|(i as usize).saturating_sub(1)*scale/100;
    let to=|i:i32,end:usize,n:usize|if i as usize==n{end}else{
        ((i as usize+1)*scale).div_ceil(100).min(end)
    };
    let x0=from(r.x);
    let x1=to(r.right(),stride,w);
    let mut taps=[Sample::default();640];
    for (x,tap) in taps.iter_mut().enumerate().take(x1).skip(x0){*tap=sample(x,scale,w);}
    for y in from(r.y)..to(r.bottom(),rows,h){
        let t=sample(y,scale,h);
        let (a,b)=(t.left*w,t.right*w);
        for (x,s) in taps.iter().enumerate().take(x1).skip(x0){
            let first=pixels[a+s.left];
            let both=pixels[a+s.right];
            let third=pixels[b+s.left];
            let last=pixels[b+s.right];
            let value=if first==both&&first==third&&first==last{first}else{
                mix(mix(first,both,s.weight),mix(third,last,s.weight),t.weight)
            };
            put(y*stride+x,value);
        }
    }
    true
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn bounded_fractional_damage_matches_full_recomposition(){
        for width in [320u16,640]{
            for scale in [110u16,125]{
                let d=Display{id:1,width,height:480,scale};
                let (w,h)=(usize::from(width)*100/usize::from(scale),48000/usize::from(scale));
                let mut src=vec![0x132634;w*h];
                let mut front=vec![0;usize::from(width)*480];
                let mut reference=front.clone();
                let full=Rect::new(0,0,w as i32,h as i32);
                assert!(scaled(d,&src,full,|i,p|front[i]=p));
                assert!(front.iter().all(|&p|p==src[0]));
                for idx in [0,w-2,w-1,w*h/2+3,w*h-2,w*h-1,w*(h-1)]{
                    src[idx]=0xfedcba;
                    let pixel=Rect::new((idx%w)as i32,(idx/w)as i32,1,1);
                    let mut writes=0;
                    assert!(scaled(d,&src,pixel,|i,p|{front[i]=p;writes+=1;}));
                    assert!((1..=36).contains(&writes));
                    assert!(scaled(d,&src,full,|i,p|reference[i]=p));
                    assert!(front==reference);
                }
                assert!(!scaled(d,&src[..w*h-1],full,|_,_|panic!()));
                assert!(scaled(d,&src,Rect::new(i32::MIN,3,-4,-1),|_,_|panic!()));
            }
        }
    }
}
