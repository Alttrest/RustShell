use super::*;

#[derive(Clone,Copy,PartialEq,Eq,Debug)]
pub enum Effect{None,Snow,Leaves,Rain}
#[derive(serde::Serialize,serde::Deserialize)]
pub struct Effects{
    pub mode:u8,
    #[serde(default="default_speed")] pub speed:u8,
    #[serde(default="default_density")] pub density:u8,
    #[serde(skip)] motion_offset:f32,
    #[serde(skip,default="Instant::now")] start:Instant,
}
fn default_speed()->u8{40}
fn default_density()->u8{25}
impl Default for Effects{
    fn default()->Self{Self{mode:1,speed:default_speed(),density:default_density(),motion_offset:0.0,start:Instant::now()}}
}
impl Effects{
    fn path()->PathBuf{platform::local().join("RustShell/desktop-effects.json")}
    pub fn load()->Self{std::fs::read(Self::path()).ok().and_then(|v|serde_json::from_slice(&v).ok()).unwrap_or_default()}
    pub fn set(&mut self,mode:u8){
        self.mode=mode.min(4);self.start=Instant::now();self.motion_offset=0.0;
        let path=Self::path();if let Some(p)=path.parent(){let _=std::fs::create_dir_all(p);}
        if let Ok(v)=serde_json::to_vec(self){let _=std::fs::write(path,v);}
    }
    fn speed_factor(&self)->f32{0.15+self.speed as f32*0.01}
    pub fn adjust(&mut self,speed:Option<u8>,density:Option<u8>){
        let elapsed=self.start.elapsed().as_secs_f32();
        let phase=elapsed*self.speed_factor()+self.motion_offset;
        if let Some(v)=speed{self.speed=v.min(100);}
        self.motion_offset=phase-elapsed*self.speed_factor();
        if let Some(v)=density{self.density=v.min(100);}
    }
    pub fn save(&self){
        let path=Self::path();if let Some(p)=path.parent(){let _=std::fs::create_dir_all(p);}
        if let Ok(v)=serde_json::to_vec(self){let _=std::fs::write(path,v);}
    }
    pub fn current(&self,weather:&weather::Weather)->Effect{
        match self.mode{
            0=>Effect::None,2=>Effect::Snow,3=>Effect::Leaves,4=>Effect::Rain,
            _=>weather.code().map(from_weather).unwrap_or(Effect::None),
        }
    }
    pub fn draw_falling(&self,c:&mut Surface,weather:&weather::Weather,w:i32,h:i32){
        let effect=self.current(weather);
        if effect==Effect::None||w<40||h<40{return}
        let t=self.start.elapsed().as_secs_f32()*self.speed_factor()+self.motion_offset;
        for i in 0..(90*self.density as u32/100){
            let seed=i.wrapping_mul(2654435761).wrapping_add(19);
            let depth=(i%3) as f32;
            let sx=(seed%10007) as f32/10007.0*w as f32;
            let sy=(seed.rotate_left(13)%10009) as f32/10009.0*h as f32;
            let speed=match effect{Effect::Rain=>150.0+depth*65.0,Effect::Snow=>12.0+depth*9.0,_=>20.0+depth*12.0};
            let drift=match effect{Effect::Rain=>t*18.0,Effect::Leaves=>t*15.0+(t*1.4+i as f32).sin()*18.0,_=>t*5.0+(t*0.7+i as f32).sin()*9.0};
            let x=(sx+drift).rem_euclid(w as f32) as i32;
            let y=(sy+t*speed).rem_euclid(h as f32) as i32;
            match effect{
                Effect::Snow=>{let size=2+depth as i32;c.round(r(x,y,size,size),size/2,if depth>0.0{0xe7f3ff}else{0xa5bdd8});},
                Effect::Leaves=>{let color=[0xdf963d,0xb9572d,0xd4b343][i as usize%3];
                    let width=5+((t*2.0+i as f32).sin().abs()*4.0) as i32;
                    c.round(r(x,y,width,5),3,color);c.fill(r(x+width-2,y+4,2,3),0x9b622e);},
                Effect::Rain=>{c.fill(r(x,y,2,9+depth as i32*2),0x8abce1);},
                Effect::None=>(),
            }
        }
    }
    pub fn deposit(&self,c:&mut Surface,weather:&weather::Weather,b:R,size:i32,index:usize){
        let effect=self.current(weather);
        let elapsed=self.start.elapsed().as_secs_f32();
        let amount=(1+(elapsed/12.0) as i32).min(6);
        if amount==0{return}
        let x=b.x+(b.w-size)/2;let y=b.y+9;
        match effect{
            Effect::Snow=>{
                c.round(r(x+2,y-amount/2,size-4,amount+2),4,0xe0edfa);
                c.round(r(x+size/5,y-amount/2-1,size/2,amount+2),4,0xf5f9ff);
            },
            Effect::Leaves=>{
                for j in 0..amount.min(4){
                    let dx=((index*17+j as usize*11)%((size-5).max(1) as usize)) as i32;
                    c.round(r(x+dx,y-2+(j%2),7,4),2,[0xd98a36,0xb85c2c,0xd2a845][j as usize%3]);
                }
            },_=>()
        }
    }
}
fn from_weather(code:u32)->Effect{
    match code{
        179|182|185|227|230|281|284|311|314|320|323|326|329|332|335|338|350|362|365|368|371|374|377=>Effect::Snow,
        176|263|266|293|296|299|302|305|308|353|356|359|200|386|389|392|395=>Effect::Rain,
        113|116|119|122=>Effect::Leaves,
        _=>Effect::None,
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn weather_mapping(){assert_eq!(from_weather(338),Effect::Snow);assert_eq!(from_weather(308),Effect::Rain);assert_eq!(from_weather(113),Effect::Leaves);assert_eq!(from_weather(248),Effect::None);}
}
