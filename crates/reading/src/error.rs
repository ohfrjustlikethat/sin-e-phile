//! Why a book did not open, or a page did not come, in words for the reader's page.

/// A file that is not opened at all.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Refusal {
    #[error("This file is not a book the app can read.")]
    NotABook,
    #[error("There is nothing to read in this file.")]
    Empty,
    #[error("This file is locked with a password. Unlock it with the program that made it, then open it here.")]
    Locked,
    /// Never opened, whatever the key is: DRM is not removed or worked around (ADR-0044).
    #[error("This book has DRM ({0}), so only the shop's own app can open it. The app never removes DRM.")]
    Drm(&'static str),
    #[error("This file is damaged and nothing in it could be read.")]
    Damaged,
    #[error("This is one part of an archive in several parts. Join them into one file first.")]
    InParts,
    #[error("This file unpacks to more than the app will hold.")]
    TooLarge,
    #[error("The file is not there any more.")]
    Gone,
    #[error("Windows did not let the app read this file.")]
    Unreadable,
}

/// A page that did not come. The others still do.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PageError {
    #[error("There is no such page.")]
    None,
    #[error("This page is damaged.")]
    Damaged,
    #[error("This page is packed in a way the app cannot open.")]
    Unsupported,
    #[error("This page is too large to show.")]
    TooLarge,
    #[error("The book was closed.")]
    Closed,
}

impl From<std::io::Error> for Refusal {
    fn from(e: std::io::Error) -> Self {
        match e.kind() {
            std::io::ErrorKind::NotFound => Self::Gone,
            _ => Self::Unreadable,
        }
    }
}
