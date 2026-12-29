#[path = "../../kit/tests/catalog.rs"]
mod catalog;

#[test]
fn turkish_catalog_is_complete() {
    catalog::check(
        env!("CARGO_MANIFEST_DIR"),
        include_str!("../lang/tr/LC_MESSAGES/mobil-center.po"),
    );
}
