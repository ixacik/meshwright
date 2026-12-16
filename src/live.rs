//! Private stdio protocol for one watched file. A JSON line with the exact
//! byte length precedes each binary frame, including zero-length error replies.
use meshwright::{CompileCache, EvaluationCache, export, parse_cached};
use serde_json::json;
use std::{
    io::{self, BufRead, Write},
    path::Path,
};

pub fn watch(file: &Path) -> io::Result<()> {
    let mut cache = CompileCache::default();
    let mut expressions = EvaluationCache::default();
    let mut encoder = export::LiveEncoder::default();
    let mut out = io::stdout().lock();
    for line in io::stdin().lock().lines() {
        let line = line?;
        let mut deps = vec![];
        let mut warnings = vec![];
        let mut seams = vec![];
        let mut sculpts = vec![];
        let start = std::time::Instant::now();
        let mut stages = serde_json::Value::Null;
        let result = line
            .parse::<u8>()
            .map_err(|_| "Expected a LOD".to_string())
            .and_then(|lod| {
                let asset = parse_cached(file, &mut deps, Some(&mut expressions))?;
                let evaluated = start.elapsed();
                let scene = cache.compile(&asset, lod)?;
                warnings = scene.warnings.iter().take(32).cloned().collect();
                seams = scene.seams();
                sculpts = scene.sculpts();
                let solved=start.elapsed();
                let bytes=encoder.frame(&asset, &scene)?;
                let encoded=start.elapsed();
                stages=json!({"evaluate":evaluated.as_micros(),"solve":(solved-evaluated).as_micros(),"encode":(encoded-solved).as_micros()});
                Ok(bytes)
            });
        writeln!(
            out,
            "{}",
            json!({
                "stages_us":stages,"dependencies":deps,"reused_expressions":expressions.hits(),"error":result.as_ref().err(),
                "bytes":result.as_ref().map_or(0,Vec::len),"reused":cache.reused(),
                "warnings":warnings,"sculpts":sculpts,"seams":seams,"bakes":cache.reused_bakes()
            })
        )?;
        if let Ok(bytes) = result {
            out.write_all(&bytes)?;
        }
        out.flush()?;
    }
    Ok(())
}
