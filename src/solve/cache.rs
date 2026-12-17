//! One previous generation per open source. Entries hold immutable meshes and
//! decoded maps. Always re-run the dependency graph, checks and contact pass.
use super::*;
use crate::{spec::Material, texture::Textures};

struct Maps {
    spec: Material,
    inputs: Vec<Vec<u8>>,
    maps: Arc<Textures>,
}

struct Batch {
    declaration: Part,
    parts: Vec<(String, Instance)>,
    warnings: Vec<String>,
    checks: Vec<Value>,
    joints: Vec<crate::diagnostics::Joint>,
}

#[derive(Default)]
pub struct CompileCache {
    silhouette: Option<crate::assembly::Silhouette>,
    settings: Option<(u8, usize, Option<usize>)>,
    batches: BTreeMap<String, Batch>,
    materials: BTreeMap<String, Maps>,
    baked: crate::bake::Cache,
    trees: crate::contact::Trees,
    reused: usize,
}

#[derive(Default)]
pub(super) struct Generation {
    pub(super) trees: crate::contact::Trees,
    old: BTreeMap<String, Batch>,
    new: BTreeMap<String, Batch>,
    clean: BTreeSet<String>,
    changed_maps: BTreeSet<String>,
    baked: crate::bake::Cache,
    reused: usize,
}

impl CompileCache {
    /// Count of instances whose welded mesh was reused by the last build.
    pub fn reused(&self) -> usize {
        self.reused
    }

    /// Count of floor bakes reused in the last successful generation.
    pub fn reused_bakes(&self) -> usize {
        self.baked.reused
    }

    pub fn compile(&mut self, asset: &Asset, lod: u8) -> Result<Scene> {
        let settings = (lod, asset.segments, asset.lightmap);
        let mut generation = Generation::default();
        let mut materials = BTreeMap::new();
        let mut textures = BTreeMap::new();
        for (name, m) in Compiler::active_materials(asset)? {
            let mut spec = m.clone();
            // Compare bytes, so even preserved file timestamps cannot hide an edit.
            let inputs = spec
                .maps()
                .into_iter()
                .filter_map(|s| s.as_ref())
                .chain(m.masks.iter().filter_map(|s| s.image.as_ref()))
                .chain(m.masks.iter().filter_map(|s| s.font.as_ref()))
                .map(|p| std::fs::read(p).map_err(|e| format!("{}: {e}", p.display())))
                .collect::<Result<Vec<_>>>()?;
            let maps = if let Some(old) = self.materials.get(name)
                && old.spec == *m
                && old.inputs == inputs
            {
                old.maps.clone()
            } else {
                generation.changed_maps.insert(name.to_owned());
                Arc::new(Textures::prepare(m).map_err(|e| format!("E020 material '{name}': {e}"))?)
            };
            materials.insert(
                name.to_owned(),
                Maps {
                    spec,
                    inputs,
                    maps: maps.clone(),
                },
            );
            textures.insert(name.to_owned(), maps);
        }
        let compiler = Compiler { asset, textures };
        if self.settings == Some(settings) && self.silhouette == asset.silhouette {
            generation.trees = std::mem::take(&mut self.trees);
            generation.old = std::mem::take(&mut self.batches);
            generation.baked = std::mem::take(&mut self.baked);
            generation.changed_maps.extend(
                self.materials
                    .keys()
                    .filter(|k| !materials.contains_key(*k))
                    .cloned(),
            );
        }
        let scene = compiler.assemble(lod, Some(&mut generation))?;
        self.silhouette = asset.silhouette;
        self.settings = Some(settings);
        self.materials = materials;
        self.trees = generation.trees;
        self.batches = generation.new;
        self.baked = generation.baked;
        self.reused = generation.reused;
        Ok(scene)
    }
}

impl Batch {
    // Only the blade bank and its mounts depend on these fields. Any
    // other difference (including shape, trim, frames or material) must
    // invalidate the entire panel. Failed matches discard the old batch.
    fn reuse(&mut self, p: &Part) -> Result<Option<Vec<usize>>> {
        if self.declaration == *p {
            return Ok(Some(vec![]));
        }
        if !matches!(p.form, Form::Panel { .. })
            || !self.warnings.is_empty()
            || p.split.is_some()
            || !p.returns.is_empty()
            || p.regions.iter().any(|r| r.gap.is_some())
        {
            return Ok(None);
        }
        let mut refresh = Vec::new();
        let mut stale = BTreeSet::new();
        for (i, (a, b)) in self
            .declaration
            .regions
            .iter_mut()
            .zip(&p.regions)
            .enumerate()
        {
            if a.louvers != b.louvers
                && let (Some(old), Some(new)) = (&mut a.louvers, &b.louvers)
            {
                stale.extend(old.ids(&a.name)?);
                old.clone_from(new);
                refresh.push(i);
            }
        }
        if refresh.is_empty() || self.declaration != *p {
            return Ok(None);
        }
        self.parts.retain(|(id, _)| !stale.contains(id));
        Ok(Some(refresh))
    }
}
impl Generation {
    pub(super) fn bake_inputs(&mut self) -> (&BTreeSet<String>, &mut crate::bake::Cache) {
        (&self.clean, &mut self.baked)
    }

    pub(super) fn insert(
        &mut self,
        scene: &mut Scene,
        p: &Part,
        refs: &[(&str, bool)],
        build: impl FnOnce(&mut Scene, &[usize]) -> Result<()>,
    ) -> Result<()> {
        // A seat checks both the explicit cover and the implicit floor.
        // A blend may reference a whole radial pattern by its base name.
        // Its members share a declaration and must all be unchanged.
        let inputs_clean = refs.iter().all(|&(name, group)| {
            if group {
                let sources = instances(scene, name);
                !sources.is_empty() && sources.iter().all(|(id, _)| self.clean.contains(*id))
            } else {
                self.clean.contains(name)
            }
        });
        let floor_clean = p.behind.as_ref().is_none_or(|m| {
            m.cover
                .strip_suffix("_cover")
                .is_some_and(|region| self.clean.contains(&format!("{region}_floor")))
        });
        let (w, c, j) = (scene.warnings.len(), scene.checks.len(), scene.joins.len());
        if let Some(mut batch) = self.old.remove(&p.id)
            && floor_clean
            && inputs_clean
            && !self.changed_maps.iter().any(|m| p.uses_material(m))
        {
            batch.declaration.source.clone_from(&p.source);
            // Moving a guide declaration changes its source link only.
            if let (Form::Patch(old), Form::Patch(new)) = (&mut batch.declaration.form, &p.form) {
                old.guide_origins.clone_from(&new.guide_origins);
            }
            if let Some(refresh) = batch.reuse(p)? {
                for (id, value) in &mut batch.parts {
                    value.source.clone_from(&p.source);
                    scene.triangles += value.mesh.triangles.len();
                    self.clean.insert(id.clone());
                    scene.parts.insert(id.clone(), value.clone());
                }
                require(scene.triangles <= 3_000_000, "scene exceeds 3M triangles")?;
                self.reused += batch.parts.len();
                scene.warnings.extend_from_slice(&batch.warnings);
                scene.checks.extend_from_slice(&batch.checks);
                scene.joins.extend_from_slice(&batch.joints);
                if !refresh.is_empty() {
                    build(scene, &refresh)?;
                    return self.save(scene, p, w, c, j);
                }
                self.new.insert(p.id.clone(), batch);
                return Ok(());
            }
        }
        build(scene, &[])?;
        self.save(scene, p, w, c, j)
    }
    fn save(&mut self, scene: &Scene, p: &Part, w: usize, c: usize, j: usize) -> Result<()> {
        let mut ids = p.generated_ids()?;
        if let Some(radial) = &p.radial {
            ids.extend((0..radial.count).map(|i| format!("{}[{i}]", p.id)));
        } else {
            ids.push(p.id.clone());
        }
        let parts = ids
            .into_iter()
            .filter_map(|id| Some((id.clone(), scene.parts.get(&id)?.clone())))
            .collect();
        self.new.insert(
            p.id.clone(),
            Batch {
                declaration: p.clone(),
                parts,
                warnings: scene.warnings[w..].to_vec(),
                checks: scene.checks[c..].to_vec(),
                joints: scene.joins[j..].to_vec(),
            },
        );
        Ok(())
    }
}
