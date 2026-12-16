//! Optional distribution files. Preview and live review always use the ordinary GLB.
use meshwright::Result;
use serde_json::Value;
use std::{env, fs, path::PathBuf, process::Command, time::SystemTime};

#[derive(Default)]
pub struct Options {
    pub meshopt: bool,
    pub ktx2: bool,
}

// gltfpack takes filenames. Keep incomplete files away from existing outputs,
// including when a later LOD fails or the installed codec lacks Basis support.
struct Stage(PathBuf);

impl Stage {
    fn new() -> Result<Self> {
        let nonce = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .map_err(|e| e.to_string())?
            .as_nanos();
        let path = env::temp_dir().join(format!("mw-pack-{}-{nonce}", std::process::id()));
        fs::create_dir(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(Self(path))
    }
}
impl Drop for Stage {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn document(glb: &[u8]) -> Result<Value> {
    let bad = "invalid GLB from gltfpack";
    let header = glb.get(..20).ok_or(bad)?;
    let len = |offset| u32::from_le_bytes(header[offset..offset + 4].try_into().unwrap()) as usize;
    if &header[..4] != b"glTF" || len(4) != 2 || len(8) != glb.len() || &header[16..] != b"JSON" {
        return Err(bad.into());
    }
    let json = glb[20..].get(..len(12)).ok_or(bad)?;
    serde_json::from_slice(json).map_err(|e| format!("{bad}: {e}"))
}

impl Options {
    pub fn encode(&self, source: &[u8]) -> Result<(Vec<u8>, Vec<String>)> {
        let stage = Stage::new()?;
        let input = stage.0.join("source.glb");
        let output = stage.0.join("output.glb");
        fs::write(&input, source).map_err(|e| format!("{}: {e}", input.display()))?;
        let exe = env::var_os("MW_GLTFPACK").unwrap_or_else(|| "gltfpack".into());
        let mut cmd = Command::new(exe);
        // Keep authored attributes, named nodes, metadata and animation timings.
        // No position quantization or simplification of small machined details.
        cmd.arg("-i")
            .arg(&input)
            .arg("-o")
            .arg(&output)
            .args(["-kn", "-km", "-ke", "-kv", "-af", "0", "-ac", "-noq"]);
        if self.meshopt {
            cmd.args(["-cc", "-ce", "ext"]);
        }
        if self.ktx2 {
            cmd.args(["-tc", "-tu", "normal,attrib", "-tj", "4"]);
        }
        let run = cmd.output().map_err(|e| format!(
            "could not launch gltfpack: {e}. Install native gltfpack or set MW_GLTFPACK. See ./mw guide export"
        ))?;
        let log = String::from_utf8_lossy(&run.stderr);
        if !run.status.success() {
            return Err(format!("gltfpack {}: {}", run.status, log.trim()));
        }
        let bytes = fs::read(output).map_err(|e| format!("gltfpack output: {e}. {log}"))?;
        let doc = document(&bytes)?;
        let required = doc["extensionsRequired"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|s| s.as_str().map(str::to_owned))
            .collect::<Vec<_>>();
        let has = |extension| required.iter().any(|e| e == extension);
        if self.meshopt && !has("EXT_meshopt_compression") {
            return Err(format!("gltfpack did not compress geometry. {log}"));
        }
        if self.ktx2
            && document(source)?["images"].is_array()
            && (!has("KHR_texture_basisu")
                || doc["images"].as_array().is_none_or(|images| {
                    images.is_empty() || images.iter().any(|i| i["mimeType"] != "image/ktx2")
                }))
        {
            return Err(format!(
                "gltfpack did not convert every image. Use a native build with Basis Universal. {log}"
            ));
        }
        Ok((bytes, required))
    }
}
