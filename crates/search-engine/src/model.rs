//! Phase 22: the query model, held as memory allows. Loaded it costs about 60 MB (`crates/embedder/examples/hold.rs`),
//! a quarter of Tier 0's whole budget for an idle app (§2.3: 250 MB), and the app loaded it at launch and kept it.
//!
//! Now it is loaded when something first needs it and let go after `MODEL_IDLE` unused. Home needs it only for texts it
//! asks about again and again (the mood shelves' names, a profile's own words): their vectors are remembered in a small
//! file beside the model, under the model's identity, so a launch to Home loads nothing. Typed searches are never
//! written down.

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use sinephile_embedder::{EmbedError, Embedder};

/// How long an unused model is kept.
pub const MODEL_IDLE: Duration = Duration::from_secs(600);

/// Whether to let a model go: it is one loaded on demand (not the harnesses' always-loaded one), it is loaded, and it
/// has not been used for `MODEL_IDLE`.
pub fn let_go(on_demand: bool, loaded: bool, last_used: Option<Instant>, now: Instant) -> bool {
    on_demand && loaded && last_used.is_some_and(|t| now.saturating_duration_since(t) >= MODEL_IDLE)
}

pub struct QueryModel {
    /// The pinned model's files, for a model loaded on demand; `None` for one loaded for good.
    files: Option<(PathBuf, PathBuf)>,
    model: Option<Embedder>,
    last_used: Option<Instant>,
    remembered: HashMap<String, Vec<f32>>,
    store: Option<PathBuf>,
}

impl QueryModel {
    /// A model loaded for good: the harnesses' and the tests'.
    pub fn loaded(model: Embedder) -> Self {
        Self {
            files: None,
            model: Some(model),
            last_used: None,
            remembered: HashMap::new(),
            store: None,
        }
    }

    /// The pinned model, loaded when first needed; vectors of the texts Home asks about remembered in `store`.
    pub fn on_demand(model: PathBuf, tokenizer: PathBuf, store: Option<PathBuf>) -> Self {
        let remembered = store.as_deref().map(read_store).unwrap_or_default();
        Self {
            files: Some((model, tokenizer)),
            model: None,
            last_used: None,
            remembered,
            store,
        }
    }

    fn get(&mut self) -> Result<&mut Embedder, EmbedError> {
        self.last_used = Some(Instant::now());
        if self.model.is_none() {
            let (model, tokenizer) = self.files.as_ref().ok_or_else(|| {
                EmbedError::Inference(
                    "the query model was let go and cannot be loaded again".into(),
                )
            })?;
            self.model = Some(Embedder::pinned(model, tokenizer)?);
        }
        Ok(self.model.as_mut().expect("loaded above"))
    }

    /// Embed a typed query (loading the model if it is not loaded). Never remembered.
    pub fn embed_query(&mut self, text: &str) -> Result<Vec<f32>, EmbedError> {
        self.get()?.embed_query(text)
    }

    /// Embed a catalogue document (a title's own, for "More like this").
    pub fn embed_document(&mut self, text: &str) -> Result<Vec<f32>, EmbedError> {
        self.get()?.embed_document(text)
    }

    /// A query vector for a text the app asks about again and again (a mood's name, a profile's own words):
    /// remembered across launches, so asking again loads no model.
    pub fn remembered_query(&mut self, text: &str) -> Result<Vec<f32>, EmbedError> {
        if let Some(v) = self.remembered.get(text) {
            return Ok(v.clone());
        }
        let v = self.embed_query(text)?;
        self.remembered.insert(text.to_string(), v.clone());
        if let Some(store) = &self.store {
            write_store(store, &self.remembered);
        }
        Ok(v)
    }

    pub fn is_loaded(&self) -> bool {
        self.model.is_some()
    }

    /// The periodic look: let the model go when it has been unused for `MODEL_IDLE`. Returns whether it did.
    pub fn idle(&mut self, now: Instant) -> bool {
        let drop = let_go(
            self.files.is_some(),
            self.model.is_some(),
            self.last_used,
            now,
        );
        if drop {
            self.model = None;
        }
        drop
    }
}

/// The store: the model's identity on the first line, then one text and its vector per line, tab between.
fn read_store(path: &std::path::Path) -> HashMap<String, Vec<f32>> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return HashMap::new();
    };
    let mut lines = text.lines();
    if lines.next() != Some(sinephile_embedding::MODEL) {
        return HashMap::new();
    }
    lines
        .filter_map(|line| {
            let (text, vector) = line.split_once('\t')?;
            let v: Option<Vec<f32>> = vector.split(',').map(|x| x.parse().ok()).collect();
            Some((text.to_string(), v?))
        })
        .collect()
}

fn write_store(path: &std::path::Path, remembered: &HashMap<String, Vec<f32>>) {
    let mut out = String::from(sinephile_embedding::MODEL);
    out.push('\n');
    let mut texts: Vec<&String> = remembered.keys().collect();
    texts.sort();
    for text in texts {
        if text.contains(['\t', '\n']) {
            continue;
        }
        let v: Vec<String> = remembered[text].iter().map(f32::to_string).collect();
        out.push_str(&format!("{text}\t{}\n", v.join(",")));
    }
    let tmp = path.with_extension("tmp");
    if std::fs::write(&tmp, out).is_ok() {
        let _ = std::fs::rename(&tmp, path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_model_loaded_on_demand_and_unused_for_ten_minutes_is_let_go() {
        let t = Instant::now();
        let later = t + MODEL_IDLE;
        assert!(let_go(true, true, Some(t), later));
        assert!(
            !let_go(true, true, Some(t), later - Duration::from_secs(1)),
            "used within ten minutes"
        );
        assert!(
            !let_go(false, true, Some(t), later),
            "the harnesses' model stays"
        );
        assert!(!let_go(true, false, Some(t), later), "nothing loaded");
        assert!(!let_go(true, true, None, later), "loaded but never asked");
    }

    #[test]
    fn a_remembered_text_needs_no_model() {
        let dir = std::env::temp_dir().join(format!("sinephile-model-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let store = dir.join("query-vectors.tsv");
        std::fs::write(
            &store,
            format!(
                "{}\nSlow and beautiful\t0.5,-0.25,1\n",
                sinephile_embedding::MODEL
            ),
        )
        .unwrap();
        // Files that do not exist: any load fails, so an answer proves nothing was loaded.
        let mut m = QueryModel::on_demand(
            dir.join("none.onnx"),
            dir.join("none.json"),
            Some(store.clone()),
        );
        assert_eq!(
            m.remembered_query("Slow and beautiful").unwrap(),
            vec![0.5, -0.25, 1.0]
        );
        assert!(!m.is_loaded());
        assert!(
            m.remembered_query("Funny and kind").is_err(),
            "a text not remembered needs the model"
        );
        assert!(m.embed_query("films about grief").is_err());

        // Another model's vectors are not this one's.
        std::fs::write(&store, "another-model\nSlow and beautiful\t0.5,-0.25,1\n").unwrap();
        let mut other =
            QueryModel::on_demand(dir.join("none.onnx"), dir.join("none.json"), Some(store));
        assert!(other.remembered_query("Slow and beautiful").is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_store_is_written_back_as_it_was_read() {
        let dir = std::env::temp_dir().join(format!("sinephile-store-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let store = dir.join("query-vectors.tsv");
        let mut map = HashMap::new();
        map.insert("Funny and kind".to_string(), vec![0.125f32, -2.0]);
        map.insert("a tab\there".to_string(), vec![1.0f32]);
        write_store(&store, &map);
        let back = read_store(&store);
        assert_eq!(back.get("Funny and kind"), Some(&vec![0.125f32, -2.0]));
        assert!(
            !back.contains_key("a tab\there"),
            "a text that would break the line is not written"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
