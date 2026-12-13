//! An address that is itself an image file: the item has nothing but the address.

use super::address::Address;
use super::item::{Item, slugify};

const SLUG_LIMIT: usize = 48;

pub fn parse_direct(url: &str) -> Item {
    let address = Address::parse(url);
    let path = address.as_ref().map_or("", |address| address.path.as_str());
    let file = path.rsplit('/').next().unwrap_or("");
    let name = file.rsplit_once('.').map_or(file, |(stem, _)| stem);
    let host = address.as_ref().map(Address::host).unwrap_or_default();
    let host = host.strip_prefix("www.").unwrap_or(&host);
    let slug = slugify(&format!("{host}-{name}"), "image", SLUG_LIMIT);
    let mut item = Item::new("direct", slug, url.to_owned(), url.to_owned());
    item.title = name.to_owned();
    item
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn direct_item_is_named_after_host_and_file() {
        let item = parse_direct("https://www.example.invalid/a/Big_Lake.v2.jpg");
        assert_eq!(item.source, "direct");
        assert_eq!(item.slug, "example-invalid-big-lake-v2");
        assert_eq!(item.title, "Big_Lake.v2");
        assert_eq!(item.image_url, item.page_url);
    }
}
