//! Deterministic asset compilation and feedback for procedural models.
mod adaptive;
pub mod appearance;
pub mod articulation;
pub mod assembly;
mod bake;
pub mod blend;
pub mod bridge;
pub mod camera;
mod contact;
pub mod diagnostics;
pub mod export;
pub mod field;
mod fitting;
mod geometry;
pub mod indexed;
pub mod masks;
pub mod matching;
mod mesh;
pub mod modifiers;
pub mod openings;
mod panel;
pub mod patch;
pub mod plate;
pub mod printing;
pub mod profiles;
pub mod regions;
pub mod render;
pub use render::review;
pub mod seating;
mod solve;
pub mod spec;
pub mod warnings;
pub mod world;
pub use mesh::Mesh;
pub use solve::{CompileCache, Compiler, Frame, Instance, Scene, compile};
pub type Result<T> = std::result::Result<T, String>;

pub fn parse(input: &str) -> Result<spec::Asset> {
    language::parse(input, None)
}
mod language;
pub use language::EvaluationCache;
pub use language::provenance::{Trace, parse_for_pick, parse_for_pick_cached};
pub use language::signatures;
pub mod team;
mod texture;
mod uv;
pub fn parse_file(path: impl AsRef<std::path::Path>) -> Result<spec::Asset> {
    let path = path.as_ref();
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    language::parse(&text, Some(path))
}

/// Record attempted includes as well as textures so missing files can be fixed live.
pub fn parse_tracked(
    path: &std::path::Path,
    deps: &mut Vec<std::path::PathBuf>,
) -> Result<spec::Asset> {
    parse_cached(path, deps, None)
}

/// Reuse unchanged numerical design expressions while tracking all live inputs.
pub fn parse_cached(
    path: &std::path::Path,
    deps: &mut Vec<std::path::PathBuf>,
    cache: Option<&mut EvaluationCache>,
) -> Result<spec::Asset> {
    deps.push(path.to_owned());
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut asset = language::parse_incremental(&text, Some(path), deps, cache)?;
    for m in asset.materials.values_mut() {
        deps.extend(m.maps().into_iter().filter_map(|p| p.clone()));
        deps.extend(m.masks.iter().filter_map(|mask| mask.image.clone()));
        deps.extend(m.masks.iter().filter_map(|mask| mask.font.clone()));
    }
    Ok(asset)
}

/// Surface proximity within 50 micrometres, including crossing surfaces.
/// Does not detect a closed solid entirely contained inside another.
pub fn surfaces_touch(a: &Instance, b: &Instance) -> bool {
    contact::witness(a, b).is_some()
}
pub fn construction_refs(part: &spec::Part) -> Vec<&str> {
    solve::dependencies(part)
}
