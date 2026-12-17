//! Foreign `.syx` files from the shared test corpus (`../ansiapps-corpus/syx/`, local only, never copied here) go through the DX7 `.syx` reader:
//! neither is a DX7 dump, so the reader must refuse them cleanly (no voices, no panic). A file that is absent is skipped, and a file whose SHA-256 is not
//! the one in the corpus's `manifest.tsv` is not trusted (the test says so and skips it).

use fm1ntt::fm6::parse_syx;
use fm1ntt::package::sha256;
use std::path::PathBuf;

fn corpus() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../ansiapps-corpus")
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// The file's bytes when it exists and matches the manifest's hash; `None` (with a note) otherwise.
fn trusted(rel: &str) -> Option<Vec<u8>> {
    let root = corpus();
    let bytes = std::fs::read(root.join(rel)).ok()?;
    let manifest = std::fs::read_to_string(root.join("manifest.tsv")).ok()?;
    let want = manifest.lines().find(|l| l.split('\t').next() == Some(rel)).and_then(|l| l.split('\t').nth(5))?;
    if hex(&sha256(&bytes)) != want {
        eprintln!("skipped {rel}: its SHA-256 is not the manifest's");
        return None;
    }
    Some(bytes)
}

#[test]
fn foreign_syx_files_are_refused_cleanly() {
    for rel in ["syx/SidStation_Presets_r1.syx", "syx/init.syx"] {
        match trusted(rel) {
            Some(b) => assert!(parse_syx(&b).is_empty(), "{rel} is not a DX7 dump and gave voices"),
            None => eprintln!("skipped {rel}: not in the corpus"),
        }
    }
}
