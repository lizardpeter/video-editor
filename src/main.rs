#![cfg_attr(all(feature = "desktop", windows), windows_subsystem = "windows")]

use anyhow::{Context,Result};
use video_editor::compositor::{Acceleration,Compositor};
use clap::{Parser,Subcommand};
use std::{path::PathBuf,fs};
use video_editor::{Project,Rate,Edit,Clip,probe,TICKS_PER_SECOND,render};
#[cfg(feature="native-media")]
mod studio;
#[derive(Parser)]
#[command(version,about="Non-destructive, agent-first video editor")]
struct Args{#[command(subcommand)] command:Commands}
#[derive(Subcommand)]
enum Commands{
    #[cfg(feature="native-media")]
    #[command(flatten)]
    Studio(studio::Tool),
    AccelerationInfo{#[arg(long,value_enum,default_value="auto")]acceleration:Acceleration},
    FontList,
    /// Validate a reusable template and report timing. Pass --apply to save it.
    Template{project:PathBuf,recipe:PathBuf,#[arg(long)]apply:bool},
    PresetList,
    PresetValidate{file:PathBuf},
    PresetCapture{project:PathBuf,clip:String,id:String,name:String,output:PathBuf},
    PresetApply{project:PathBuf,clip:String,preset:String,#[arg(long,default_value_t=0)]offset:i64,#[arg(long)]length:Option<i64>,#[arg(long)]replace:bool,#[arg(long,conflicts_with="replace")]layer:Option<String>,#[arg(long,default_value_t=1.0)]weight:f64,#[arg(long)]hold_before:bool,#[arg(long)]hold_after:bool},
    StackCapture{project:PathBuf,clip:String,id:String,name:String,output:PathBuf},
    StackApply{project:PathBuf,clip:String,stack:String,prefix:String,#[arg(long,default_value_t=0)]offset:i64,#[arg(long)]length:Option<i64>},
    MotionLayers{project:PathBuf,clip:String},
    FontDefault{id:String},
    FontShape{id:String,text:String},
    #[cfg(feature="native-media")]
    MediaInfo{file:PathBuf},
    #[cfg(feature="native-media")]
    MixAudio{project:PathBuf,output:PathBuf,#[arg(long)]marked:bool},
    #[cfg(feature="native-media")]
    SilencePlan{project:PathBuf,clip:String,#[arg(long,default_value_t = -42.0,allow_hyphen_values=true)]threshold_db:f64,#[arg(long,default_value_t=450)]minimum_ms:u32,#[arg(long,default_value_t=100)]padding_ms:u32,#[arg(long)]compact:bool,#[arg(long)]allow_word_cuts:bool,#[arg(long)]edits_only:bool},
    #[cfg(feature="native-media")]
    RenderFrames{project:PathBuf,output_dir:PathBuf,#[arg(long)]start:u64,#[arg(long)]end:u64,#[arg(long,value_enum,default_value="auto")]acceleration:Acceleration},
    #[cfg(feature="native-media")]
    DecodeFrame{file:PathBuf,output:PathBuf,#[arg(long,default_value_t=0)]frame:u64,#[arg(long,value_enum,default_value="auto")]acceleration:Acceleration},
    New{project:PathBuf,#[arg(long,default_value_t=1920)]width:u32,#[arg(long,default_value_t=1080)]height:u32,#[arg(long,default_value_t=Rate::STANDARD.num.to_string(),help="Frame rate, e.g. 24, 60, 120, 23.976 or 24000/1001")]fps:String,#[arg(long,default_value_t=10)]seconds:i64},
    Validate{project:PathBuf},
    /// Compact machine-readable project structure and exact file revision.
    ProjectReport{project:PathBuf},
    /// Inspect an encoded deliverable with optional full decode and loudness measurement.
    MediaReport{file:PathBuf,#[arg(long)]decode:bool,#[arg(long)]loudness:bool},
    /// Inspect visible layers, audible clips and active caption words at a tick.
    TimelineReport{project:PathBuf,#[arg(long)]tick:i64},
    /// Validate a transaction without writing the project.
    CheckEdits{project:PathBuf,edits:PathBuf},
    #[cfg(feature="native-media")]
    AuditFrames{project:PathBuf,#[arg(long)]start:u64,#[arg(long)]end:u64,#[arg(long,default_value_t=1)]step:u64,#[arg(long,value_enum,default_value="auto")]acceleration:Acceleration},
    #[cfg(feature="native-media")]
    ReviewSheet{project:PathBuf,output:PathBuf,#[arg(long)]start:u64,#[arg(long)]end:u64,#[arg(long,default_value_t=30)]step:u64,#[arg(long,default_value_t=4)]columns:u32,#[arg(long,default_value_t=320)]tile_width:u32,#[arg(long,value_enum,default_value="auto")]acceleration:Acceleration},
    #[cfg(feature="native-media")]
    LoudnessPlan{project:PathBuf,#[arg(long,default_value_t=-16.0,allow_hyphen_values=true)]target_lufs:f64,#[arg(long,default_value_t=-1.5,allow_hyphen_values=true)]ceiling_dbtp:f64},
    #[cfg(feature="native-media")]
    AuditAudio{project:PathBuf,#[arg(long,default_value_t=0)]start:i64,#[arg(long)]end:Option<i64>,#[arg(long,default_value_t=1000)]window_ms:u32},
    Inspect{project:PathBuf,#[arg(long)]frame:Option<u64>},
    Import{project:PathBuf,id:String,media:PathBuf},
    Generate{project:PathBuf,id:String,spec:PathBuf,#[arg(long,default_value_t=1200000)]duration:i64},
    Relink{project:PathBuf,id:String,media:PathBuf},
    AddClip{project:PathBuf,id:String,asset:String,#[arg(long,default_value_t=0)]start:i64,#[arg(long,default_value_t=0)]source_in:i64,#[arg(long)]duration:i64,#[arg(long,default_value_t=0)]track:i32},
    CaptionImport{project:PathBuf,transcript:PathBuf,#[arg(long)]options:Option<PathBuf>,#[arg(long)]words_per_caption:Option<usize>,#[arg(long)]font_id:Option<String>,#[arg(long)]clip:Option<String>,#[arg(long)]allow_experimental_timing:bool},
    Apply{project:PathBuf,edits:PathBuf,#[arg(long)]expect_revision:Option<String>},
    Render{project:PathBuf,output:PathBuf,#[arg(long)]marked:bool,#[arg(long,value_enum,default_value="auto")]acceleration:Acceleration},
    #[cfg(feature="native-media")]
    RenderRange{project:PathBuf,output:PathBuf,#[arg(long)]marked:bool,#[arg(long)]full:bool,#[arg(long,value_enum,default_value="auto")]acceleration:Acceleration},
    #[cfg(feature="native-media")]
    RenderWebp{project:PathBuf,output:PathBuf,#[arg(long)]marked:bool,#[arg(long,value_enum,default_value="auto")]acceleration:Acceleration},
    #[cfg(feature="native-media")]
    RenderAlpha{project:PathBuf,output:PathBuf,#[arg(long)]marked:bool,#[arg(long)]gif:bool,#[arg(long,value_enum,default_value="auto")]acceleration:Acceleration},
    Preview{project:PathBuf,output:PathBuf,#[arg(long,default_value_t=0)]frame:u64,#[arg(long,value_enum,default_value="auto")]acceleration:Acceleration},
}
#[cfg(feature = "desktop")]
fn opens_workspace(mut args: impl Iterator<Item = std::ffi::OsString>) -> bool {
    let Some(first) = args.next() else { return true };
    args.next().is_none() && !first.as_encoded_bytes().starts_with(b"-")
        && std::path::Path::new(&first).extension().is_some_and(|e| e.eq_ignore_ascii_case("json"))
}

#[cfg(all(test, feature = "desktop"))]
#[test]
fn launch_modes() {
    let gui = |args: &[&str]| opens_workspace(args.iter().map(std::ffi::OsString::from));
    assert!(gui(&[]));
    assert!(gui(&["My Project.JSON"]));
    assert!(!gui(&["new", "project.json"]));
    assert!(!gui(&["--help"]));
    assert!(!gui(&["render"]));
}

fn main()->Result<()>{
    #[cfg(feature="desktop")]
    let gui = opens_workspace(std::env::args_os().skip(1));
    #[cfg(all(feature="desktop",windows))]
    if !gui {
        #[link(name="kernel32")]
        extern "system" { fn AttachConsole(process: u32) -> i32; }
        // Inherited pipe handles already work. Attach interactive CLI invocations
        // to their parent's terminal without opening a console on double-click.
        unsafe { AttachConsole(u32::MAX); }
    }
    #[cfg(bundled_windows)]
    if let Err(err) = video_editor::native_media::init_runtime() {
        if gui {
            rfd::MessageDialog::new().set_title("Cannot start media engine")
                .set_description(format!("{err:#}")).show();
        }
        return Err(err)
    }
    #[cfg(feature="desktop")]
    if gui { return video_editor::workspace::run(); }

    match Args::parse().command{
        #[cfg(feature="native-media")]
        Commands::Studio(tool)=>println!("{}",serde_json::to_string_pretty(&studio::run(tool)?)?),
        Commands::AccelerationInfo{acceleration}=>println!("{}",serde_json::to_string_pretty(Compositor::new(acceleration)?.backend())?),
        Commands::FontDefault{id}=>video_editor::fonts::Library::portable()?.set_default(&id)?,
        Commands::Template{project,recipe,apply}=>{
            let original = fs::read(&project)?;
            let mut p: Project = serde_json::from_slice(&original)?;
            let recipe: video_editor::templates::Recipe = serde_json::from_slice(&fs::read(recipe)?)?;
            let plan = recipe.plan(&p)?;
            p.apply(&plan.edits)?;
            if apply {
                anyhow::ensure!(fs::read(&project)? == original, "Project changed during template expansion");
                p.save(&project)?;
            }
            println!("{}",serde_json::json!({"applied":apply,"start":plan.start,"peak":plan.peak,"end":plan.end}));
        }
        Commands::PresetList=>println!("{}",serde_json::to_string_pretty(&video_editor::presets::Catalog::portable()?)?),
        Commands::PresetValidate{file}=>{let mut catalog=video_editor::presets::Catalog::portable()?;catalog.merge(serde_json::from_slice(&fs::read(file)?)?)?;println!("Valid preset pack");},
        Commands::PresetCapture{project,clip,id,name,output}=>{let pack=video_editor::presets::Catalog::capture(&Project::load(&project)?,&clip,&id,&name)?;let file=fs::OpenOptions::new().create_new(true).write(true).open(output)?;serde_json::to_writer_pretty(file,&pack)?;},
        Commands::PresetApply{project,clip,preset,offset,length,replace,layer,weight,hold_before,hold_after}=>{let mut p=Project::load(&project)?;let catalog=video_editor::presets::Catalog::portable()?;let spec=catalog.animations.get(&preset).ok_or_else(||anyhow::anyhow!("Unknown preset"))?;let length=length.unwrap_or(i64::from(spec.duration_ms)*240);let ops=if let Some(layer_id)=layer{catalog.layer_edits(&p,&clip,&preset,&layer_id,offset,length,video_editor::animation::LayerSettings{name:spec.name.clone(),enabled:true,weight,hold_before,hold_after})?}else{anyhow::ensure!(weight==1.0&&!hold_before&&!hold_after,"Layer weight and fill require --layer");catalog.edits(&p,&clip,&preset,offset,length,replace)?};p.apply(&ops)?;p.save(&project)?;},
        Commands::StackCapture{project,clip,id,name,output}=>{let pack=video_editor::presets::Catalog::capture_stack(&Project::load(&project)?,&clip,&id,&name)?;let file=fs::OpenOptions::new().create_new(true).write(true).open(output)?;serde_json::to_writer_pretty(file,&pack)?;},
        Commands::StackApply{project,clip,stack,prefix,offset,length}=>{let mut p=Project::load(&project)?;let catalog=video_editor::presets::Catalog::portable()?;let spec=catalog.stacks.get(&stack).ok_or_else(||anyhow::anyhow!("Unknown motion stack"))?;let length=length.unwrap_or(i64::from(spec.duration_ms)*240);let ops=catalog.stack_edits(&p,&clip,&stack,&prefix,offset,length)?;p.apply(&ops)?;p.save(&project)?;},
        Commands::MotionLayers{project,clip}=>{let p=Project::load(&project)?;let c=p.clips.iter().find(|c|c.id==clip).ok_or_else(||anyhow::anyhow!("Unknown clip"))?;println!("{}",serde_json::to_string_pretty(&c.motion_layers())?);},
        Commands::FontList=>println!("{}",serde_json::to_string_pretty(&video_editor::fonts::Library::portable()?.list()?)?),
        Commands::FontShape{id,text}=>println!("{}",serde_json::to_string_pretty(&video_editor::fonts::Library::portable()?.shape(&id,&text)?)?),
        #[cfg(feature="native-media")]
        Commands::MixAudio{project,output,marked}=>{let p=Project::load(&project)?;if marked{let r=p.timeline_range.context("No marked timeline range")?;video_editor::native_audio::wav_mix_interval(&p,&project,&output,r.start,r.end)?;}else{video_editor::native_audio::wav_mix(&p,&project,&output)?;}},
        #[cfg(feature="native-media")]
        Commands::SilencePlan{project,clip,threshold_db,minimum_ms,padding_ms,compact,allow_word_cuts,edits_only}=>{
            let p=Project::load(&project)?;
            let opts=video_editor::silence::Options{threshold_db,minimum_ms,padding_ms,compact,protect_words:!allow_word_cuts};
            let plan=video_editor::native_audio::silence_plan(&p,&project,&clip,&opts)?;
            if edits_only{println!("{}",serde_json::to_string_pretty(&plan.edits)?);}else{println!("{}",serde_json::to_string_pretty(&plan)?);}
        },
        #[cfg(feature="native-media")]
        Commands::RenderFrames{project,output_dir,start,end,acceleration}=>println!("{}",serde_json::to_string_pretty(&video_editor::native_render::render_frames(&Project::load(&project)?,&project,&output_dir,start,end,acceleration)?)?),
        #[cfg(feature="native-media")]
        Commands::MediaInfo{file}=>println!("{}",serde_json::to_string_pretty(&video_editor::native_media::probe(&file)?)?),
        #[cfg(feature="native-media")]
        Commands::DecodeFrame{file,output,frame,acceleration}=>{
            use std::io::Write;
            let mut d=video_editor::native_media::Decoder::open_with(&file,acceleration!=Acceleration::Cpu)?;
            let mut index=0;let f=loop{let f=d.next_frame()?.ok_or_else(||anyhow::anyhow!("Frame outside source"))?;if index==frame{break f}index+=1;};
            let mut out=fs::OpenOptions::new().write(true).create_new(true).open(output)?;
            write!(out,"P6\n{} {}\n255\n",f.width(),f.height())?;
            let rgb:Vec<u8>=f.rgba().chunks_exact(4).flat_map(|p|[p[0],p[1],p[2]]).collect();out.write_all(&rgb)?;
            println!("{}",serde_json::json!({"width":f.width(),"height":f.height(),"pts_us":f.pts_us(),"decoder":d.backend()}));
        },
        Commands::New{project,width,height,fps,seconds}=>{anyhow::ensure!(!project.exists(),"Project already exists");let duration=seconds.checked_mul(TICKS_PER_SECOND).ok_or_else(||anyhow::anyhow!("Duration overflow"))?;Project::new(width,height,Rate::parse(&fps)?,duration).save(&project)?;},
        Commands::Validate{project}=>{Project::load(&project)?;println!("{}",serde_json::json!({"valid":true}));},
        Commands::ProjectReport{project}=>{
            let bytes=fs::read(&project)?;let p:Project=serde_json::from_slice(&bytes)?;
            let mut report=video_editor::diagnostics::project_summary(&p)?;
            report["revision"]=serde_json::json!(video_editor::diagnostics::fingerprint(&bytes));
            let root=video_editor::project_root(&project);
            let missing:Vec<_>=p.assets.iter().filter(|(_,a)|a.generator.is_none()&&!root.join(&a.path).is_file()).map(|(id,_)|id).collect();
            report["missing_asset_ids"]=serde_json::json!(missing);
            println!("{}",serde_json::to_string_pretty(&report)?);
        },
        Commands::MediaReport{file,decode,loudness}=>println!("{}",serde_json::to_string_pretty(&video_editor::media_report::report(&file,decode,loudness)?)?),
        Commands::TimelineReport{project,tick}=>println!("{}",serde_json::to_string_pretty(&video_editor::diagnostics::timeline_at(&Project::load(&project)?,tick)?)?),
        Commands::CheckEdits{project,edits}=>{
            let bytes=fs::read(&project)?;let mut p:Project=serde_json::from_slice(&bytes)?;p.validate()?;
            let ops:Vec<Edit>=serde_json::from_slice(&fs::read(edits)?)?;
            p.apply(&ops)?;
            println!("{}",serde_json::to_string_pretty(&serde_json::json!({"report_version":1,"valid":true,"revision":video_editor::diagnostics::fingerprint(&bytes),"operation_count":ops.len(),"proposed":video_editor::diagnostics::project_summary(&p)?}))?);
        },
        #[cfg(feature="native-media")]
        Commands::AuditFrames{project,start,end,step,acceleration}=>println!("{}",serde_json::to_string_pretty(&video_editor::native_render::audit_frames(&Project::load(&project)?,&project,start,end,step,acceleration)?)?),
        #[cfg(feature="native-media")]
        Commands::ReviewSheet{project,output,start,end,step,columns,tile_width,acceleration}=>println!("{}",serde_json::to_string_pretty(&video_editor::native_render::review_sheet(&Project::load(&project)?,&project,&output,start,end,step,columns,tile_width,acceleration)?)?),
        #[cfg(feature="native-media")]
        Commands::LoudnessPlan{project,target_lufs,ceiling_dbtp}=>println!("{}",serde_json::to_string_pretty(&video_editor::loudness_plan::plan(&project,target_lufs,ceiling_dbtp)?)?),
        #[cfg(feature="native-media")]
        Commands::AuditAudio{project,start,end,window_ms}=>{
            let p=Project::load(&project)?;println!("{}",serde_json::to_string_pretty(&video_editor::native_audio::audit(&p,&project,start,end.unwrap_or(p.duration),window_ms)?)?);
        },
        Commands::Inspect{project,frame}=>{let p=Project::load(&project)?;if let Some(f)=frame{let t=p.fps.frame_tick(f)?;println!("{}",serde_json::to_string_pretty(&serde_json::json!({"tick":t,"clips":p.active_clips(t).iter().map(|c|serde_json::json!({"id":c.id,"source_tick":c.source_in+t-c.start,"x":c.x.sample(t-c.start),"y":c.y.sample(t-c.start),"scale_x":c.scale_x.sample(t-c.start),"scale_y":c.scale_y.sample(t-c.start),"opacity":c.opacity.sample(t-c.start),"rotation":c.rotation.sample(t-c.start)})).collect::<Vec<_>>() }))?)}else{println!("{}",serde_json::to_string_pretty(&p)?)}},
        Commands::Generate{project,id,spec,duration}=>{let mut p=Project::load(&project)?;let g:video_editor::generator::Generator=serde_json::from_slice(&fs::read(spec)?)?;let asset=video_editor::Asset::generated(id.clone(),duration,g);p.apply(&[Edit::AddAsset{id,asset}])?;p.save(&project)?;},
        Commands::Import{project,id,media}=>{let mut p=Project::load(&project)?;p.apply(&[Edit::AddAsset{id,asset:probe(&media,None)?}])?;p.save(&project)?;},
        Commands::Relink{project,id,media}=>{let mut p=Project::load(&project)?;let kind=p.assets.get(&id).ok_or_else(||anyhow::anyhow!("Unknown asset {id}"))?.kind;let asset=probe(&media,Some(kind))?;p.apply(&[Edit::RelinkAsset{id,asset}])?;p.save(&project)?;},
        Commands::AddClip{project,id,asset,start,source_in,duration,track}=>{let mut p=Project::load(&project)?;p.apply(&[Edit::AddClip{clip:Clip::new(id,asset,start,source_in,duration,track)}])?;p.save(&project)?;},
        Commands::CaptionImport{project,transcript,options,words_per_caption,font_id,clip,allow_experimental_timing}=>{
            let mut p=Project::load(&project)?;
            let transcript=fs::read_to_string(transcript)?;
            let mut opts:video_editor::captions::GroupOptions=match options{Some(f)=>serde_json::from_slice(&fs::read(f)?)?,None=>Default::default()};
            if let Some(n)=words_per_caption{opts.max_words=n;}
            if let Some(id)=font_id{opts.font_id=Some(id);}
            let library=video_editor::fonts::Library::portable()?;
            if opts.font_id.is_none(){opts.font_id=Some(library.default_id()?);}
            let ops=video_editor::captions::import_edits(&p,&transcript,clip.as_deref(),allow_experimental_timing,&opts)?;
            for op in &ops{if let Edit::AddCaption{caption}|Edit::AddLinkedCaption{caption,..}=op{video_editor::text::CaptionRaster::new(caption,&library,p.width,p.height)?;}}
            p.apply(&ops)?;p.save(&project)?;
            let words:usize=ops.iter().map(|op|match op{Edit::AddCaption{caption}|Edit::AddLinkedCaption{caption,..}=>caption.words.len(),_=>0}).sum();println!("{}",serde_json::json!({"words":words,"captions":ops.len()}));
        },
        Commands::Apply{project,edits,expect_revision}=>{let bytes=fs::read(&project)?;let revision=video_editor::diagnostics::fingerprint(&bytes);if let Some(expected)=expect_revision{anyhow::ensure!(expected==revision,"Project revision changed; inspect and validate edits again");}let mut p:Project=serde_json::from_slice(&bytes)?;p.validate()?;let ops:Vec<Edit>=serde_json::from_slice(&fs::read(edits)?)?;p.apply(&ops)?;anyhow::ensure!(video_editor::diagnostics::fingerprint(&fs::read(&project)?)==revision,"Project changed during edit validation");p.save(&project)?;},
        Commands::Render{project,output,acceleration,marked}=>{let p=Project::load(&project)?;if marked{render::render_marked(&p,&project,&output,acceleration)?;}else{render::render_with(&p,&project,&output,acceleration)?;}},
        #[cfg(feature="native-media")]
        Commands::RenderRange{project,output,full,acceleration,marked}=>{let p=Project::load(&project)?;if marked{let r=p.timeline_range.context("No marked timeline range")?;video_editor::native_render::render_color_interval(&p,&project,&output,acceleration,full,r.start,r.end)?;}else{video_editor::native_render::render_range(&p,&project,&output,acceleration,full)?;}},
        #[cfg(feature="native-media")]
        Commands::RenderWebp{project,output,acceleration,marked}=>{let p=Project::load(&project)?;if marked{let r=p.timeline_range.context("No marked timeline range")?;video_editor::native_render::render_webp_interval(&p,&project,&output,acceleration,r.start,r.end)?;}else{video_editor::native_render::render_webp(&p,&project,&output,acceleration)?;}},
        #[cfg(feature="native-media")]
        Commands::RenderAlpha{project,output,gif,acceleration,marked}=>{let p=Project::load(&project)?;if marked{let r=p.timeline_range.context("No marked timeline range")?;video_editor::native_render::render_alpha_interval(&p,&project,&output,acceleration,gif,r.start,r.end)?;}else{video_editor::native_render::render_alpha_format(&p,&project,&output,acceleration,gif)?;}},
        Commands::Preview{project,output,frame,acceleration}=>render::preview_with(&Project::load(&project)?,&project,&output,frame,acceleration)?,
    }
    Ok(())
}
