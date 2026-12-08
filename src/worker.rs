use crate::{google::Google, model::{Media, Source, local_media}};
use anyhow::{anyhow, bail, Result};
use crossbeam_channel::{Receiver, Sender};
use eframe::egui::{ColorImage, Context};
use std::{io::{Read, Cursor}, path::{Path, PathBuf}};

pub enum Command { Login(PathBuf,bool), Restore, NewSelection, CheckSelection, Next, Local(PathBuf), Preview(u64,Media), Save(Media,PathBuf), Clear }
pub struct Thumb { pub generation:u64, pub index:usize, pub media:Media }
pub enum Event { Status(String), Connected, Selection, Page(Vec<Media>,bool,bool), Local(PathBuf,Vec<Media>), Thumb(u64,usize,Result<ColorImage,String>), Preview(u64,Result<ColorImage,String>), Done(String), Error(String), Cleared }

fn decode<R:std::io::BufRead+std::io::Seek>(r:R, size:u32)->Result<ColorImage> {
    let mut reader=image::ImageReader::new(r).with_guessed_format()?;
    let mut limits=image::Limits::default(); limits.max_image_width=Some(16000); limits.max_image_height=Some(16000); limits.max_alloc=Some(128*1024*1024); reader.limits(limits);
    let img=reader.decode()?; let img=img.thumbnail(size,size).to_rgba8();
    Ok(ColorImage::from_rgba_unmultiplied([img.width() as usize,img.height() as usize],img.as_raw()))
}
fn picture(g:&mut Option<Google>, m:&Media,size:u32)->Result<ColorImage> {
    match &m.source {
        Source::Local(p) => { if m.video { bail!("Vídeo local: use Abrir vídeo."); } decode(std::io::BufReader::new(std::fs::File::open(p)?),size) }
        Source::Cloud(base) => { let g=g.as_mut().ok_or_else(||anyhow!("Faça login"))?; let suffix=format!("=w{size}-h{size}"); let r=g.media(base,&suffix)?;
            let mut bytes=Vec::new(); r.take(32*1024*1024+1).read_to_end(&mut bytes)?; if bytes.len()>32*1024*1024 { bail!("Imagem muito grande"); } decode(Cursor::new(bytes),size) }
    }
}
fn save(g:&mut Option<Google>,m:&Media,p:&Path)->Result<()> {
    match &m.source {
        Source::Local(src) => { if src.canonicalize().ok()==p.canonicalize().ok() && p.exists() { bail!("Origem e destino são iguais"); } let mut input=std::fs::File::open(src)?; write_new(&mut input,p)?; }
        Source::Cloud(base) => { let mut r=g.as_mut().ok_or_else(||anyhow!("Faça login"))?.media(base,if m.video {"=dv"} else {"=d"})?; write_new(&mut r,p)?; }
    }
    Ok(())
}
fn write_new(r:&mut impl Read,p:&Path)->Result<()> {
    let mut f=std::fs::OpenOptions::new().write(true).create_new(true).open(p).map_err(|_|anyhow!("Não foi possível criar o arquivo; escolha um nome novo e uma pasta gravável."))?;
    let result=std::io::copy(r,&mut f); drop(f); if let Err(e)=result { let _=std::fs::remove_file(p); return Err(e.into()); } Ok(())
}
fn send(tx:&Sender<Event>,ctx:&Context,e:Event) { let _=tx.send(e); ctx.request_repaint(); }
pub fn start(ctx:Context, cmds:Receiver<Command>, thumbs:Receiver<Thumb>, tx:Sender<Event>) {
    std::thread::spawn(move || {
        let mut g:Option<Google>=None; let mut session:Option<String>=None; let mut next:Option<String>=None; 
        loop { crossbeam_channel::select_biased! {
            recv(cmds) -> msg => {
                let Ok(cmd)=msg else { break; };
                let result=(|| -> Result<()> { match cmd {
                    Command::Login(p,remember) => { let new=Google::login(&p,crate::google::http()?)?; if let (Some(old),Some(s))=(&mut g,&session) { let _=old.delete(s); } let stored=if remember {new.remember()} else {crate::google::forget_login()}; g=Some(new); session=None; next=None; send(&tx,&ctx,Event::Connected); if let Err(e)=stored {send(&tx,&ctx,Event::Status(format!("Conectado, mas não foi possível atualizar o login salvo: {e}")));} }
                    Command::Restore => { if let Some(new)=Google::restore(crate::google::http()?)? {g=Some(new);send(&tx,&ctx,Event::Connected);} else {send(&tx,&ctx,Event::Done("Entre na sua conta ou abra uma pasta.".into()));} }
                    Command::NewSelection => { let client=g.as_mut().ok_or_else(||anyhow!("Faça login primeiro"))?; if let Some(old)=session.take() { let _=client.delete(&old); } next=None;
                        let s=client.create()?; session=Some(s.id); let uri=s.picker_uri.ok_or_else(||anyhow!("Google não retornou a URL de seleção"))?; let u=url::Url::parse(&uri)?; if u.scheme()!="https" || u.host_str()!=Some("photos.google.com") { bail!("URL de seleção inválida"); } open::that(uri)?; send(&tx,&ctx,Event::Selection); }
                    Command::CheckSelection => { let client=g.as_mut().ok_or_else(||anyhow!("Faça login"))?; let id=session.as_deref().ok_or_else(||anyhow!("Crie uma seleção primeiro"))?;
                        let s=client.get(id)?; if !s.media_items_set { send(&tx,&ctx,Event::Done("Seleção ainda não concluída no navegador.".into())); } else { let (items,n)=client.list(id,None)?; next=n; send(&tx,&ctx,Event::Page(items,next.is_some(),false)); } }
                    Command::Next => { let client=g.as_mut().ok_or_else(||anyhow!("Faça login"))?; let id=session.as_deref().ok_or_else(||anyhow!("Sem sessão"))?; let token=next.as_deref().ok_or_else(||anyhow!("Não há mais páginas"))?; let (items,n)=client.list(id,Some(token))?; next=n; send(&tx,&ctx,Event::Page(items,next.is_some(),true)); }
                    Command::Local(p) => { send(&tx,&ctx,Event::Local(p.clone(),local_media(&p))); }
                    Command::Preview(id,m) => { let r=picture(&mut g,&m,1600).map_err(|e|e.to_string()); send(&tx,&ctx,Event::Preview(id,r)); }
                    Command::Save(m,p) => { save(&mut g,&m,&p)?; send(&tx,&ctx,Event::Done("Arquivo salvo.".into())); }
                    Command::Clear => { if let (Some(client),Some(id))=(&mut g,&session) { let _=client.delete(id); } g=None; session=None; next=None; let forgotten=crate::google::forget_login(); send(&tx,&ctx,Event::Cleared); forgotten?; }
                }; Ok(()) })();
                if let Err(e)=result { send(&tx,&ctx,Event::Error(e.to_string())); }
            }
            recv(thumbs) -> msg => { let Ok(t)=msg else { break; }; let r=picture(&mut g,&t.media,256).map_err(|e|e.to_string()); send(&tx,&ctx,Event::Thumb(t.generation,t.index,r)); }
        } }
    });
}
