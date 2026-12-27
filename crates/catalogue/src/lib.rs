//! Offline dataset ingestion (`SPEC.md` §7, Phase 4).
//!
//! Everything here is resumable, because `SPEC.md` Phase 4 requires it as an exit
//! criterion and because an ingestion that must run to completion in one go is one
//! that never completes on a laptop that sleeps.
//!
//! The resumability lives in [`job`], and is built on one rule: a checkpoint commits
//! in the same transaction as the work it describes.

pub mod akas;
pub mod anime;
pub mod assets;
pub mod bootstrap;
pub mod credits;
pub mod current;
pub mod download;
pub mod embed;
pub mod episodes;
pub mod episodes_load;
pub mod freshness;
pub mod imdb;
pub mod index;
pub mod job;
pub mod live;
pub mod load;
pub mod matching;
pub mod meaning;
pub mod measure;
pub mod movielens;
pub mod neighbours;
pub mod normalise;
pub mod now;
pub mod refresh;
pub mod regions;
pub mod repair;
pub mod search_index;
pub mod tsv;
pub mod verify;
pub mod wikipedia;
pub mod works;

pub use download::{Downloaded, Downloader, Progress};
pub use job::{Batch, Job, JobError, StepOutcome, StepProgress, StepStatus};
pub use tsv::{Row, TsvReader};
