//! Books on this PC (SPEC.md Phase 26). It opens a file and says what is in it: pages that are pictures, or words.

pub mod archive;
mod book;
pub mod clean;
pub mod cover;
pub mod desk;
pub mod epub;
mod error;
pub mod info;
pub mod mobi;
pub mod names;
pub mod pack;
pub mod pages;
pub mod panels;
#[cfg(windows)]
mod pdf;
pub mod picture;
pub mod words;

pub use book::{open, Book, Picture, PictureBook};
pub use error::{PageError, Refusal};
