use std::{
    fs,
    path::{Path, PathBuf},
};
fn files(dir: &Path, out: &mut Vec<PathBuf>) {
    for item in fs::read_dir(dir).unwrap() {
        let path = item.unwrap().path();
        if path.is_dir() {
            if path.file_name().is_some_and(|n| n != "raw") {
                files(&path, out);
            }
        } else if path.extension().is_some_and(|e| e == "jsonl") {
            out.push(path);
        }
    }
}
#[test]
fn resumed_fixtures_equal_full_at_line_boundaries_and_byte_splits() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures");
    let root = root.as_path();
    let mut paths = Vec::new();
    files(root, &mut paths);
    paths.retain(|p| {
        p.strip_prefix(root)
            .unwrap()
            .components()
            .any(|part| part.as_os_str() == ".claude")
    });
    assert!(!paths.is_empty());
    for path in paths {
        let subagent = path
            .parent()
            .and_then(Path::file_name)
            .is_some_and(|n| n == "subagents");
        let bytes = fs::read(&path).unwrap();
        let expected =
            serde_json::to_value(multi_link_claude::parse_file(root, &path, subagent).unwrap())
                .unwrap();
        for size in [0, 1, 7, 97, 4093] {
            let mut parser = multi_link_claude::Parser::new(root, &path, subagent);
            if size == 0 {
                for line in bytes.split_inclusive(|b| *b == b'\n') {
                    parser.feed(line).unwrap();
                    let _ = parser.result();
                }
            } else {
                for chunk in bytes.chunks(size) {
                    parser.feed(chunk).unwrap();
                }
            }
            assert_eq!(
                serde_json::to_value(parser.result()).unwrap(),
                expected,
                "{} chunk={size}",
                path.display()
            );
        }
    }
}
#[test]
fn utf8_and_partial_line_are_preserved() {
    let root = Path::new(".");
    let path = root.join("unicode.jsonl");
    let bytes = concat!(r#"{"type":"future","text":"é🦀"}"#, "\n").as_bytes();
    let mut whole = multi_link_claude::Parser::new(root, &path, false);
    whole.feed(bytes).unwrap();
    assert_eq!(
        whole.result().skipped[0].reason,
        multi_link_model::SkipReason::UnknownType
    );
    let expected = serde_json::to_value(whole.result()).unwrap();
    for split in 0..=bytes.len() {
        let mut parser = multi_link_claude::Parser::new(root, &path, false);
        parser.feed(&bytes[..split]).unwrap();
        let _ = parser.result();
        parser.feed(&bytes[split..]).unwrap();
        assert_eq!(
            serde_json::to_value(parser.result()).unwrap(),
            expected,
            "split={split}"
        );
    }
}
