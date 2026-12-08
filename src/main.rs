#![cfg_attr(all(not(debug_assertions), target_os="windows"), windows_subsystem="windows")]
mod model; mod google; mod worker; mod catalog;
use eframe::egui::{self, Color32, TextureHandle, Vec2, RichText, Stroke, StrokeKind, Frame};
use model::{Media,Source};
use worker::{Command,Event,Thumb};
use crossbeam_channel::{Sender,Receiver};
use std::collections::{BTreeMap,HashMap,HashSet};

#[derive(Clone,PartialEq,Eq,Debug)]
enum View { Timeline, Albums, Favorites, Videos, Folder(String), Collection(String) }
#[derive(Clone)]
struct AlbumCard { title:String, view:View, indices:Vec<usize> }
#[derive(Clone)]
enum GalleryRow { Heading(String), Tiles(Vec<usize>) }
const BLUE:Color32=Color32::from_rgb(26,115,232);

fn theme(ctx:&egui::Context,dark:bool) {
    let mut style=(*ctx.style()).clone();
    style.visuals=if dark {egui::Visuals::dark()} else {egui::Visuals::light()};
    style.visuals.panel_fill=if dark {Color32::from_rgb(25,27,31)} else {Color32::from_rgb(255,255,255)};
    style.visuals.window_fill=style.visuals.panel_fill;
    style.visuals.selection.bg_fill=if dark {Color32::from_rgb(42,71,114)}else{Color32::from_rgb(216,232,253)};
    style.visuals.selection.stroke=Stroke::new(1.,if dark{Color32::WHITE}else{Color32::from_rgb(23,68,135)});
    style.spacing.item_spacing=egui::vec2(8.,7.);
    style.spacing.button_padding=egui::vec2(12.,8.);
    style.spacing.interact_size=egui::vec2(40.,32.);
    for (key,size) in [(egui::TextStyle::Body,14.),(egui::TextStyle::Button,14.),(egui::TextStyle::Small,12.),(egui::TextStyle::Heading,26.)] {
        style.text_styles.insert(key,egui::FontId::proportional(size));
    }
    ctx.set_style(style);
}
fn primary(ui:&mut egui::Ui,text:&str,enabled:bool)->egui::Response {
    ui.add_enabled(enabled,egui::Button::new(RichText::new(text).color(Color32::WHITE).strong()).fill(BLUE).stroke(Stroke::NONE).corner_radius(18.))
}
fn day_label(date:&str)->String {
    let Some(prefix)=date.get(..10) else{return "Sem data".into();};
    let Ok(d)=chrono::NaiveDate::parse_from_str(prefix,"%Y-%m-%d") else{return "Sem data".into();};
    use chrono::Datelike;
    let months=["janeiro","fevereiro","março","abril","maio","junho","julho","agosto","setembro","outubro","novembro","dezembro"];
    format!("{} de {} de {}",d.day(),months[d.month0() as usize],d.year())
}
fn gallery_rows(indices:&[usize],items:&[Media],cols:usize)->Vec<GalleryRow>{
    let mut rows=Vec::new(); let mut previous=None; let mut chunk=Vec::new();
    for &i in indices { let d=items[i].date.get(..10).unwrap_or("");
        if previous!=Some(d) { if !chunk.is_empty(){rows.push(GalleryRow::Tiles(std::mem::take(&mut chunk)));} rows.push(GalleryRow::Heading(day_label(d))); previous=Some(d); }
        chunk.push(i); if chunk.len()==cols{rows.push(GalleryRow::Tiles(std::mem::take(&mut chunk)));}
    }
    if !chunk.is_empty(){rows.push(GalleryRow::Tiles(chunk));} rows
}
fn cover(p:&egui::Painter,rect:egui::Rect,t:&TextureHandle){
    let s=t.size_vec2();let ratio=rect.width()/rect.height();let image_ratio=s.x/s.y;
    let (w,h)=if image_ratio>ratio{(ratio/image_ratio,1.)}else{(1.,image_ratio/ratio)};
    let uv=egui::Rect::from_center_size(egui::pos2(0.5,0.5),egui::vec2(w,h));p.image(t.id(),rect,uv,Color32::WHITE);
}
struct App {
    cmd:Sender<Command>,thumb:Sender<Thumb>,events:Receiver<Event>,items:Vec<Media>,visible:Vec<usize>,
    textures:HashMap<usize,(TextureHandle,u64)>,pending:HashSet<usize>,failed:HashSet<usize>,generation:u64,clock:u64,
    connected:bool,waiting:bool,picking:bool,more:bool,cloud:bool,status:String,query:String,size:f32,view:View,
    selected:Option<usize>,preview_open:bool,preview:Option<TextureHandle>,preview_error:String,preview_id:u64,
    favorites:HashSet<String>,collections:BTreeMap<String,HashSet<String>>,album_cards:Vec<AlbumCard>,local_root:Option<std::path::PathBuf>,
    new_album:bool,album_name:String,login_open:bool,remember:bool,dark:bool,settings:bool,scroll_revision:u64, row_cache: Option<(usize,std::sync::Arc<Vec<GalleryRow>>)>,
}
impl App {
    fn new(cc:&eframe::CreationContext<'_>)->Self {
        let (cmd,c)=crossbeam_channel::unbounded();let (thumb,t)=crossbeam_channel::bounded(12);let (tx,events)=crossbeam_channel::unbounded();
        worker::start(cc.egui_ctx.clone(),c,t,tx);theme(&cc.egui_ctx,false);
        let mut app=Self{cmd,thumb,events,items:vec![],visible:vec![],textures:HashMap::new(),pending:HashSet::new(),failed:HashSet::new(),generation:0,clock:0,connected:false,waiting:false,picking:false,more:false,cloud:false,status:"Bem-vindo".into(),query:String::new(),size:158.,view:View::Timeline,selected:None,preview_open:false,preview:None,preview_error:String::new(),preview_id:0,favorites:HashSet::new(),collections:BTreeMap::new(),album_cards:vec![],local_root:None,new_album:false,album_name:String::new(),login_open:false,remember:true,dark:false,settings:false,scroll_revision:0,row_cache:None};
        app.send(Command::Restore,"Verificando login salvo…");app
    }
    fn send(&mut self,c:Command,status:&str){if self.cmd.send(c).is_ok(){self.waiting=true;self.status=status.into();}else{self.status="Serviço interno encerrado.".into();}}
    fn reset_gallery(&mut self){self.local_root=None;self.row_cache=None;self.generation=self.generation.wrapping_add(1);self.items.clear();self.visible.clear();self.textures.clear();self.pending.clear();self.failed.clear();self.favorites.clear();self.collections.clear();self.album_cards.clear();self.close_preview();self.selected=None;self.more=false;self.view=View::Timeline;self.query.clear();self.scroll_revision=self.scroll_revision.wrapping_add(1);}
    fn close_preview(&mut self){self.preview_open=false;self.preview=None;self.preview_error.clear();self.preview_id=self.preview_id.wrapping_add(1);}
    fn set_view(&mut self,v:View){if self.view!=v{self.view=v;self.query.clear();self.selected=None;self.close_preview();self.scroll_revision=self.scroll_revision.wrapping_add(1);self.filter();}}
    fn filter(&mut self){self.row_cache=None;let q=self.query.to_lowercase();self.visible=self.items.iter().enumerate().filter(|(_,m)| {
        let matches=match &self.view{View::Timeline|View::Albums=>true,View::Favorites=>self.favorites.contains(&m.id),View::Videos=>m.video,View::Folder(f)=>&m.folder==f,View::Collection(a)=>self.collections.get(a).is_some_and(|ids|ids.contains(&m.id))};
        matches&&(q.is_empty()||m.name.to_lowercase().contains(&q)||m.date.to_lowercase().contains(&q)||m.folder.to_lowercase().contains(&q))
    }).map(|(i,_)|i).collect();self.visible.sort_by(|&a,&b|self.items[b].date.cmp(&self.items[a].date).then_with(||self.items[a].name.cmp(&self.items[b].name)));}
    fn rebuild_albums(&mut self){let mut folders:BTreeMap<String,Vec<usize>>=BTreeMap::new();let mut cards=Vec::new();for (i,m) in self.items.iter().enumerate(){if !m.folder.is_empty(){folders.entry(m.folder.clone()).or_default().push(i);}}
        for (name,indices) in folders{cards.push(AlbumCard{title:name.clone(),view:View::Folder(name),indices});}
        for (name,ids) in &self.collections{let indices=self.items.iter().enumerate().filter_map(|(i,m)|ids.contains(&m.id).then_some(i)).collect();cards.push(AlbumCard{title:name.clone(),view:View::Collection(name.clone()),indices});}self.album_cards=cards;
    }
    fn events(&mut self,ctx:&egui::Context){while let Ok(e)=self.events.try_recv(){match e{
        Event::Connected=>{self.connected=true;self.waiting=false;self.login_open=false;self.status="Conta conectada. Importe fotos do Google.".into();},
        Event::Selection=>{self.reset_gallery();self.cloud=true;self.picking=true;self.waiting=false;self.status="Selecione no navegador, depois clique em Concluir seleção.".into();},
        Event::Page(v,more,append)=>{if !append{ // preserve album IDs on refresh within the same selection
            let old_fav=std::mem::take(&mut self.favorites);let old_albums=std::mem::take(&mut self.collections);let old_view=self.view.clone();self.reset_gallery();self.favorites=old_fav;self.collections=old_albums;self.view=old_view;
        }let mut known:HashSet<String>=self.items.iter().map(|m|m.id.clone()).collect();self.items.extend(v.into_iter().filter(|m|known.insert(m.id.clone())));self.more=more;self.cloud=true;self.picking=false;self.waiting=false;self.filter();self.rebuild_albums();self.status=format!("{} itens do Google carregados.",self.items.len());},
        Event::Local(root,v)=>{self.reset_gallery();self.items=v;self.cloud=false;self.picking=false;self.waiting=false;let result=catalog::load(&root);self.local_root=Some(root);self.status=format!("{} arquivos locais.",self.items.len());match result{Ok(c)=>{self.favorites=c.favorites;self.collections=c.albums;},Err(e)=>{self.status=format!("Biblioteca aberta; não foi possível ler os álbuns locais: {e}");}}self.filter();self.rebuild_albums();},
        Event::Thumb(g,i,r)=>{if g!=self.generation{continue;}self.pending.remove(&i);match r{Ok(img)=>{self.clock+=1;self.textures.insert(i,(ctx.load_texture(format!("thumb-{g}-{i}"),img,egui::TextureOptions::LINEAR),self.clock));},Err(_)=>{self.failed.insert(i);}}},
        Event::Preview(id,r)=>{self.waiting=false;if id==self.preview_id{match r{Ok(img)=>self.preview=Some(ctx.load_texture("preview",img,egui::TextureOptions::LINEAR)),Err(e)=>self.preview_error=e}}self.status="Pronto.".into();},
        Event::Done(s)|Event::Status(s)|Event::Error(s)=>{self.waiting=false;self.status=s;},
        Event::Cleared=>{if self.cloud{self.reset_gallery();}self.connected=false;self.waiting=false;self.picking=false;self.cloud=false;self.status="Conta desconectada.".into();},
    }}}
    fn select(&mut self,i:usize,preview:bool){if i>=self.items.len(){return;}self.close_preview();self.selected=Some(i);if preview{self.preview_open=true;if !self.items[i].video{self.send(Command::Preview(self.preview_id,self.items[i].clone()),"Carregando imagem…");}}}
    fn save(&mut self,i:usize){if self.waiting{return;}let Some(m)=self.items.get(i).cloned()else{return;};let name=std::path::Path::new(&m.name).file_name().and_then(|v|v.to_str()).filter(|s|!s.is_empty()).unwrap_or(if m.video{"video.mp4"}else{"foto.jpg"});if let Some(p)=rfd::FileDialog::new().set_file_name(name).save_file(){self.send(Command::Save(m,p),"Baixando arquivo…");}}
    fn persist_catalog(&mut self){if let Some(root)=&self.local_root{if let Err(e)=catalog::save(root,&self.favorites,&self.collections){self.status=format!("Alteração mantida nesta sessão; falha ao salvar álbuns: {e}");}}}
    fn favorite(&mut self,i:usize){let Some(m)=self.items.get(i)else{return;};if !self.favorites.remove(&m.id){self.favorites.insert(m.id.clone());}self.filter();self.persist_catalog();}
    fn add_album(&mut self,i:usize,name:&str){if let Some(m)=self.items.get(i){self.collections.entry(name.into()).or_default().insert(m.id.clone());self.rebuild_albums();self.filter();self.status=format!("Adicionado a {name}.");self.persist_catalog();}}
    fn image_tile(&mut self,ui:&mut egui::Ui,i:usize,rect:egui::Rect){let Some(m)=self.items.get(i)else{return;};let local_video=m.video&&matches!(&m.source,Source::Local(_));
        ui.painter().rect_filled(rect,8.,ui.visuals().faint_bg_color);
        if let Some((t,age))=self.textures.get_mut(&i){self.clock+=1;*age=self.clock;cover(ui.painter(),rect,t);}else{let label=if local_video{"VÍDEO"}else if self.failed.contains(&i){"Sem prévia"}else{"…"};ui.painter().text(rect.center(),egui::Align2::CENTER_CENTER,label,egui::FontId::proportional(14.),ui.visuals().weak_text_color());
            if !self.waiting&&!local_video&&!self.pending.contains(&i)&&!self.failed.contains(&i)&&self.thumb.try_send(Thumb{generation:self.generation,index:i,media:m.clone()}).is_ok(){self.pending.insert(i);}}
        if m.video{let p=rect.left_bottom()+egui::vec2(7.,-7.);ui.painter().text(p,egui::Align2::LEFT_BOTTOM,"VIDEO",egui::FontId::proportional(12.),Color32::WHITE);}
    }
    fn tile(&mut self,ui:&mut egui::Ui,i:usize,width:f32){let name=self.items[i].name.clone();let fav=self.favorites.contains(&self.items[i].id);let (rect,response)=ui.allocate_exact_size(Vec2::new(width,width),egui::Sense::click());self.image_tile(ui,i,rect);
        if self.selected==Some(i)||response.hovered(){ui.painter().rect_stroke(rect,8.,Stroke::new(if self.selected==Some(i){3.}else{1.},BLUE),StrokeKind::Inside);}
        if fav{ui.painter().text(rect.right_top()+egui::vec2(-8.,8.),egui::Align2::RIGHT_TOP,"★",egui::FontId::proportional(20.),Color32::from_rgb(255,214,81));}
        let response=response.on_hover_text(format!("{name}\nDuplo clique: abrir | Shift+D: baixar"));
        if response.secondary_clicked(){self.select(i,false);}if response.double_clicked()&&!self.waiting{self.select(i,true);}else if response.clicked(){self.select(i,false);}
        response.context_menu(|ui|{if ui.add_enabled(!self.waiting,egui::Button::new("Abrir visualização")).clicked(){self.select(i,true);ui.close_menu();}if ui.add_enabled(!self.waiting,egui::Button::new("Baixar arquivo     Shift+D")).clicked(){self.save(i);ui.close_menu();}if ui.button(if fav{"Remover dos favoritos"}else{"Adicionar aos favoritos"}).clicked(){self.favorite(i);ui.close_menu();}if let View::Collection(album)=self.view.clone(){if ui.button("Remover deste álbum").clicked(){let id=self.items[i].id.clone();if let Some(ids)=self.collections.get_mut(&album){ids.remove(&id);}self.rebuild_albums();self.filter();self.persist_catalog();ui.close_menu();}}ui.separator();let names:Vec<_>=self.collections.keys().cloned().collect();ui.menu_button("Adicionar a álbum",|ui|{for name in names{if ui.button(&name).clicked(){self.add_album(i,&name);ui.close_menu();}}if ui.button("Novo álbum…").clicked(){self.selected=Some(i);self.album_name.clear();self.new_album=true;ui.close_menu();}});});
    }
    fn nav(&mut self,ui:&mut egui::Ui,label:&str,v:View){let chosen=self.view==v;let fill=if chosen{ui.visuals().selection.bg_fill}else{Color32::TRANSPARENT};let text=if chosen{ui.visuals().selection.stroke.color}else{ui.visuals().text_color()};if ui.add_sized([ui.available_width(),38.],egui::Button::new(RichText::new(label).color(text).strong()).fill(fill).stroke(Stroke::NONE).corner_radius(18.)).clicked(){self.set_view(v);}}
    fn import_local(&mut self){if let Some(p)=rfd::FileDialog::new().pick_folder(){self.send(Command::Local(p),"Indexando pasta…");}}
    fn import_cloud(&mut self){if self.connected{self.send(Command::NewSelection,"Abrindo Google Photos…");}else{self.login_open=true;}}
    fn title(&self)->String{match &self.view{View::Timeline=>"Fotos".into(),View::Albums=>"Álbuns".into(),View::Favorites=>"Favoritos".into(),View::Videos=>"Vídeos".into(),View::Folder(s)|View::Collection(s)=>s.clone()}}
    fn gallery(&mut self,ui:&mut egui::Ui){let available=(ui.available_width()-14.).max(64.);let cols=((available+6.)/(self.size+6.)).floor().max(1.) as usize;let width=((available-6.*(cols.saturating_sub(1) as f32))/cols as f32).min(350.).max(64.);if self.row_cache.as_ref().map(|(c,_)|*c)!=Some(cols){self.row_cache=Some((cols,std::sync::Arc::new(gallery_rows(&self.visible,&self.items,cols))));}let rows=self.row_cache.as_ref().unwrap().1.clone();let mut offsets=vec![0.];for row in rows.iter(){offsets.push(offsets.last().copied().unwrap_or(0.)+match row{GalleryRow::Heading(_)=>36.,GalleryRow::Tiles(_)=>width+6.});}
        egui::ScrollArea::vertical().id_salt(("gallery",self.scroll_revision)).auto_shrink([false,false]).show_viewport(ui,|ui,viewport|{let start=offsets.partition_point(|v|*v<viewport.min.y).saturating_sub(1).min(rows.len());let end=offsets.partition_point(|v|*v<=viewport.max.y).min(rows.len());let origin=ui.cursor().min;let available=ui.available_width();ui.set_min_height(*offsets.last().unwrap_or(&0.));for r in start..end{let y=origin.y+offsets[r];let h=offsets[r+1]-offsets[r];let bounds=egui::Rect::from_min_size(egui::pos2(origin.x,y),egui::vec2(available,h));let mut child=ui.new_child(egui::UiBuilder::new().id_salt(r).max_rect(bounds).layout(egui::Layout::top_down(egui::Align::Min)));let ui=&mut child;ui.spacing_mut().item_spacing=egui::vec2(6.,0.);match &rows[r]{GalleryRow::Heading(label)=>{ui.add_space(8.);ui.label(RichText::new(label).size(16.).strong());},GalleryRow::Tiles(ids)=>{ui.horizontal(|ui|{for &i in ids{self.tile(ui,i,width);}});}}}});
    }
    fn album_grid(&mut self,ui:&mut egui::Ui){let q=self.query.to_lowercase();let cards:Vec<_>=self.album_cards.iter().filter(|a|a.title.to_lowercase().contains(&q)).map(|a|(a.title.clone(),a.view.clone(),a.indices.first().copied(),a.indices.len())).collect();if cards.is_empty(){ui.add_space(30.);ui.label("Nenhum álbum. Abra uma pasta ou crie um álbum a partir das fotos carregadas.");return;}let cols=((ui.available_width()+12.)/190.).floor().max(1.) as usize;let w=((ui.available_width()-12.*(cols.saturating_sub(1) as f32))/cols as f32).min(280.).max(100.);
        egui::ScrollArea::vertical().id_salt(("albums",self.scroll_revision)).show_rows(ui,w*0.72+52.,cards.len().div_ceil(cols),|ui,range|{for r in range{ui.horizontal(|ui|{ui.spacing_mut().item_spacing.x=12.;for card in cards.iter().skip(r*cols).take(cols){ui.vertical(|ui|{let(rect,response)=ui.allocate_exact_size(egui::vec2(w,w*0.72),egui::Sense::click());if let Some(i)=card.2{self.image_tile(ui,i,rect); }else{ui.painter().rect_filled(rect,12.,ui.visuals().faint_bg_color);ui.painter().text(rect.center(),egui::Align2::CENTER_CENTER,"Álbum",egui::FontId::proportional(16.),ui.visuals().text_color());}if response.clicked(){self.set_view(card.1.clone());}if let View::Collection(name)=&card.1{response.context_menu(|ui|{if ui.button("Excluir álbum (manter fotos)").clicked(){self.collections.remove(name);self.rebuild_albums();self.persist_catalog();ui.close_menu();}});}if ui.add_sized([w,22.],egui::Button::new(RichText::new(&card.0).strong()).frame(false)).clicked(){self.set_view(card.1.clone());}ui.label(RichText::new(format!("{} itens",card.3)).small().weak());});}});}});
    }
    fn preview_window(&mut self,ctx:&egui::Context){if !self.preview_open{return;}let Some(i)=self.selected else{return;};let Some(m)=self.items.get(i).cloned()else{return;};let mut opened=true;let mut move_to=None;
        egui::Window::new("Visualização de mídia").open(&mut opened).default_width(780.).resizable(true).show(ctx,|ui|{ui.horizontal_wrapped(|ui|{if ui.add_enabled(!self.waiting,egui::Button::new("‹ Anterior")).clicked(){if let Some(n)=self.visible.iter().position(|&x|x==i).and_then(|p|p.checked_sub(1)){move_to=self.visible.get(n).copied();}}if ui.add_enabled(!self.waiting,egui::Button::new("Próxima ›")).clicked(){if let Some(n)=self.visible.iter().position(|&x|x==i){move_to=self.visible.get(n+1).copied();}}if primary(ui,"Baixar  Shift+D",!self.waiting).clicked(){self.save(i);}if ui.button("Favorito").clicked(){self.favorite(i);}if let Source::Local(p)=&m.source{if ui.button("Abrir original").clicked(){if open::that(p).is_err(){self.status="Não foi possível abrir o arquivo.".into();}}}});ui.label(RichText::new(&m.name).strong());ui.small(day_label(&m.date));ui.separator();if m.video{ui.label("Baixe o vídeo para reproduzir no player do sistema.");}else if let Some(t)=&self.preview{let s=t.size_vec2();let scale=(ui.available_width().max(100.)/s.x).min(ctx.screen_rect().height()*0.65/s.y).min(1.);ui.vertical_centered(|ui|{ui.image((t.id(),s*scale));});}else if !self.preview_error.is_empty(){ui.label(&self.preview_error);}else{ui.spinner();}});
        if !opened{self.close_preview();}else if let Some(n)=move_to{self.select(n,true);}
    }
}
impl eframe::App for App {
    fn update(&mut self,ctx:&egui::Context,_:&mut eframe::Frame){self.events(ctx);
        if !ctx.memory(|m|m.has_focus(egui::Id::new("photo-search")))&&!self.login_open&&!self.new_album{if ctx.input(|i|i.key_pressed(egui::Key::D)&&i.modifiers.shift&&!i.modifiers.ctrl&&!i.modifiers.alt&&!i.modifiers.mac_cmd){if let Some(i)=self.selected{self.save(i);}}if ctx.input(|i|i.key_pressed(egui::Key::Escape)){self.close_preview();}}
        egui::TopBottomPanel::top("header").frame(Frame::new().fill(ctx.style().visuals.panel_fill).inner_margin(egui::Margin::symmetric(18,10))).show(ctx,|ui|{ui.horizontal(|ui|{let(r,_)=ui.allocate_exact_size(egui::vec2(30.,30.),egui::Sense::hover());let p=ui.painter();for (dx,dy,c) in [(0.,-6.,Color32::from_rgb(234,67,53)),(6.,0.,BLUE),(0.,6.,Color32::from_rgb(52,168,83)),(-6.,0.,Color32::from_rgb(251,188,5))]{p.circle_filled(r.center()+egui::vec2(dx,dy),6.,c);}ui.label(RichText::new("Google Photos").size(23.).strong());ui.label(RichText::new("Native").small().weak());ui.separator();let search_width=(ui.available_width()-245.).clamp(90.,520.);if ui.add_sized([search_width,36.],egui::TextEdit::singleline(&mut self.query).id(egui::Id::new("photo-search")).hint_text("Pesquisar fotos, datas e álbuns")).changed(){self.filter();self.scroll_revision=self.scroll_revision.wrapping_add(1);}ui.with_layout(egui::Layout::right_to_left(egui::Align::Center),|ui|{if ui.button(if self.connected{"Conta Google"}else{"Entrar com Google"}).clicked(){self.login_open=true;}if ui.button("Ajustes").clicked(){self.settings=!self.settings;}});});});
        egui::TopBottomPanel::bottom("status").show(ctx,|ui|{ui.horizontal_wrapped(|ui|{if self.waiting{ui.spinner();}ui.small(&self.status);ui.separator();ui.small(format!("{} itens | {} miniaturas",self.items.len(),self.textures.len()));if let Some(i)=self.selected{if let Some(m)=self.items.get(i){ui.separator();ui.small(format!("Selecionado: {}",m.name));}}});});
        egui::SidePanel::left("sidebar").resizable(false).exact_width(210.).frame(Frame::new().fill(ctx.style().visuals.panel_fill).inner_margin(egui::Margin::symmetric(12,12))).show(ctx,|ui|{if primary(ui,"+  Importar do Google",!self.waiting).clicked(){self.import_cloud();}if ui.add_sized([ui.available_width(),35.],egui::Button::new("Abrir pasta local")).clicked()&&!self.waiting{self.import_local();}ui.add_space(16.);ui.label(RichText::new("BIBLIOTECA").small().weak().strong());self.nav(ui,"Fotos",View::Timeline);self.nav(ui,"Álbuns",View::Albums);self.nav(ui,"Favoritos",View::Favorites);self.nav(ui,"Vídeos",View::Videos);ui.add_space(16.);ui.separator();ui.label(RichText::new("ORGANIZAÇÃO").small().weak().strong());if ui.button("+ Novo álbum").clicked(){self.album_name.clear();self.new_album=true;}let folders:Vec<_>=self.album_cards.iter().map(|a|(a.title.clone(),a.view.clone())).collect();egui::ScrollArea::vertical().max_height(160.).show(ui,|ui|{for (name,view) in folders{self.nav(ui,&name,view);}});ui.separator();ui.small(if self.cloud{"Nuvem • seleção autorizada"}else{"Biblioteca local"});ui.small(if self.connected{"Conta Google conectada"}else{"Sem conta conectada"});ui.small(if self.cloud{"Álbuns da seleção: temporários."}else{"Álbuns locais salvos neste PC."});});
        egui::CentralPanel::default().frame(Frame::new().fill(ctx.style().visuals.panel_fill).inner_margin(egui::Margin::symmetric(18,12))).show(ctx,|ui|{ui.horizontal_wrapped(|ui|{ui.heading(self.title());ui.label(RichText::new(if self.view==View::Albums{format!("{} álbuns",self.album_cards.len())}else{format!("{} itens",self.visible.len())}).weak());if self.picking{if primary(ui,"Concluir seleção",!self.waiting).clicked(){self.send(Command::CheckSelection,"Consultando seleção…");}}if self.cloud&&!self.picking{if self.more&&ui.add_enabled(!self.waiting,egui::Button::new("Mais fotos")).clicked(){self.send(Command::Next,"Carregando mais fotos…");}if ui.add_enabled(!self.waiting,egui::Button::new("Atualizar seleção")).clicked(){self.send(Command::CheckSelection,"Atualizando seleção…");}}if self.view!=View::Albums{ui.add(egui::Slider::new(&mut self.size,95.0..=260.0).show_value(false).text("Zoom"));}if let Some(i)=self.selected{if ui.add_enabled(!self.waiting,egui::Button::new("Baixar  Shift+D")).clicked(){self.save(i);}}});ui.add_space(8.);ui.separator();ui.add_space(5.);
            if self.view==View::Albums{self.album_grid(ui);}else if self.visible.is_empty(){ui.add_space(70.);ui.vertical_centered(|ui|{ui.label(RichText::new(if self.items.is_empty(){"Suas fotos, em um só lugar"}else{"Nenhum resultado"}).size(28.).strong());ui.label(RichText::new(if self.items.is_empty(){"Importe fotografias do Google ou abra uma pasta do computador."}else{"Escolha outra coleção ou altere a pesquisa."}).weak());ui.add_space(12.);if self.items.is_empty(){if primary(ui,"Importar do Google Photos",!self.waiting).clicked(){self.import_cloud();}if ui.add_enabled(!self.waiting,egui::Button::new("Abrir pasta local")).clicked(){self.import_local();}}});}else{self.gallery(ui);}});
        if self.login_open{let mut opened=true;egui::Window::new("Conta Google").open(&mut opened).collapsible(false).resizable(false).default_width(400.).show(ctx,|ui|{ui.heading(if self.connected{"Conta conectada"}else{"Entre com sua conta Google"});ui.label("A autenticação segura acontece no navegador padrão. Nenhum navegador é incorporado ao programa.");ui.checkbox(&mut self.remember,"Manter login neste Windows");if self.connected{if ui.add_enabled(!self.waiting,egui::Button::new("Desconectar e remover login salvo")).clicked(){self.send(Command::Clear,"Desconectando…");self.login_open=false;}}else{if primary(ui,"Entrar com Google • selecionar JSON",!self.waiting).clicked(){if let Some(p)=rfd::FileDialog::new().add_filter("Credencial OAuth Desktop",&["json"]).pick_file(){self.send(Command::Login(p,self.remember),"Autorize no navegador externo…");}}if ui.add_enabled(!self.waiting,egui::Button::new("Tentar login salvo")).clicked(){self.send(Command::Restore,"Restaurando login…");}if ui.add_enabled(!self.waiting,egui::Button::new("Remover login salvo")).clicked(){self.send(Command::Clear,"Removendo credencial…");}}ui.small("Na primeira conexão, use o JSON OAuth do tipo aplicativo para computador.");});self.login_open &=opened;}
        if self.new_album{let mut opened=true;egui::Window::new("Novo álbum").open(&mut opened).collapsible(false).resizable(false).show(ctx,|ui|{ui.label(if self.cloud{"Nome do álbum temporário"}else{"Nome do álbum local"});ui.text_edit_singleline(&mut self.album_name);let name=self.album_name.trim().to_string();if primary(ui,"Criar álbum",!name.is_empty()&&!self.collections.contains_key(&name)).clicked(){self.collections.entry(name.clone()).or_default();if let Some(i)=self.selected{self.add_album(i,&name);}self.rebuild_albums();self.persist_catalog();self.set_view(View::Collection(name));self.new_album=false;}ui.small("Não cria um álbum na conta Google.");});self.new_album&=opened;}
        if self.settings{let mut opened=true;egui::Window::new("Ajustes").open(&mut opened).collapsible(false).show(ctx,|ui|{if ui.checkbox(&mut self.dark,"Tema escuro").changed(){theme(ctx,self.dark);}if ui.button("Limpar cache de miniaturas").clicked(){self.generation=self.generation.wrapping_add(1);self.textures.clear();self.pending.clear();self.failed.clear();}ui.label("Cache máximo: 128 miniaturas • 256 px.");ui.small("Clique direito ou Shift+D para baixar. Duplo clique para abrir.");});self.settings &= opened;}
        self.preview_window(ctx);
        if self.textures.len()>128{let mut by_age:Vec<_>=self.textures.iter().map(|(&i,(_,a))|(i,*a)).collect();by_age.sort_unstable_by_key(|x|x.1);let n=self.textures.len()-128;for(i,_)in by_age.into_iter().take(n){self.textures.remove(&i);}}
    }
}
fn main()->eframe::Result<()>{let options=eframe::NativeOptions{viewport:egui::ViewportBuilder::default().with_inner_size([1240.,800.]).with_min_inner_size([850.,550.]),renderer:eframe::Renderer::Glow,vsync:true,..Default::default()};eframe::run_native("Google Photos Native",options,Box::new(|cc|Ok(Box::new(App::new(cc)))))}
#[cfg(test)] mod tests{use super::*;#[test] fn dates(){assert_eq!(day_label("2026-12-08T12:00:00Z"),"8 de dezembro de 2026");assert_eq!(day_label(""),"Sem data");}#[test]fn rows(){let m=|id:&str,date:&str|Media{id:id.into(),name:id.into(),date:date.into(),video:false,folder:String::new(),source:Source::Cloud(String::new())};let items=vec![m("1","2026-12-08"),m("2","2026-12-08"),m("3","2026-12-07")];let r=gallery_rows(&[0,1,2],&items,2);assert_eq!(r.len(),4);assert!(matches!(&r[1],GalleryRow::Tiles(v) if v==&vec![0,1]));}}
