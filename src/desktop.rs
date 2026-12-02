use video_editor::compositor::Acceleration;
use eframe::egui::{self,Color32,Pos2,Rect,Sense,Vec2};
use std::{path::PathBuf,sync::mpsc::{self,Receiver},thread};
use video_editor::{Project,Rate,Clip,Edit,probe,TICKS_PER_SECOND,seconds,render};
enum Job { Preview(u64,Result<egui::ColorImage,String>), Export(Result<(),String>) }
#[cfg(feature="native-media")]
struct PreviewRequest{project:Project,path:PathBuf,mode:Acceleration,frame:u64,reply:mpsc::Sender<Job>,ctx:egui::Context}
#[cfg(feature="native-media")]
fn preview_worker()->mpsc::Sender<PreviewRequest>{
    let (tx,rx)=mpsc::channel::<PreviewRequest>();
    thread::spawn(move||{
        let mut session:Option<video_editor::native_render::Session>=None;
        let mut key:Option<(Vec<u8>,PathBuf,Acceleration)>=None;
        while let Ok(req)=rx.recv(){
            let result=(||->anyhow::Result<egui::ColorImage>{
                let next=(serde_json::to_vec(&req.project)?,req.path.clone(),req.mode);
                if key.as_ref()!=Some(&next)||session.is_none(){
                    session=Some(video_editor::native_render::Session::new(&req.project,&req.path,req.mode)?);
                    key=Some(next);
                }
                let img=session.as_mut().unwrap().frame(req.frame)?;
                Ok(egui::ColorImage::from_rgba_unmultiplied([img.width() as usize,img.height() as usize],img.as_raw()))
            })().map_err(|e|format!("{e:#}"));
            if result.is_err(){session=None;key=None;}
            let _=req.reply.send(Job::Preview(req.frame,result));req.ctx.request_repaint();
        }
    });tx
}
struct Editor {fonts:Vec<video_editor::fonts::FontInfo>,font_scan:std::time::Instant,#[cfg(feature="native-media")]preview_tx:mpsc::Sender<PreviewRequest>,playing:Option<(std::time::Instant,u64)>,displayed:Option<u64>,requested:Option<u64>,acceleration:Acceleration,p:Project,path:PathBuf,selected:Option<String>,frame:u64,media:String,output:String,status:String,undo:Vec<Project>,redo:Vec<Project>,texture:Option<egui::TextureHandle>,pending:Option<Receiver<Job>>,disk:Option<Vec<u8>>}
impl Editor {
    fn new(path:PathBuf)->anyhow::Result<Self>{
        let disk=if path.exists(){Some(std::fs::read(&path)?)}else{None};
        let p=if disk.is_some(){Project::load(&path)?}else{Project::new(1920,1080,Rate{num:30,den:1},10*TICKS_PER_SECOND)};
        Ok(Self{fonts:video_editor::fonts::Library::portable()?.list()?,font_scan:std::time::Instant::now(),#[cfg(feature="native-media")]preview_tx:preview_worker(),playing:None,displayed:None,requested:None,acceleration:Acceleration::Auto,p,path,selected:None,frame:0,media:String::new(),output:"output.mp4".into(),status:"Ready".into(),undo:vec![],redo:vec![],texture:None,pending:None,disk})
    }
    fn edit(&mut self,ops:&[Edit]){let before=self.p.clone();match self.p.apply(ops){Ok(())=>{self.undo.push(before);self.redo.clear();self.texture=None;self.requested=None;self.displayed=None;self.status="Edited".into()},Err(e)=>self.status=e.to_string()}}
    fn save(&mut self){if std::fs::read(&self.path).ok()!=self.disk{self.status="External edit detected; reload before saving".into();return}match self.p.save(&self.path){Ok(())=>{self.disk=std::fs::read(&self.path).ok();self.status="Saved".into()},Err(e)=>self.status=e.to_string()}}
    fn unique(&self,prefix:&str)->String{(1..).map(|i|format!("{prefix}-{i}")).find(|id|!self.p.assets.contains_key(id)&&!self.p.clips.iter().any(|c|&c.id==id)).unwrap()}
    fn launch(&mut self,ctx:&egui::Context,preview:bool){
        if self.pending.is_some(){return}let (tx,rx)=mpsc::channel();self.pending=Some(rx);
        let acceleration=self.acceleration;let p=self.p.clone();let path=self.path.clone();let frame=self.frame;let output=PathBuf::from(&self.output);let ctx=ctx.clone();
        self.status=if preview{"Previewing"}else{"Exporting"}.into();
        if preview {self.requested=Some(frame);}
        #[cfg(feature="native-media")]
        if preview {
            if self.preview_tx.send(PreviewRequest{project:p,path,mode:acceleration,frame,reply:tx,ctx}).is_err(){self.pending=None;self.status="Preview worker unavailable".into();self.playing=None;}
            return;
        }
        thread::spawn(move||{let job=if preview{Job::Preview(frame,(||->anyhow::Result<egui::ColorImage>{let tmp=tempfile::tempdir()?;let png=tmp.path().join("preview.png");render::preview_with(&p,&path,&png,frame,acceleration)?;let img=image::open(png)?.to_rgba8();Ok(egui::ColorImage::from_rgba_unmultiplied([img.width() as usize,img.height() as usize],img.as_raw()))})().map_err(|e|format!("{e:#}")))}else{Job::Export(render::render_with(&p,&path,&output,acceleration).map_err(|e|format!("{e:#}")))};let _=tx.send(job);ctx.request_repaint();});
    }
}
impl eframe::App for Editor {
    fn update(&mut self,ctx:&egui::Context,_:&mut eframe::Frame){
        let done=self.pending.as_ref().and_then(|r|match r.try_recv(){Ok(v)=>Some(v),Err(mpsc::TryRecvError::Disconnected)=>Some(Job::Export(Err("Worker disconnected".into()))),_=>None});
        if let Some(job)=done{self.pending=None;match job{Job::Preview(frame,Ok(img))=>{self.displayed=Some(frame);self.texture=Some(ctx.load_texture("preview",img,egui::TextureOptions::LINEAR));self.status="Preview ready".into()},Job::Export(Ok(()))=>self.status="Export complete".into(),Job::Preview(_,Err(e))|Job::Export(Err(e))=>{self.status=e;self.playing=None;}}}
        let idle=self.pending.is_none();
        if self.font_scan.elapsed()>=std::time::Duration::from_secs(2){
            self.font_scan=std::time::Instant::now();
            if let Ok(fonts)=video_editor::fonts::Library::portable().and_then(|lib|lib.list()) {self.fonts=fonts;}
        }
        ctx.request_repaint_after(std::time::Duration::from_secs(2));
        let max=((i128::from(self.p.duration)*i128::from(self.p.fps.num)-1)/(i128::from(TICKS_PER_SECOND)*i128::from(self.p.fps.den))).min(i128::from(u64::MAX)) as u64;
        if let Some((start,base))=self.playing{
            let elapsed=start.elapsed().as_secs_f64()*self.p.fps.num as f64/self.p.fps.den as f64;
            self.frame=base.saturating_add(elapsed.floor() as u64).min(max);
            if self.frame==max{self.playing=None;}
            ctx.request_repaint_after(std::time::Duration::from_millis(15));
        }
        let previous_mode=self.acceleration;
        egui::TopBottomPanel::top("toolbar").show(ctx,|ui|{ui.horizontal(|ui|{
            ui.heading("Video Editor");ui.add_enabled_ui(idle,|ui|{egui::ComboBox::from_id_salt("acceleration").selected_text(format!("{:?}",self.acceleration)).show_ui(ui,|ui|{ui.selectable_value(&mut self.acceleration,Acceleration::Auto,"Auto");ui.selectable_value(&mut self.acceleration,Acceleration::Gpu,"GPU");ui.selectable_value(&mut self.acceleration,Acceleration::Cpu,"CPU");});});if ui.button("Save").clicked(){self.save()}
            if ui.add_enabled(idle&&!self.undo.is_empty(),egui::Button::new("Undo")).clicked(){if let Some(p)=self.undo.pop(){self.redo.push(std::mem::replace(&mut self.p,p));self.texture=None;self.requested=None;self.displayed=None;}}
            if ui.add_enabled(idle&&!self.redo.is_empty(),egui::Button::new("Redo")).clicked(){if let Some(p)=self.redo.pop(){self.undo.push(std::mem::replace(&mut self.p,p));self.texture=None;}}
            ui.text_edit_singleline(&mut self.output);if ui.add_enabled(idle,egui::Button::new("Export MP4")).clicked(){self.playing=None;self.launch(ctx,false)}
        });});
        egui::SidePanel::left("media").default_width(230.0).show(ctx,|ui|{ui.heading("Media pool");ui.label("Source path (read-only)");ui.text_edit_singleline(&mut self.media);
            if ui.add_enabled(idle,egui::Button::new("Import")).clicked(){match probe(&PathBuf::from(&self.media),None){Ok(asset)=>{let id=self.unique("asset");self.edit(&[Edit::AddAsset{id,asset}])},Err(e)=>self.status=e.to_string()}}
            let assets:Vec<_>=self.p.assets.iter().map(|(id,a)|(id.clone(),a.clone())).collect();
            for (id,a) in assets{ui.separator();ui.label(a.path.display().to_string());ui.label(format!("{:?} · {:.2}s",a.kind,seconds(a.duration)));
            if ui.add_enabled(idle&&!self.media.is_empty(),egui::Button::new(format!("Relink {id}"))).clicked(){match probe(&PathBuf::from(&self.media),Some(a.kind)){Ok(asset)=>self.edit(&[Edit::RelinkAsset{id:id.clone(),asset}]),Err(e)=>self.status=e.to_string()}}
            if ui.add_enabled(idle,egui::Button::new(format!("Insert {id}"))).clicked(){let start=self.p.fps.frame_tick(self.frame).unwrap_or(0);let track=self.p.clips.iter().map(|c|c.track).max().unwrap_or(-1).saturating_add(1);let clip=Clip::new(self.unique("clip"),id,start,0,a.duration.min(self.p.duration-start),track);self.selected=Some(clip.id.clone());self.edit(&[Edit::AddClip{clip}]);}}
        });
        egui::SidePanel::right("inspector").default_width(220.0).show(ctx,|ui|{ui.heading("Inspector");
            if let Some(c)=self.selected.as_ref().and_then(|id|self.p.clips.iter().find(|c|&c.id==id)).cloned(){ui.label(&c.id);let (mut start,mut source,mut dur,mut track)=(seconds(c.start),seconds(c.source_in),seconds(c.duration),c.track);
                ui.add_enabled_ui(idle,|ui|{let mut m=false;ui.horizontal(|ui|{ui.label("Start (s)");m|=ui.add(egui::DragValue::new(&mut start).speed(0.01)).changed();});ui.horizontal(|ui|{ui.label("Track");m|=ui.add(egui::DragValue::new(&mut track)).changed();});if m{self.edit(&[Edit::MoveClip{id:c.id.clone(),start:(start*TICKS_PER_SECOND as f64).round() as i64,track}]);}
                let mut t=false;ui.horizontal(|ui|{ui.label("Source in (s)");t|=ui.add(egui::DragValue::new(&mut source).speed(0.01)).changed();});ui.horizontal(|ui|{ui.label("Length (s)");t|=ui.add(egui::DragValue::new(&mut dur).speed(0.01)).changed();});if t{self.edit(&[Edit::TrimClip{id:c.id.clone(),source_in:(source*TICKS_PER_SECOND as f64).round() as i64,duration:(dur*TICKS_PER_SECOND as f64).round() as i64}]);}let mut gain=c.gain;if ui.add(egui::Slider::new(&mut gain,0.0..=4.0).text("Audio gain")).changed(){self.edit(&[Edit::SetGain{id:c.id.clone(),gain}]);}
                let (mut fade_in,mut fade_out)=(seconds(c.fade_in),seconds(c.fade_out));let mut fades=false;
                fades|=ui.add(egui::Slider::new(&mut fade_in,0.0..=seconds(c.duration)).text("Fade in (s)")).changed();
                fades|=ui.add(egui::Slider::new(&mut fade_out,0.0..=seconds(c.duration)).text("Fade out (s)")).changed();
                if fades{self.edit(&[Edit::SetAudioFades{id:c.id.clone(),fade_in:(fade_in*TICKS_PER_SECOND as f64).round() as i64,fade_out:(fade_out*TICKS_PER_SECOND as f64).round() as i64}]);}
                let (mut ax,mut ay)=(c.anchor_x,c.anchor_y);let mut anchor=false;
                anchor|=ui.add(egui::Slider::new(&mut ax,0.0..=1.0).text("Anchor X")).changed();
                anchor|=ui.add(egui::Slider::new(&mut ay,0.0..=1.0).text("Anchor Y")).changed();
                if anchor{self.edit(&[Edit::SetAnchor{id:c.id.clone(),x:ax,y:ay}]);}
                let mut rotation=c.rotation.default;
                if c.rotation.keys.is_empty()&&ui.add(egui::DragValue::new(&mut rotation).speed(0.5).suffix("°")).changed(){self.edit(&[Edit::SetRotation{id:c.id.clone(),rotation:video_editor::animation::Curve::constant(rotation)}]);}
                let(mut sx,mut sy,mut opacity)=(c.scale_x.default,c.scale_y.default,c.opacity.default);
                let mut transform=false;
                ui.horizontal(|ui|{ui.label("Scale X");transform|=ui.add(egui::DragValue::new(&mut sx).speed(0.01).range(0.0..=16.0)).changed();});
                ui.horizontal(|ui|{ui.label("Scale Y");transform|=ui.add(egui::DragValue::new(&mut sy).speed(0.01).range(0.0..=16.0)).changed();});
                transform|=ui.add(egui::Slider::new(&mut opacity,0.0..=1.0).text("Opacity")).changed();
                if transform{use video_editor::animation::Curve;let mut x=c.scale_x.clone();let mut y=c.scale_y.clone();let mut o=c.opacity.clone();if x.keys.is_empty(){x=Curve::constant(sx)}if y.keys.is_empty(){y=Curve::constant(sy)}if o.keys.is_empty(){o=Curve::constant(opacity)}self.edit(&[Edit::SetTransform{id:c.id.clone(),scale_x:x,scale_y:y,opacity:o}]);}
                if ui.button("Remove").clicked(){self.edit(&[Edit::RemoveClip{id:c.id}]);self.selected=None;}});
            }else{ui.label("Select a clip");}
            ui.separator();ui.heading("Caption fonts");
            ui.label(format!("{} fonts available",self.fonts.len()));
            let caps=self.p.captions.clone();
            for cap in caps{
                ui.label(&cap.id);
                let mut selected=cap.font_id.clone();
                let label=self.fonts.iter().find(|f|Some(&f.id)==selected.as_ref()).map(|f|format!("{} {}",f.family,f.style)).unwrap_or_else(||if selected.is_some(){"Missing font".into()}else{"Default".into()});
                ui.add_enabled_ui(idle,|ui|{egui::ComboBox::from_id_salt(("caption-font",&cap.id)).selected_text(label).show_ui(ui,|ui|{
                    for f in &self.fonts{ui.selectable_value(&mut selected,Some(f.id.clone()),format!("{} {}",f.family,f.style));}
                });});
                if selected!=cap.font_id{if let Some(font_id)=selected{self.edit(&[Edit::SetCaptionFont{id:cap.id.clone(),font_id}]);}}
                let mut style=cap.style.clone();let mut changed=false;
                ui.add_enabled_ui(idle,|ui|{changed|=ui.add(egui::Slider::new(&mut style.size_ratio,0.01..=0.15).text("Font size")).changed();changed|=ui.add(egui::Slider::new(&mut style.word_pop,0.0..=0.5).text("Word pop")).changed();changed|=ui.add(egui::Slider::new(&mut style.outline_em,0.0..=0.15).text("Outline")).changed();changed|=ui.add(egui::Slider::new(&mut style.shadow_opacity,0..=255).text("Shadow")).changed();ui.horizontal(|ui|{ui.label("Fill");changed|=ui.color_edit_button_srgb(&mut style.fill).changed();ui.label("Highlight");changed|=ui.color_edit_button_srgb(&mut style.highlight).changed();});});
                if changed{self.edit(&[Edit::SetCaptionStyle{id:cap.id,style}]);}
            }
        });
        egui::TopBottomPanel::bottom("timeline").resizable(true).default_height(180.0).show(ctx,|ui|{
            ui.heading("Timeline");let max=((i128::from(self.p.duration)*i128::from(self.p.fps.num)-1)/(i128::from(TICKS_PER_SECOND)*i128::from(self.p.fps.den))).min(i128::from(u64::MAX)) as u64;self.frame=self.frame.min(max);
            if ui.add(egui::Slider::new(&mut self.frame,0..=max).text("Frame")).changed(){self.playing=None;}
            let mut tracks:Vec<_>=self.p.clips.iter().map(|c|c.track).collect();tracks.sort_unstable();tracks.dedup();
            egui::ScrollArea::vertical().show(ui,|ui|{let (r,response)=ui.allocate_exact_size(Vec2::new(ui.available_width().max(20.0),(tracks.len().max(1)*30+8) as f32),Sense::click());let paint=ui.painter_at(r);paint.rect_filled(r,3.0,Color32::from_gray(25));let x=|t:i64|r.left()+r.width()*(t as f64/self.p.duration as f64) as f32;
                for c in &self.p.clips{let top=r.top()+tracks.binary_search(&c.track).unwrap() as f32*30.0+2.0;let rect=Rect::from_min_max(Pos2::new(x(c.start),top),Pos2::new(x(c.end().unwrap()),top+26.0));paint.rect_filled(rect,3.0,if self.selected.as_ref()==Some(&c.id){Color32::from_rgb(70,145,220)}else{Color32::from_rgb(48,85,124)});paint.with_clip_rect(rect).text(rect.left_center()+Vec2::new(5.0,0.0),egui::Align2::LEFT_CENTER,&c.id,egui::FontId::proportional(12.0),Color32::WHITE);if response.clicked()&&response.interact_pointer_pos().is_some_and(|p|rect.contains(p)){self.selected=Some(c.id.clone());}}
                let play=x(self.p.fps.frame_tick(self.frame).unwrap_or(0));paint.line_segment([Pos2::new(play,r.top()),Pos2::new(play,r.bottom())],egui::Stroke::new(1.5,Color32::LIGHT_RED));});ui.label(&self.status);
        });
        egui::CentralPanel::default().show(ctx,|ui|{ui.horizontal(|ui|{ui.heading("Viewer");if ui.button(if self.playing.is_some(){"Pause"}else{"Play (silent)"}).clicked(){if self.playing.is_some(){self.playing=None;}else{if self.frame>=max{self.frame=0;}self.playing=Some((std::time::Instant::now(),self.frame));}}if ui.add_enabled(idle,egui::Button::new("Refresh")).clicked(){self.requested=None;} if let Some(f)=self.displayed{ui.label(format!("Displayed frame {f}"));}});if let Some(t)=&self.texture{let avail=ui.available_size();let sz=t.size_vec2();let k=(avail.x/sz.x).min(avail.y/sz.y).max(0.01);ui.image((t.id(),sz*k));}else{ui.centered_and_justified(|ui|{ui.label("Loading preview…");});}});
        if previous_mode!=self.acceleration{self.requested=None;self.displayed=None;self.texture=None;}
        if self.pending.is_none()&&self.requested!=Some(self.frame){self.launch(ctx,true);}
    }
}
fn main()->eframe::Result<()> {
    let path=std::env::args_os().nth(1).map(PathBuf::from).unwrap_or_else(||PathBuf::from("project.json"));
    let editor=match Editor::new(path){Ok(e)=>e,Err(e)=>{eprintln!("{e:#}");std::process::exit(1)}};
    let options=eframe::NativeOptions{renderer:eframe::Renderer::Wgpu,viewport:egui::ViewportBuilder::default().with_inner_size([1280.0,800.0]),..Default::default()};
    eframe::run_native("Video Editor",options,Box::new(move |_|Ok(Box::new(editor))))
}
