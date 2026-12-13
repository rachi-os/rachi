//! The pure parsers of the sources: an address or a page or an API answer in, an [`Item`] out. No
//! network and no files here; [`crate::Http`] fetches, these read.

pub mod address;
pub mod classify;
pub mod direct;
pub mod item;
pub mod keys;
pub mod page_scan;
pub mod pexels;
pub mod pinterest;
pub mod wallhaven;
pub mod zastavok;

pub use classify::{SourceKind, classify_url};
pub use direct::parse_direct;
pub use item::{Item, not_found, slugify};
pub use keys::{item_key, normalise_url, url_key};
pub use pexels::{
    PEXELS_API, PEXELS_KEY_VARIABLE, PEXELS_LICENCE, PexelsKey, parse_pexels_photo,
    parse_pexels_search, pexels_photo_url, pexels_search_url,
};
pub use pinterest::parse_pinterest;
pub use wallhaven::{
    WALLHAVEN_API, WallhavenSearch, parse_wallhaven_search, parse_wallhaven_wallpaper,
    wallhaven_detail_url,
};
pub use zastavok::{ListingPage, parse_zastavok, parse_zastavok_listing, zastavok_slug};
