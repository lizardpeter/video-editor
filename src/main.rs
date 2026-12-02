use anyhow::Result;
use clap::{Parser,Subcommand};
use std::{path::PathBuf,fs};
use video_editor::{Project,Rate,Edit,Clip,probe,TICKS_PER_SECOND,render};
#[derive(Parser)]
#[command(version,about="Non-destructive, agent-first video editor")]
struct Args{#[command(subcommand)] command:Commands}
#[derive(Subcommand)]
enum Commands{
    New{project:PathBuf,#[arg(long,default_value_t=1920)]width:u32,#[arg(long,default_value_t=1080)]height:u32,#[arg(long,default_value_t=30)]fps:u32,#[arg(long,default_value_t=10)]seconds:i64},
    Validate{project:PathBuf},
    Inspect{project:PathBuf,#[arg(long)]frame:Option<u64>},
    Import{project:PathBuf,id:String,media:PathBuf},
    AddClip{project:PathBuf,id:String,asset:String,#[arg(long,default_value_t=0)]start:i64,#[arg(long,default_value_t=0)]source_in:i64,#[arg(long)]duration:i64,#[arg(long,default_value_t=0)]track:i32},
    Apply{project:PathBuf,edits:PathBuf},
    Render{project:PathBuf,output:PathBuf},
    Preview{project:PathBuf,output:PathBuf,#[arg(long,default_value_t=0)]frame:u64},
}
fn main()->Result<()>{
    match Args::parse().command{
        Commands::New{project,width,height,fps,seconds}=>{anyhow::ensure!(!project.exists(),"Project already exists");let duration=seconds.checked_mul(TICKS_PER_SECOND).ok_or_else(||anyhow::anyhow!("Duration overflow"))?;Project::new(width,height,Rate{num:fps,den:1},duration).save(&project)?;},
        Commands::Validate{project}=>{Project::load(&project)?;println!("{}",serde_json::json!({"valid":true}));},
        Commands::Inspect{project,frame}=>{let p=Project::load(&project)?;if let Some(f)=frame{let t=p.fps.frame_tick(f)?;println!("{}",serde_json::to_string_pretty(&serde_json::json!({"tick":t,"clips":p.active_clips(t).iter().map(|c|serde_json::json!({"id":c.id,"source_tick":c.source_in+t-c.start,"x":c.x.sample(t-c.start),"y":c.y.sample(t-c.start)})).collect::<Vec<_>>() }))?)}else{println!("{}",serde_json::to_string_pretty(&p)?)}},
        Commands::Import{project,id,media}=>{let mut p=Project::load(&project)?;p.apply(&[Edit::AddAsset{id,asset:probe(&media,None)?}])?;p.save(&project)?;},
        Commands::AddClip{project,id,asset,start,source_in,duration,track}=>{let mut p=Project::load(&project)?;p.apply(&[Edit::AddClip{clip:Clip::new(id,asset,start,source_in,duration,track)}])?;p.save(&project)?;},
        Commands::Apply{project,edits}=>{let mut p=Project::load(&project)?;let ops:Vec<Edit>=serde_json::from_slice(&fs::read(edits)?)?;p.apply(&ops)?;p.save(&project)?;},
        Commands::Render{project,output}=>render::render(&Project::load(&project)?,&project,&output)?,
        Commands::Preview{project,output,frame}=>render::preview(&Project::load(&project)?,&project,&output,frame)?,
    }
    Ok(())
}
