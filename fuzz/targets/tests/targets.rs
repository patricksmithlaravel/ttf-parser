//! Checks that every fuzz target runs on fonts that are used as a corpus.

use ttf_parser_fuzz_targets as targets;

#[test]
fn run_on_test_fonts() {
    for entry in std::fs::read_dir("../../tests/fonts").unwrap() {
        let data = std::fs::read(entry.unwrap().path()).unwrap();
        for len in [data.len(), data.len() / 2, 12, 0] {
            let data = &data[..len.min(data.len())];
            targets::face(data);
            targets::outline(data);
            targets::color(data);
            targets::layout(data);
            targets::aat(data);
            targets::variations(data);
            targets::capi(data);
        }
    }
}
