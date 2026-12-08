//! Per-folder organization metadata. Does not store Google tokens or cloud photos.
use anyhow::{Context,Result};
use serde::{Serialize,Deserialize};
use sha2::{Sha256,Digest};
use std::{collections::{BTreeMap,HashSet},path::{Path,PathBuf}};
#[derive(Default,Deserialize)]
pub struct Catalog { #[serde(default)] pub favorites:HashSet<String>, #[serde(default)] pub albums:BTreeMap<String,HashSet<String>> }
#[derive(Serialize)]
struct CatalogRef<'a>{favorites:&'a HashSet<String>,albums:&'a BTreeMap<String,HashSet<String>>}
fn location(root:&Path)->Result<PathBuf>{
    let data=std::env::var_os("LOCALAPPDATA").or_else(||std::env::var_os("XDG_DATA_HOME")).or_else(||std::env::var_os("HOME").map(|h|PathBuf::from(h).join(".local/share").into_os_string())).context("Pasta de dados não encontrada")?;
    let normalized=root.canonicalize().unwrap_or_else(|_|root.to_owned());
    let hash=Sha256::digest(normalized.to_string_lossy().as_bytes());let key=format!("{hash:x}");
    Ok(PathBuf::from(data).join("GooglePhotosNative").join("catalogs").join(format!("{key}.json")))
}
pub fn load(root:&Path)->Result<Catalog>{let p=location(root)?;match std::fs::read(p){Ok(raw)=>Ok(serde_json::from_slice(&raw)?),Err(e) if e.kind()==std::io::ErrorKind::NotFound=>Ok(Catalog::default()),Err(e)=>Err(e.into())}}
pub fn save(root:&Path,favorites:&HashSet<String>,albums:&BTreeMap<String,HashSet<String>>)->Result<()>{let p=location(root)?;if let Some(parent)=p.parent(){std::fs::create_dir_all(parent)?;}let raw=serde_json::to_vec(&CatalogRef{favorites,albums})?;std::fs::write(p,raw)?;Ok(())}
