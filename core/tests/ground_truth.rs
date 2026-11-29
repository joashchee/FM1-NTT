//! Ground truth from the permissive firmwares (ROADMAP 5f, docs/PORTING-UI.md): the five bundled haunted-fm1 firmwares are MIT and their source was read, so what
//! the source declares (each one's `EN_PARAMS` in `dsp/engine.c`, UNTRUE STEP's page and lane names in `app.c`, at the built-from commit b7485a1) must be what the
//! extractor finds in the binary: the parameter table, row for row, and the name lists.

use fm1ntt::extract::{app_image, find_name_lists, find_param_tables, APP_BASE};

const DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../bundled-firmware/haunted-fm1/");

fn app(name: &str) -> Vec<u8> {
    app_image(&std::fs::read(format!("{DIR}{name}-0.1.fwsc")).expect("bundled")).unwrap()
}

/// (firmware, the first rows of its EN_PARAMS as the source writes them: name, lo, hi, def; hi is -1 where the source writes a count, and a def from an enum is its value)
const SOURCE: [(&str, [(&str, i16, i16, i16); 4]); 5] = [
    ("untrue", [("Groove", 0, -1, 0), ("Kit", 0, -1, 0), ("Shuffle", -50, 50, 0), ("Loose", 0, 100, 30)]),
    ("worntape", [("Medium", 0, -1, 0), ("Instrument", 0, -1, 0), ("Age", 0, 64, 0), ("Erosion", 0, 100, 30)]),
    ("halflight", [("Climate", 0, -1, 1), ("Voice", 0, -1, 0), ("Pressure", -50, 50, 0), ("Breath", 3, 120, 20)]),
    ("midnight", [("Shape", 0, -1, 4), ("City", 0, -1, 0), ("Station", 0, 15, 0), ("Minutes", 4, 30, 12)]),
    ("voicemail", [("Singer", 0, -1, 2), ("Book", 0, -1, 0), ("Pitch", -24, 12, 0), ("Fragment", 0, 100, 20)]),
];

#[test]
fn each_firmware_s_parameter_table_is_found_as_its_source_declares_it() {
    for (fw, rows) in SOURCE {
        let img = app(fw);
        let tables = find_param_tables(&img, 8);
        let t = tables.iter().find(|t| t.rows[0].name == rows[0].0).unwrap_or_else(|| panic!("{fw}: no table starting {:?} in {:?}", rows[0].0, tables.iter().map(|t| &t.rows[0].name).collect::<Vec<_>>()));
        assert_eq!(tables.len(), 1, "{fw}: one table, the engine's");
        assert!(t.rows.len() >= 20, "{fw}: {} rows", t.rows.len());
        for (k, &(name, lo, hi, def)) in rows.iter().enumerate() {
            let r = &t.rows[k];
            assert_eq!((r.name.as_str(), r.lo, r.def), (name, lo, def), "{fw} row {k}");
            if hi >= 0 {
                assert_eq!(r.hi, hi, "{fw} {name}");
                assert!(r.values.is_empty(), "{fw} {name}: a number");
            } else {
                assert_eq!(r.values.len(), (r.hi - r.lo + 1) as usize, "{fw} {name}: a name for each value");
            }
        }
        assert!(t.offset.is_multiple_of(4));
    }
}

#[test]
fn untrue_step_s_pages_and_lanes_are_name_lists() {
    let img = app("untrue");
    let lists = find_name_lists(&img, 5);
    let has = |want: &[&str]| lists.iter().any(|(_, l)| l.len() >= want.len() && l.iter().zip(want).all(|(a, b)| a == b));
    assert!(has(&["Groove", "Decay", "Drag", "Events", "Pad", "Sub", "Leave", "Key", "Kit"]), "VIEW_NAME");
    assert!(has(&["KICK", "SNARE", "HAT", "FOLEY", "SUB", "PAD"]), "LANE_NAME");
    // the parameter table's Groove row names its values from a list the extractor reads through the pointer
    let t = &find_param_tables(&img, 8)[0];
    assert!(t.rows[0].values.len() >= 2 && t.rows[0].values.iter().all(|v| !v.is_empty()));
    assert!(APP_BASE == 0x0200_0000);
}

#[test]
fn the_scanners_are_safe_on_garbage() {
    let mut x = 0x1234_5678u32;
    let mut junk = vec![0u8; 1 << 16];
    for b in junk.iter_mut() {
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        *b = x as u8;
    }
    let _ = find_param_tables(&junk, 1);
    let _ = find_name_lists(&junk, 2);
    assert!(find_param_tables(&[], 1).is_empty() && find_name_lists(&[0; 3], 2).is_empty());
    // pointers to themselves and past the end: no panic, no endless run
    let mut loopy = Vec::new();
    for k in 0..256u32 {
        loopy.extend_from_slice(&(APP_BASE + k * 4).to_le_bytes());
    }
    loopy.extend_from_slice(&(APP_BASE + 0x00ff_ffff).to_le_bytes());
    assert!(find_param_tables(&loopy, 1).len() <= fm1ntt::extract::MAX_TABLES);
    let _ = find_name_lists(&loopy, 2);
}
