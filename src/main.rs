#![cfg_attr(all(not(debug_assertions), target_os="windows"), windows_subsystem="windows")]
mod model; mod google; mod worker;
use eframe::egui::{self, Color32, TextureHandle, Vec2};
use model::{Media,Source};
use worker::{Command,Event,Thumb};
use crossbeam_channel::{Sender,Receiver};
use std::collections::{HashMap,HashSet};

struct App {
    cmd:Sender<Command>, thumb:Sender<Thumb>, events:Receiver<Event>,
    items:Vec<Media>, visible:Vec<usize>, textures:HashMap<usize,(TextureHandle,u64)>, pending:HashSet<usize>, failed:HashSet<usize>,
    generation:u64, clock:u64, connected:bool, waiting:bool, picking:bool, more:bool, cloud:bool, status:String,
    query:String, mode:usize, size:f32, selected:Option<usize>, preview:Option<TextureHandle>, preview_error:String, preview_id:u64,
}
impl App {
    fn new(cc:&eframe::CreationContext<'_>)->Self {
        let (cmd,c)=crossbeam_channel::unbounded(); let (thumb,t)=crossbeam_channel::bounded(12); let (tx,events)=crossbeam_channel::unbounded();
        worker::start(cc.egui_ctx.clone(),c,t,tx); cc.egui_ctx.set_visuals(egui::Visuals::light());
        Self {cmd,thumb,events,items:vec![],visible:vec![],textures:HashMap::new(),pending:HashSet::new(),failed:HashSet::new(),generation:0,clock:0,connected:false,waiting:false,picking:false,more:false,cloud:false,status:"Abra uma pasta ou conecte sua conta Google.".into(),query:String::new(),mode:0,size:150.,selected:None,preview:None,preview_error:String::new(),preview_id:0}
    }
    fn send(&mut self,c:Command, status:&str) { if self.cmd.send(c).is_ok() { self.waiting=true; self.status=status.into(); } else { self.status="O serviço interno foi encerrado.".into(); } }
    fn reset_gallery(&mut self) { self.generation=self.generation.wrapping_add(1); self.items.clear();self.visible.clear();self.textures.clear();self.pending.clear();self.failed.clear();self.close_preview();self.more=false; }
    fn close_preview(&mut self) { self.selected=None;self.preview=None;self.preview_error.clear();self.preview_id=self.preview_id.wrapping_add(1); }
    fn filter(&mut self) { let q=self.query.to_lowercase(); self.visible=self.items.iter().enumerate().filter(|(_,m)| (self.mode==0 || (self.mode==1&&!m.video)||(self.mode==2&&m.video)) && (q.is_empty()||m.name.to_lowercase().contains(&q)||m.date.to_lowercase().contains(&q))).map(|(i,_)|i).collect(); }
    fn events(&mut self,ctx:&egui::Context) { while let Ok(e)=self.events.try_recv() { match e {
        Event::Connected => {self.reset_gallery(); self.connected=true;self.cloud=false;self.picking=false;self.waiting=false;self.status="Conta autorizada. Clique em Selecionar no Google.".into();}
        Event::Selection => {self.reset_gallery();self.cloud=true;self.picking=true;self.waiting=false;self.status="Selecione suas fotos no navegador e depois clique em Concluir seleção.".into();}
        Event::Page(v,more,append) => {if !append {self.reset_gallery();} self.items.extend(v);self.more=more;self.cloud=true;self.picking=false;self.waiting=false;self.filter();self.status=format!("{} itens selecionados carregados.",self.items.len());}
        Event::Local(v) => {self.reset_gallery();self.items=v;self.cloud=false;self.waiting=false;self.filter();self.status=format!("{} arquivos locais (ordenados por modificação).",self.items.len());}
        Event::Thumb(g,i,r) => {if g!=self.generation {continue;} self.pending.remove(&i); match r {Ok(img)=>{self.clock+=1;let t=ctx.load_texture(format!("thumb-{g}-{i}"),img,egui::TextureOptions::LINEAR);self.textures.insert(i,(t,self.clock));},Err(_)=>{self.failed.insert(i);}}}
        Event::Preview(id,r) => {self.waiting=false;if id==self.preview_id {match r {Ok(img)=>self.preview=Some(ctx.load_texture("preview",img,egui::TextureOptions::LINEAR)),Err(e)=>self.preview_error=e}} self.status="Pronto.".into();}
        Event::Done(s)|Event::Status(s)|Event::Error(s)=>{self.waiting=false;self.status=s;}
        Event::Cleared=>{self.reset_gallery();self.connected=false;self.waiting=false;self.picking=false;self.cloud=false;self.status="Sessão local encerrada.".into();}
    } } }
    fn select(&mut self,i:usize) { self.close_preview();self.selected=Some(i);if !self.items[i].video {self.send(Command::Preview(self.preview_id,self.items[i].clone()),"Carregando visualização...");} }
    fn save(&mut self,i:usize) { let m=self.items[i].clone(); let name=std::path::Path::new(&m.name).file_name().and_then(|v|v.to_str()).filter(|s|!s.is_empty()).unwrap_or(if m.video {"video.mp4"}else{"foto.jpg"}); if let Some(p)=rfd::FileDialog::new().set_file_name(name).save_file(){self.send(Command::Save(m,p),"Salvando arquivo...");} }
    fn tile(&mut self,ui:&mut egui::Ui,i:usize) { let m=&self.items[i]; let local_video=m.video&&matches!(&m.source,Source::Local(_));
        let (rect,response)=ui.allocate_exact_size(Vec2::splat(self.size),egui::Sense::click());
        ui.painter().rect_filled(rect,6.,ui.visuals().faint_bg_color);
        if let Some((t,age))=self.textures.get_mut(&i) {self.clock+=1;*age=self.clock;let s=t.size_vec2();let scale=(rect.width()/s.x).min(rect.height()/s.y);let target=egui::Rect::from_center_size(rect.center(),s*scale);ui.painter().image(t.id(),target,egui::Rect::from_min_max(egui::pos2(0.,0.),egui::pos2(1.,1.)),Color32::WHITE);}
        else {let label=if local_video {"VÍDEO"}else if self.failed.contains(&i){"Sem prévia"}else{"…"};ui.painter().text(rect.center(),egui::Align2::CENTER_CENTER,label,egui::FontId::proportional(14.),ui.visuals().weak_text_color());
            if !self.waiting&&!local_video&&!self.pending.contains(&i)&&!self.failed.contains(&i)&&self.thumb.try_send(Thumb{generation:self.generation,index:i,media:m.clone()}).is_ok(){self.pending.insert(i);} }
        if m.video&&!local_video {ui.painter().text(rect.left_top()+egui::vec2(8.,8.),egui::Align2::LEFT_TOP,"▶",egui::FontId::proportional(19.),Color32::WHITE);}
        let clicked=response.on_hover_text(&m.name).clicked();
        ui.add_sized([self.size,20.],egui::Label::new(&m.name).truncate());
        if clicked&&!self.waiting {self.select(i);}
    }
}
impl eframe::App for App {
    fn update(&mut self,ctx:&egui::Context,_:&mut eframe::Frame) {
        self.events(ctx);
        egui::TopBottomPanel::top("top").show(ctx,|ui| {ui.add_space(5.);ui.horizontal_wrapped(|ui| {ui.heading("Google Photos Native");ui.separator();
            if ui.add_enabled(!self.waiting,egui::Button::new("Conectar Google")).clicked() {if let Some(p)=rfd::FileDialog::new().add_filter("Credencial OAuth",&["json"]).pick_file(){self.send(Command::Login(p),"Autorize no navegador externo...");}}
            if ui.add_enabled(self.connected&&!self.waiting,egui::Button::new("Selecionar no Google")).clicked(){self.send(Command::NewSelection,"Criando seleção...");}
            if ui.add_enabled(self.picking&&!self.waiting,egui::Button::new("Concluir seleção")).clicked(){self.send(Command::CheckSelection,"Consultando seleção...");}
            if ui.add_enabled(!self.waiting,egui::Button::new("Abrir pasta")).clicked(){if let Some(p)=rfd::FileDialog::new().pick_folder(){self.send(Command::Local(p),"Indexando arquivos locais...");}}
            if ui.add_enabled(!self.waiting&&self.connected,egui::Button::new("Desconectar")).clicked(){self.send(Command::Clear,"Encerrando sessão...");}
        });ui.add_space(5.);});
        egui::TopBottomPanel::bottom("status").show(ctx,|ui|{ui.horizontal_wrapped(|ui|{if self.waiting{ui.spinner();}ui.label(&self.status);ui.separator();ui.label(format!("{} visíveis / {} carregados | {} miniaturas",self.visible.len(),self.items.len(),self.textures.len()));});});
        egui::SidePanel::left("nav").resizable(false).default_width(155.).show(ctx,|ui| {ui.add_space(10.);ui.strong(if self.cloud{"Google • seleção"}else{"Biblioteca local"});ui.separator();let mut change=false;for (i,label) in ["Todos","Fotos","Vídeos"].iter().enumerate(){change|=ui.selectable_value(&mut self.mode,i,*label).changed();} if change{self.filter();} ui.separator();ui.label("Miniaturas");ui.add(egui::Slider::new(&mut self.size,90.0..=240.0).show_value(false)); if ui.button("Limpar miniaturas").clicked(){self.generation=self.generation.wrapping_add(1);self.textures.clear();self.pending.clear();self.failed.clear();} if ui.button("Tema claro / escuro").clicked(){let dark=ctx.style().visuals.dark_mode;ctx.set_visuals(if dark{egui::Visuals::light()}else{egui::Visuals::dark()});}ui.separator();ui.small("Sem WebView. Fotos da nuvem apenas das seleções autorizadas.");});
        egui::CentralPanel::default().show(ctx,|ui| {ui.horizontal(|ui|{if ui.add(egui::TextEdit::singleline(&mut self.query).hint_text("Buscar nome, data ou pasta...").desired_width(300.)).changed(){self.filter();} if ui.add_enabled(self.more&&!self.waiting&&self.cloud,egui::Button::new("Mais fotos")).clicked(){self.send(Command::Next,"Carregando próxima página...");} if ui.add_enabled(self.cloud&&!self.picking&&!self.waiting,egui::Button::new("Atualizar seleção")).clicked(){self.send(Command::CheckSelection,"Atualizando URLs temporárias...");}});ui.separator();
            if self.visible.is_empty(){ui.add_space(50.);ui.vertical_centered(|ui|{ui.heading("Nenhuma foto para exibir");ui.label("Abra uma pasta do computador ou selecione suas fotos na conta Google.");});return;}
            let cols=((ui.available_width()/(self.size+12.)).floor() as usize).max(1);let rows=self.visible.len().div_ceil(cols);let height=self.size+30.;
            egui::ScrollArea::vertical().auto_shrink([false,false]).show_rows(ui,height,rows,|ui,range| {for row in range {ui.horizontal(|ui|{for col in 0..cols {if let Some(&i)=self.visible.get(row*cols+col){ui.vertical(|ui|self.tile(ui,i));}}});}});
        });
        if let Some(i)=self.selected {let m=self.items[i].clone();let mut opened=true;
            egui::Window::new("Visualização").open(&mut opened).resizable(true).default_width(700.).show(ctx,|ui| {ui.heading(&m.name);ui.label(&m.date);ui.horizontal_wrapped(|ui|{if ui.add_enabled(!self.waiting,egui::Button::new("Salvar como…")).clicked(){self.save(i);}if let Source::Local(p)=&m.source {if ui.button(if m.video{"Abrir vídeo"}else{"Abrir original"}).clicked(){if open::that(p).is_err(){self.status="Não foi possível abrir o arquivo.".into();}}} });
                if m.video{ui.label("Vídeo: salve o arquivo para reproduzir no player do Windows ou abra o original local.");}else if let Some(t)=&self.preview {let s=t.size_vec2();let scale=(ui.available_width().max(100.)/s.x).min((ctx.screen_rect().height()*0.65)/s.y).min(1.);ui.image((t.id(),s*scale));}else if !self.preview_error.is_empty(){ui.label(&self.preview_error);}else{ui.spinner();}
            });if !opened{self.close_preview();}
        }
        if self.textures.len()>128 {let mut by_age:Vec<_>=self.textures.iter().map(|(&i,(_,a))|(i,*a)).collect();by_age.sort_unstable_by_key(|x|x.1);let n=self.textures.len()-128;for (i,_) in by_age.into_iter().take(n){self.textures.remove(&i);}}
    }
}
fn main()->eframe::Result<()> { let options=eframe::NativeOptions{viewport:egui::ViewportBuilder::default().with_inner_size([1100.,720.]).with_min_inner_size([680.,440.]),renderer:eframe::Renderer::Glow,vsync:true,..Default::default()};eframe::run_native("Google Photos Native",options,Box::new(|cc|Ok(Box::new(App::new(cc))))) }
