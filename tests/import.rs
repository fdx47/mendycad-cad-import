use serde_json::{json, Value};
use std::{fs, io::Write, path::PathBuf, process::{Command, Stdio}};

/// The stand-in for a converter is the system's own command line.
struct Place(PathBuf);

const OK: &str = "ISO-10303-21;";

impl Place {
    fn new(name: &str) -> Self {
        let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
        let _ = fs::remove_dir_all(&d);
        for s in ["plugin", "keep", "work dir é"] { fs::create_dir_all(d.join(s)).unwrap(); }
        fs::write(d.join("good.step"), OK).unwrap();
        fs::write(d.join("junk.step"), "junk").unwrap();
        Place(d)
    }
    fn set(&self, place: &str, v: Value) { fs::write(self.0.join(place).join("converters.json"), v.to_string()).unwrap(); }
    fn copy(&self, what: &str) -> Value { json!(["{sh}", "-c", "cp \"$0\" \"$1\"", self.0.join(what), "{output}"]) }
    fn open(&self, file: &str) -> Value {
        let r = json!({"command": "x", "action": "import", "input": self.0.join(file), "work_dir": self.0.join("work dir é"),
            "plugin_dir": self.0.join("plugin"), "keep_dir": self.0.join("keep")});
        let mut c = Command::new(env!("CARGO_BIN_EXE_cad-import")).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        writeln!(c.stdin.take().unwrap(), "{r}").unwrap();
        let out = String::from_utf8(c.wait_with_output().unwrap().stdout).unwrap();
        serde_json::from_str(out.lines().last().unwrap()).unwrap()
    }
}

fn sh() -> Value { json!(["sh", "%ProgramFiles%/Git/usr/bin/sh.exe"]) }
fn step(v: &Value) -> String { fs::read_to_string(v["files"][0].as_str().unwrap_or_else(|| panic!("{v}"))).unwrap() }
fn error(v: &Value) -> String { v["error"].as_str().unwrap_or_else(|| panic!("{v}")).to_string() }

#[test]
fn the_users_file_goes_over_the_plugins() {
    let p = Place::new("over");
    p.set("plugin", json!({"programs": {"sh": "no-such-program"}, "formats": {"a": [[p.copy("good.step")]], "b": "a"}}));
    let e = error(&p.open("peça ü 1.A"));
    assert!(e.contains("sh") && e.contains("keep"), "{e}");
    p.set("keep", json!({"programs": {"sh": sh()}}));
    assert_eq!(step(&p.open("peça ü 1.A")), OK);
    assert_eq!(step(&p.open("x.b")), OK);
    assert!(error(&p.open("x.c")).contains(".c files"));
}

#[test]
fn the_next_way_is_tried_and_old_results_are_not_given() {
    let p = Place::new("next");
    let fail = json!(["{sh}", "-c", "echo unsupported surface; exit 3"]);
    p.set("plugin", json!({"programs": {"sh": sh()}, "formats": {
        "a": [[["{gone}"]], [fail], [p.copy("junk.step")], [p.copy("good.step")]],
        "b": [[p.copy("good.step"), fail]],
        "c": [[p.copy("junk.step")]],
        "d": [[["{sh}", "-c", "exec sleep 6"]]]}, "timeout_s": 2}));
    assert_eq!(step(&p.open("x.a")), OK);
    assert!(error(&p.open("x.b")).contains("unsupported surface"));
    assert!(error(&p.open("x.c")).contains("no STEP file"));
    assert!(error(&p.open("x.d")).contains("2 seconds"));
    p.set("keep", json!("{"));
    fs::write(p.0.join("keep/converters.json"), "{").unwrap();
    assert!(error(&p.open("x.a")).contains("cannot be read"));
}

#[test]
fn parts_that_were_left_out_are_told() {
    let p = Place::new("notes");
    let copy = |say: &str| json!(["{sh}", "-c", format!("echo '{say}'; cp \"$0\" \"$1\""), p.0.join("good.step"), "{output}"]);
    p.set("plugin", json!({"programs": {"sh": sh()}, "notes": [": missing"], "formats": {
        "a": [[copy("  screw.sldprt: missing (not found)")]],
        "b": [[copy("2 part files (2 imported, 0 missing)")]]}}));
    let m = p.open("x.a")["message"].to_string();
    assert!(m.contains("NOT COMPLETE") && m.contains("screw.sldprt"), "{m}");
    assert!(!p.open("x.b")["message"].to_string().contains("NOT COMPLETE"));
}

#[test]
fn the_plugins_own_file_is_sound() {
    let v: Value = serde_json::from_str(include_str!("../converters.json")).unwrap();
    let formats = v["formats"].as_object().unwrap();
    for (k, f) in formats {
        let ways = f.as_str().map_or(f, |s| &formats[s]).as_array().unwrap_or_else(|| panic!("{k}"));
        for step in ways.iter().flat_map(|w| w.as_array().unwrap()) {
            let name = step[0].as_str().unwrap().trim_matches(['{', '}']);
            assert!(v["programs"][name].is_array(), "{k}: {name}");
        }
        assert!(ways.iter().all(|w| w.as_array().unwrap().last().unwrap().to_string().contains("{output}")), "{k}");
    }
    let m: Value = serde_json::from_str(include_str!("../plugin.json")).unwrap();
    for e in m["formats"].as_array().unwrap().iter().flat_map(|f| f["extensions"].as_array().unwrap()) {
        assert!(formats.contains_key(e.as_str().unwrap()), "{e}");
    }
}
