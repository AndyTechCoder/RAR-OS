//! Density mapping for adaptive scanout. All owners share one transform.
//! The optional bitmap reference below samples centers with edge extension.
#![forbid(unsafe_code)]
use super::{display::Display,paint::mix,ui::Rect};

/// Half-open cell boundaries. Every device pixel belongs to exactly one
/// logical cell. The final partial cell extends the preceding edge.
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct Grid{
    pub(super) scale:i32,
    pub(super) logical:Rect,
    pub(super) device:Rect,
}
impl Grid{
    pub(super) fn unit(w:u16,h:u16)->Self{
        let screen=Rect::new(0,0,w.into(),h.into());
        Self{scale:100,logical:screen,device:screen}
    }
    pub fn new(d:Display)->Option<Self>{
        if !matches!(d.scale,100|110|125) || d.width>640 || d.height>480{return None;}
        let scale=i32::from(d.scale);
        let device=Rect::new(0,0,d.width.into(),d.height.into());
        let logical=Rect::new(0,0,device.w*100/scale,device.h*100/scale);
        if logical.empty(){return None;}
        Some(Self{logical,device,scale})
    }
    /// Used for shapes that extend outside the current clip. Use signed
    /// ceiling so a negative origin does not shift an edge by a pixel.
    #[inline]
    pub(super) fn edge(self,v:i32)->i32{
        if self.scale==100{return v;}
        let q=i64::from(v)*i64::from(self.scale);
        ((q+99).div_euclid(100)).clamp(i32::MIN.into(),i32::MAX.into())as i32
    }
    #[inline]
    pub(super) fn shape(self,r:Rect)->Rect{
        if self.scale==100{return r;}
        if r.empty(){return Rect::default();}
        let x=self.edge(r.x);
        let y=self.edge(r.y);
        let right=if r.right()==self.logical.w{self.device.w}else{self.edge(r.right())};
        let bottom=if r.bottom()==self.logical.h{self.device.h}else{self.edge(r.bottom())};
        Rect::new(x,y,right.saturating_sub(x),bottom.saturating_sub(y))
    }
    pub fn map(self,r:Rect)->Rect{
        let r=self.logical.clip(r);
        if r.empty(){Rect::default()}else{self.shape(r)}
    }
}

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
    fn every_device_position_belongs_to_the_cell_that_receives_its_input(){
        use super::super::display::{Contact,POINTER,Phase,Point,Seat};
        for scale in [100,110,125]{
            for (width,height) in [(320,480),(640,480),(319,479),(633,471),(300,300)]{
                let d=Display{id:7,width,height,scale};
                let mut seat=Seat::new(d,POINTER).unwrap();
                let g=Grid::new(d).unwrap();
                assert_eq!(g.map(g.logical),g.device);
                for horizontal in [true,false]{
                    let logical=if horizontal{g.logical.w}else{g.logical.h};
                    let device=if horizontal{g.device.w}else{g.device.h};
                    let mut edge=0;
                    for i in 0..logical{
                        let cell=if horizontal{Rect::new(i,0,1,g.logical.h)}
                            else{Rect::new(0,i,g.logical.w,1)};
                        let r=g.map(cell);
                        assert!(!r.empty());
                        assert_eq!(edge,if horizontal{r.x}else{r.y});
                        let end=if horizontal{r.right()}else{r.bottom()};
                        for value in edge..end{
                            let position=if horizontal{Point{x:value as u16,y:height-1}}
                                else{Point{x:width-1,y:value as u16}};
                            let p=seat.contact(Contact{display:7,device:POINTER,epoch:1,position,
                                slot:0,phase:Phase::Move}).unwrap().unwrap();
                            assert!(cell.contains(i32::from(p.x),i32::from(p.y)));
                        }
                        edge=end;
                    }
                    assert_eq!(edge,device);
                }
            }
        }
    }
    #[test]
    fn reject_impossible_grids_and_clip_before_converting(){
        let good=Display{id:1,width:640,height:480,scale:125};
        for (width,height,scale) in [(0,1,100),(32768,1,100),(1,1,125),(641,420,110),
            (640,481,125),(320,480,111),(320,480,0),(1,u16::MAX,u16::MAX)]{
            assert!(Grid::new(Display{width,height,scale,..good}).is_none());
        }
        for scale in [100,110,125]{
            let g=Grid::new(Display{scale,..good}).unwrap();
            for v in [i32::MIN,-65535,-35,-2,-1,0,1,257,i32::MAX]{
                let q=i64::from(v)*i64::from(scale);
                let want=(-( -q ).div_euclid(100)).clamp(i32::MIN.into(),i32::MAX.into());
                assert_eq!(i64::from(g.edge(v)),want);
                let area=g.map(Rect::new(v,v,i32::MAX,i32::MAX));
                assert_eq!(area,g.device.clip(area));
            }
            assert!(g.map(Rect::new(i32::MIN,3,i32::MAX,2)).empty());
            assert_eq!(g.map(Rect::new(-500,-500,i32::MAX,i32::MAX)),g.device);
        }
    }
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
