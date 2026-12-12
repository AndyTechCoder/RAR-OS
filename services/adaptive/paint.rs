//! Small ordered software compositor. All drawing is clipped to the logical
//! damage region. Only the board-specific presenter addresses a framebuffer.
#![forbid(unsafe_code)]
use super::{display::Display,scanout::Grid,editor::{cluster_len,extending}, font::{Cache,Face,EDGE,ORIGIN},ui::{Ink,Rect}};

#[inline]
pub fn mix(a:Ink,b:Ink,amount:u32)->Ink{
    let t=amount.min(255);
    if t==0{return a;}
    if t==255{return b;}
    let s=256-t;
    ((((a&0xff00ff)*s+(b&0xff00ff)*t)>>8)&0xff00ff)
        | ((((a&0xff00)*s+(b&0xff00)*t)>>8)&0xff00)
}

pub struct Canvas<'a>{
    pixels:&'a mut[u32], stride:usize, cache:&'a mut Cache, clip:Rect, grid:Grid,
}
impl<'a> Canvas<'a>{
    pub fn new(pixels:&'a mut[u32],width:u16,height:u16,cache:&'a mut Cache)->Option<Self>{
        if width==0||height==0||pixels.len()<usize::from(width)*usize::from(height){return None;}
        let grid=Grid::unit(width,height);
        Some(Self{pixels,stride:width.into(),cache,clip:grid.logical,grid})
    }
    pub fn physical(pixels:&'a mut[u32],d:Display,cache:&'a mut Cache)->Option<Self>{
        let grid=Grid::new(d)?;
        if pixels.len()<usize::from(d.width)*usize::from(d.height){return None;}
        Some(Self{pixels,stride:d.width.into(),cache,clip:grid.logical,grid})
    }
    pub fn limit(&self)->Rect{self.clip}
    pub fn clip(&mut self,region:Rect,draw:impl FnOnce(&mut Self)){
        let old=self.clip;
        self.clip=old.clip(region);
        if !self.clip.empty(){draw(self);}
        self.clip=old;
    }
    /// Draw behind a solid foreground. The four bands are disjoint, so
    /// even partially transparent layers are evaluated at most once per pixel.
    pub fn outside(&mut self,covered:Rect,mut draw:impl FnMut(&mut Self)){
        let all=self.clip;
        let hole=all.clip(covered);
        if hole.empty(){
            if !all.empty(){draw(self);}
            return;
        }
        for band in [
            Rect::new(all.x,all.y,all.w,hole.y-all.y),
            Rect::new(all.x,hole.y,hole.x-all.x,hole.h),
            Rect::new(hole.right(),hole.y,all.right()-hole.right(),hole.h),
            Rect::new(all.x,hole.bottom(),all.w,all.bottom()-hole.bottom()),
        ]{
            if !band.empty(){self.clip=band;draw(self);}
        }
        self.clip=all;
    }
    /// Draw all layers that might show through a rounded panel. Match the
    /// physical antialias band in rounded(), including fractional origins.
    pub fn behind_round(&mut self,panel:Rect,radius:i32,draw:impl FnMut(&mut Self)){
        let band=self.band(radius);
        self.outside(panel.inset(0,band),draw);
    }
    fn band(&self,radius:i32)->i32{
        radius.max(0).saturating_add(i32::from(radius>0&&self.grid.scale!=100))
    }
    pub fn pixel(&mut self,x:i32,y:i32,ink:Ink,alpha:u32){
        if !self.clip.contains(x,y){return;}
        if self.grid.scale==100{
            let p=&mut self.pixels[y as usize*self.stride+x as usize];
            *p=mix(*p,ink,alpha);
        }else{
            let r=self.grid.shape(Rect::new(x,y,1,1));
            for row in r.y..r.bottom(){
                let start=row as usize*self.stride;
                for col in r.x..r.right(){
                    let p=&mut self.pixels[start+col as usize];
                    *p=mix(*p,ink,alpha);
                }
            }
        }
    }
    pub fn fill(&mut self,r:Rect,color:Ink){
        let area=self.grid.shape(r.clip(self.clip));
        if area.empty(){return;}
        for y in area.y..area.bottom(){
            let at=y as usize*self.stride+area.x as usize;
            self.pixels[at..at+area.w as usize].fill(color);
        }
    }
    pub fn rounded(&mut self,r:Rect,radius:i32,ink:Ink){
        if radius<=0{self.fill(r,ink);return;}
        if r.w>65535||r.h>65535||r.clip(self.clip).empty(){return;}
        let cap=radius.min(r.w.min(r.h)/2).min(8191);
        // A fractional origin can put the last antialiased sample one
        // logical row beyond the cap. Include it once even for tiny discs.
        let band=self.band(cap);
        if 2*band>=r.h{
            self.shade(r,cap,255,|_,_|ink);
            return;
        }
        self.fill(r.inset(0,band),ink);
        for y in [r.y,r.bottom()-band] {
            self.clip(Rect::new(r.x,y,r.w,band),|c|c.shade(r,cap,255,|_,_|ink));
        }
    }
    pub fn shade(&mut self,r:Rect,radius:i32,opacity:u32,mut f:impl FnMut(i32,i32)->Ink){
        let area=r.clip(self.clip);
        if area.empty() || r.w>65535 || r.h>65535{return;}
        let radius=radius.clamp(0,r.w.min(r.h)/2).min(8191);
        if self.grid.scale!=100{
            self.dense_shade(r,area,radius,opacity,&mut f);
            return;
        }
        if radius==0 && opacity>=255 {
            for y in area.y..area.bottom(){
                let at=y as usize*self.stride+area.x as usize;
                for (i,p) in self.pixels[at..at+area.w as usize].iter_mut().enumerate(){
                    *p=f(area.x-r.x+i as i32,y-r.y);
                }
            }
            return;
        }
        for y in area.y..area.bottom(){
            let v=y-r.y;
            let dy=2*(radius-v.min(r.h-v-1))-1;
            let start=y as usize*self.stride;
            for x in area.x..area.right(){
                let u=x-r.x;
                let dx=2*(radius-u.min(r.w-u-1))-1;
                let mut a=opacity;
                if dx>0 && dy>0 {
                    let dist=dx*dx+dy*dy;
                    if dist>(2*radius+1).pow(2){continue;}
                    // Linear coverage of a single pixel at the circular edge.
                    let delta=(2*radius+1).pow(2)-dist;
                    let coverage=delta.min(8*radius)*255/(8*radius);
                    a=a.min(255)*coverage as u32/255;
                }
                let p=&mut self.pixels[start+x as usize];
                *p=mix(*p,f(u,v),a);
            }
        }
    }
    // Compute curve coverage on the physical grid. Palette and artwork
    // functions still receive the exact logical coordinate owning each pixel.
    fn dense_shade(&mut self,r:Rect,area:Rect,radius:i32,opacity:u32,f:&mut impl FnMut(i32,i32)->Ink){
        let grid=self.grid;
        let physical=grid.shape(r);
        let area=grid.shape(area);
        let radius=grid.edge(radius).min(physical.w.min(physical.h)/2);
        let outer=(2*radius+1).pow(2);
        for y in area.y..area.bottom(){
            let row=y as usize*self.stride;
            let v=y-physical.y;
            let dy=2*(radius-v.min(physical.h-v-1))-1;
            let src_y=(y*100/grid.scale).min(grid.logical.h-1)-r.y;
            for x in area.x..area.right(){
                let mut a=opacity;
                if dy>0 {
                    let u=x-physical.x;
                    let dx=2*(radius-u.min(physical.w-u-1))-1;
                    if dx>0{
                        let dist=dx*dx+dy*dy;
                        if dist>=outer{continue;}
                        let coverage=(outer-dist).min(8*radius)*255/(8*radius);
                        a=a.min(255)*coverage as u32/255;
                    }
                }
                let src_x=(x*100/grid.scale).min(grid.logical.w-1)-r.x;
                let ink=f(src_x,src_y);
                let p=&mut self.pixels[row+x as usize];
                *p=if a>=255{ink}else{mix(*p,ink,a)};
            }
        }
    }
    pub fn disc(&mut self,x:i32,y:i32,r:i32,ink:Ink){
        if !(1..=8191).contains(&r){return;}
        self.rounded(Rect::new(x.saturating_sub(r),y.saturating_sub(r),2*r,2*r),r,ink);
    }
    pub fn line(&mut self,a:(i32,i32),b:(i32,i32),weight:i32,ink:Ink){
        let ((x,y),(xx,yy))=(a,b);
        if [x,y,xx,yy].iter().any(|v|!(-32768..=32767).contains(v))||!(1..=64).contains(&weight){return;}
        let area=Rect::new(x.min(xx)-weight,y.min(yy)-weight,(x-xx).abs()+weight*2+1,(y-yy).abs()+weight*2+1).clip(self.clip);
        if area.empty(){return;}
        let area=self.grid.shape(area);
        let (x,y,xx,yy)=(self.grid.edge(x),self.grid.edge(y),self.grid.edge(xx),self.grid.edge(yy));
        let dx=i64::from(xx-x);
        let dy=i64::from(yy-y);
        let sq=dx*dx+dy*dy;
        let reach=i64::from((weight*self.grid.scale*8+50)/100+8);
        for row in area.y..area.bottom(){
            for col in area.x..area.right(){
                let px=i64::from(col-x);
                let py=i64::from(row-y);
                let dot=px*dx+py*dy;
                let dist=if dot<=0 {(px*px+py*py)*256}
                else if dot>=sq{((px-dx)*(px-dx)+(py-dy)*(py-dy))*256}
                else {
                    let cross=i128::from(px*dy-py*dx);
                    (cross*cross*256/i128::from(sq))as i64
                };
                if dist<reach*reach{
                    let p=&mut self.pixels[row as usize*self.stride+col as usize];
                    *p=mix(*p,ink,((reach-dist.isqrt())*16)as u32);
                }
            }
        }
    }
    pub fn path(&mut self,origin:(i32,i32),points:&[(i32,i32)],weight:i32,ink:Ink){
        let tr=|(x,y):(i32,i32)|(origin.0.saturating_add(x),origin.1.saturating_add(y));
        for pair in points.windows(2){self.line(tr(pair[0]),tr(pair[1]),weight,ink);}
    }
    pub fn text(&mut self,x:i32,y:i32,text:&str,face:Face,ink:Ink)->i32{
        if y.saturating_add(EDGE as i32)<self.clip.y || y.saturating_sub(ORIGIN)>=self.clip.bottom(){return x;}
        let mut tail=text;
        let mut start=x;
        let glyph_face=face.at_density(self.grid.scale);
        let clip=self.grid.shape(self.clip);
        let top=self.grid.edge(y).saturating_sub(ORIGIN);
        while let Some(c)=tail.chars().next(){
            if start.saturating_sub(ORIGIN)>=self.clip.right() || c=='\n'{break;}
            let n=cluster_len(tail);
            let mark=tail[..n].chars().nth(1).filter(|c|extending(*c)).unwrap_or(' ');
            if !c.is_whitespace() && start.saturating_add(EDGE as i32)>=self.clip.x{
                let glyph=self.cache.glyph(glyph_face,c,mark);
                let left=self.grid.edge(start).saturating_sub(ORIGIN);
                let area=Rect::new(left,top,glyph.width as i32,glyph.height as i32).clip(clip);
                for yy in area.y..area.bottom(){
                    let row=(yy-top)as usize*glyph.stride;
                    let dest=yy as usize*self.stride;
                    for xx in area.x..area.right(){
                        let alpha=glyph.mask[row+(xx-left)as usize];
                        if alpha!=0{
                            let p=&mut self.pixels[dest+xx as usize];
                            *p=mix(*p,ink,u32::from(alpha));
                        }
                    }
                }
            }
            start=start.saturating_add(face.advance(c));
            tail=&tail[n..];
        }
        start
    }
    pub fn label(&mut self,r:Rect,text:&str,face:Face,ink:Ink,center:bool){
        let mut remaining=text;
        let mut used=0;
        while let Some(c)=remaining.chars().next(){
            if c=='\n'||used+face.advance(c)>r.w {break;}
            used+=face.advance(c);
            remaining=&remaining[cluster_len(remaining)..];
        }
        let truncated=!remaining.is_empty();
        let dots=if truncated{face.advance('…')}else{0};
        let prefix=if truncated{
            &text[..face.hit(text,(r.w-dots-face.height()/2).max(0))]
        }else{text};
        let w=if truncated{face.measure(prefix)+dots}else{used};
        let x=if center{r.x.saturating_add((r.w-w)/2)}else{r.x};
        let y=r.y.saturating_add((r.h-face.height())/2);
        self.clip(r,|c|{
            let end=c.text(x,y,prefix,face,ink);
            if truncated{c.text(end,y,"…",face,ink);}
        });
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn clips_nested_irregular_damage_and_backing_tail(){
        let mut frame=[0;200];
        let mut cache=Cache::new();
        let mut c=Canvas::new(&mut frame,12,12,&mut cache).unwrap();
        c.clip(Rect::new(3,3,6,6),|c|{
            c.rounded(Rect::new(-8,-8,40,40),4,0x765432);
            c.text(-10,-4,"Test",Face::strong(14),0xffffff);
            c.line((-8,-2),(24,17),2,0xffff);
        });
        for (i,p) in frame.into_iter().enumerate(){
            assert_eq!(p!=0,(3..9).contains(&(i/12))&&(3..9).contains(&(i%12)));
        }
        assert!(Canvas::new(&mut frame,500,500,&mut cache).is_none());
    }
    #[test]
    fn endpoints_and_alpha_are_per_channel(){
        assert_eq!(mix(0xffffff,0x101010,128),0x878787);
        assert_eq!(mix(0xff00ff,0xffff00,0),0xff00ff);
        assert_eq!(mix(0xff00ff,0xffff00,300),0xffff00);
    }
    #[test]
    fn covered_bands_are_disjoint_clipped_and_restore_the_previous_clip(){
        let mut cache=Cache::new();
        let screen=Rect::new(0,0,25,21);
        for damage in [screen,Rect::new(1,1,8,12),Rect::new(9,-3,17,18)]{
            for hole in [screen,Rect::default(),Rect::new(4,5,9,13),Rect::new(-7,8,15,55),
                         Rect::new(22,17,12,12),Rect::new(88,9,1,1)]{
                let mut value=[0;25*21];
                let mut c=Canvas::new(&mut value,25,21,&mut cache).unwrap();
                c.clip(damage,|c|{
                    c.outside(hole,|c|c.shade(screen,0,128,|_,_|0x808080));
                    assert_eq!(c.limit(),screen.clip(damage));
                });
                for y in 0..21 {
                    for x in 0..25 {
                        let drawn=damage.contains(x,y)&&!hole.contains(x,y);
                        assert_eq!(value[(y*25+x) as usize],if drawn{0x404040}else{0});
                    }
                }
            }
        }
    }
    #[test]
    fn rounded_panels_never_blend_with_stale_pixels(){
        let mut cache=Cache::new();
        for scale in [100,110,125]{
            let d=Display{id:1,width:53,height:49,scale};
            for y in -4..11{
                for radius in [0,1,3,8,13,24]{
                    let r=Rect::new(3,y,31,33);
                    let mut a=[0x123456;53*49];
                    let mut b=[0xfdf2e1;53*49];
                    let mut c=Canvas::physical(&mut a,d,&mut cache).unwrap();
                    c.behind_round(r,radius,|c|c.fill(c.limit(),0xfdf2e1));
                    c.rounded(r,radius,0x234567);
                    let mut c=Canvas::physical(&mut b,d,&mut cache).unwrap();
                    c.shade(r,radius,255,|_,_|0x234567);
                    assert!(a==b,"{scale} {r:?} {radius}");
                }
            }
        }
    }
    #[test]
    fn solid_spans_match_general_edge_coverage_including_partial_damage(){
        let mut cache=Cache::new();
        for r in [Rect::new(-2,3,24,23),Rect::new(2,1,30,17),Rect::new(1,1,1,3),
                  Rect::new(4,2,3,1),Rect::new(13,-15,9,33),Rect::new(-8000,-8000,17000,17000)]{
            for radius in [0,1,2,4,9,12,25,8192]{
                for damage in [Rect::new(0,0,32,32),Rect::new(3,2,16,25),Rect::new(12,0,10,8)]{
                    for scale in [100,110,125]{
                        let d=Display{id:1,width:32,height:32,scale};
                        let mut a=[0xabcdef;32*32];
                        let mut b=a;
                        let mut c=Canvas::physical(&mut a,d,&mut cache).unwrap();
                        c.clip(damage,|c|c.rounded(r,radius,0x234567));
                        let mut c=Canvas::physical(&mut b,d,&mut cache).unwrap();
                        c.clip(damage,|c|c.shade(r,radius,255,|_,_|0x234567));
                        assert!(a==b,"{scale} {r:?} {damage:?} {radius}");
                    }
                }
            }
        }
    }
}
