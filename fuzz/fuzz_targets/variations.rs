#![no_main]

libfuzzer_sys::fuzz_target!(|data: &[u8]| ttf_parser_fuzz_targets::variations(data));
