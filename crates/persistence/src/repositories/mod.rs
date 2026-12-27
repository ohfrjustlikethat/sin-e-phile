//! The repository layer.
//!
//! `SPEC.md` Phase 3: "Repository-pattern access layer — no raw SQL outside
//! `persistence/`." Every statement in the application is in one of these
//! modules, and `tools/guard` enforces that none appears under `src-tauri/`.

pub mod anime;
pub mod artwork;
pub mod availability;
pub mod backfill;
pub mod browse;
pub mod catalogue;
pub mod credentials;
pub mod discovery;
pub mod downloads;
pub mod episodes;
pub mod library;
pub mod lists;
pub mod live;
pub mod meaning;
pub mod media;
pub mod neighbours;
pub mod playable;
pub mod profiles;
pub mod regions;
pub mod search;
pub mod segments;
pub mod sources;
pub mod subtitles;
pub mod sync;
pub mod works;

pub use anime::{AnimeEntry, AnimeRepository, ListedAnime, MarkedAnime, Unmet};
pub use artwork::{Address, ArtworkRepository};
pub use availability::{Answer, AvailabilityRepository};
pub use backfill::{BackfillRepository, BackfilledRow};
pub use browse::{BrowseRepository, BrowseRows, BrowseTitle, BROWSE_VOTES};
pub use catalogue::{
    CatalogueRepository, PendingArticle, Readiness, StepProgress, WikipediaRepository, CORE_TIER,
    MIN_SYNOPSIS,
};
pub use credentials::{CredentialRepository, TmdbAccess};
pub use discovery::{DiscoveryRepository, Happened};
pub use downloads::{Download, DownloadRepository, DownloadState, NewDownload};
pub use episodes::{EpisodeRepository, EpisodeRow, RunEpisode};
pub use library::{
    AcceptedFile, Candidate, CandidateFacts, FileMatch, LibraryFolder, LibraryRepository,
    LocalFile, MatchMethod, NewLocalFile, Probe, Upserted,
};
pub use lists::{ListEntry, ListRef, ListRepository, ListSummary, TOP_PRIORITY};
pub use live::LiveRepository;
pub use meaning::{Awaiting, MeaningCounts, MeaningRepository, Retry};
pub use media::{
    Appearance, CardFacts, Credit, Facts, MediaRepository, KIDS_EXCLUDED_GENRES, KIDS_GENRES,
    RISING_KEY,
};
pub use neighbours::{NeighbourRepository, NeighbourSource};
pub use playable::PlayableRepository;
pub use profiles::{KeptShow, NewProfile, Profile, ProfileRepository, Viewing, WatchScope};
pub use regions::{RegionCounts, RegionRepository, Regions};
pub use search::{Hit, HitDetail, MatchReason, SearchRepository};
pub use segments::{
    LocalTitle, SegmentRead, SegmentRepository, SegmentRow, SeriesPlayback, SkipHabit,
};
pub use sources::{
    AddonRow, BackendRow, DirectLinkRepository, DirectLinkRow, Sample, SourceRepository,
};
pub use subtitles::{CachedSubtitle, QuotaDay, SubtitleRepository};
pub use sync::{Conflict, Link, Queued, SyncRepository, SyncState, Unplaced};
pub use works::{
    in_order, LastRead, Maker, NewWork, Numbers, Pair, Part, PartFile, Place, Shelved, Work,
    WorkNames, WorkRepository, FETCHED, MAKERS_FROM,
};
