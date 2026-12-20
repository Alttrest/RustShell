use windows::Media::Control::GlobalSystemMediaTransportControlsSessionManager as Manager;
use std::sync::{OnceLock,Mutex,atomic::{AtomicBool,Ordering}};
#[derive(Clone,Default)]
pub struct Track{pub title:String,pub playing:bool,pub cover:Option<super::Pixels>}
static CACHE:OnceLock<Mutex<Track>>=OnceLock::new();
static BUSY:AtomicBool=AtomicBool::new(false);
static ART:OnceLock<Mutex<(String,std::time::Instant)>>=OnceLock::new();
pub fn read()->Track{
    let cache=CACHE.get_or_init(||Mutex::new(Track::default()));
    if !BUSY.swap(true,Ordering::AcqRel){std::thread::spawn(||{
        let _com=super::Com::init();
        let track=query();
        if let Some(cache)=CACHE.get(){
            let mut old=cache.lock().unwrap();
            if old.title==track.title {let cover=old.cover.take();*old=track;old.cover=cover;}
            else {*old=track;}
            let title=old.title.clone();
            let needs=old.cover.is_none()&&!title.is_empty();
            drop(old);
            if needs{
                let mut art=ART.get_or_init(||Mutex::new((String::new(),std::time::Instant::now()))).lock().unwrap();
                if art.0!=title||art.1.elapsed()>std::time::Duration::from_secs(15){
                    *art=(title.clone(),std::time::Instant::now());
                    std::thread::spawn(move||{
                        let _com=super::Com::init();
                        if let Some((actual,cover))=artwork(){
                            if actual==title{if let Some(cache)=CACHE.get(){let mut track=cache.lock().unwrap();if track.title==title{track.cover=Some(cover);}}}
                        }
                    });
                }
            }
        }
        BUSY.store(false,Ordering::Release);
    });}
    cache.lock().unwrap().clone()
}
fn properties()->Option<(windows::Media::Control::GlobalSystemMediaTransportControlsSession,windows::Media::Control::GlobalSystemMediaTransportControlsSessionMediaProperties,String)>{
    let manager=Manager::RequestAsync().ok()?.get().ok()?;
    let session=manager.GetCurrentSession().ok()?;
    let props=session.TryGetMediaPropertiesAsync().ok()?.get().ok()?;
    let title=props.Title().map(|s|s.to_string()).unwrap_or_default();
    let artist=props.Artist().map(|s|s.to_string()).unwrap_or_default();
    let full=if artist.is_empty(){title}else{format!("{artist} · {title}")};
    Some((session,props,full))
}
fn query()->Track{
    let Some((session,_,title))=properties()else{return Track::default()};
    let playing=session.GetPlaybackInfo().and_then(|v|v.PlaybackStatus()).map(|s|s.0==4).unwrap_or(false);
    Track{title,playing,cover:None}
}
fn artwork()->Option<(String,super::Pixels)>{
    use windows::Storage::Streams::DataReader;
    let (_,props,title)=properties()?;
    let stream=props.Thumbnail().ok()?.OpenReadAsync().ok()?.get().ok()?;
    let size=stream.Size().ok()?.min(4*1024*1024) as u32;if size==0{return None}
    let input=stream.GetInputStreamAt(0).ok()?;let reader=DataReader::CreateDataReader(&input).ok()?;
    let n=reader.LoadAsync(size).ok()?.get().ok()?;let mut bytes=vec![0;n as usize];reader.ReadBytes(&mut bytes).ok()?;
    let img=image::load_from_memory(&bytes).ok()?.resize_exact(96,96,image::imageops::FilterType::Lanczos3).into_rgba8();
    let mut bytes=img.into_raw();for p in bytes.chunks_exact_mut(4){p.swap(0,2);}
    Some((title,super::Pixels{w:96,h:96,bytes}))
}
fn img_width()->u32{96}
pub fn control(action:i32){std::thread::spawn(move||{
    let _com=super::Com::init();
    let Ok(op)=Manager::RequestAsync()else{return};let Ok(manager)=op.get()else{return};
    let Ok(session)=manager.GetCurrentSession()else{return};
    let op=match action{0=>session.TrySkipPreviousAsync(),1=>session.TryPlayAsync(),3=>session.TryPauseAsync(),_=>session.TrySkipNextAsync()};
    if let Ok(op)=op{let _=op.get();}
});}

