//! Opens files of other CAD programs in Mendy CAD: runs a program that can read
//! them, and hands over the STEP file it wrote.
//!
//! Nothing about a program is built in. `converters.json` tells where each is and
//! how it is called. The user's own, in `keep_dir`, goes over the plugin's, key by
//! key, and an update of the plugin never touches it.

use serde_json::{json, Map, Value};
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

fn main() {
    let mut line = String::new();
    let answer = std::io::stdin()
        .read_line(&mut line)
        .map_err(|e| e.to_string())
        .and_then(|_| serde_json::from_str::<Value>(&line).map_err(|e| e.to_string()))
        .and_then(|r| import(&r))
        .unwrap_or_else(|e| json!({ "error": e }));
    println!("{answer}");
}

struct Converters {
    programs: Map<String, Value>,
    formats: Map<String, Value>,
    limit: Duration,
    /// What a line of a program has in it when a part was left out.
    notes: Vec<String>,
}

impl Converters {
    fn load(plugin: Option<&Path>, keep: Option<&Path>) -> Result<Self, String> {
        let mut c = Converters { programs: Map::new(), formats: Map::new(), limit: Duration::from_secs(300), notes: Vec::new() };
        for dir in [plugin, keep].into_iter().flatten() {
            let file = dir.join("converters.json");
            if !file.exists() {
                continue;
            }
            let v: Value = fs::read_to_string(&file)
                .map_err(|e| e.to_string())
                .and_then(|t| serde_json::from_str(t.trim_start_matches('\u{feff}')).map_err(|e| e.to_string()))
                .map_err(|e| format!("{} cannot be read: {e}", file.display()))?;
            for (from, to) in [("programs", &mut c.programs), ("formats", &mut c.formats)] {
                to.extend(v[from].as_object().cloned().unwrap_or_default());
            }
            if let Some(s) = v["timeout_s"].as_u64() {
                c.limit = Duration::from_secs(s);
            }
            if let Some(n) = v["notes"].as_array() {
                c.notes = n.iter().filter_map(|n| n.as_str().map(String::from)).collect();
            }
        }
        Ok(c)
    }

    /// The ways to convert a kind of file, best first. A name stands for another kind's.
    fn ways(&self, ext: &str) -> Option<&Vec<Value>> {
        let v = self.formats.get(ext)?;
        match v.as_str() {
            Some(same) => self.formats.get(same)?.as_array(),
            None => v.as_array(),
        }
    }

    /// Where a program is: the first of its places that has it.
    fn program(&self, name: &str) -> Option<PathBuf> {
        let v = self.programs.get(name)?;
        let one = v.as_str().into_iter();
        let many = v.as_array().into_iter().flatten().filter_map(|p| p.as_str());
        one.chain(many).find_map(locate)
    }
}

/// `%NAME%` as the system has it; none if it does not.
fn expand(text: &str) -> Option<String> {
    let mut out = String::new();
    for (i, part) in text.split('%').enumerate() {
        if i % 2 == 0 { out += part } else { out += &std::env::var(part).ok()? }
    }
    Some(out)
}

/// A program by its name on the PATH, or by a path in which each folder may
/// have a `*`: of those that match, the one with the highest version.
fn locate(place: &str) -> Option<PathBuf> {
    let place = expand(place)?.replace('\\', "/");
    if !place.contains('/') {
        let exe = if cfg!(windows) && !place.ends_with(".exe") { format!("{place}.exe") } else { place };
        return std::env::split_paths(&std::env::var_os("PATH")?).map(|d| d.join(&exe)).find(|p| p.is_file());
    }
    let mut found = vec![PathBuf::new()];
    for (i, part) in place.split('/').enumerate() {
        let Some((before, after)) = part.split_once('*') else {
            // "C:" alone is not the top of the drive.
            let part = if part.is_empty() && i == 0 || part.ends_with(':') { format!("{part}/") } else { part.to_string() };
            found.iter_mut().for_each(|p| p.push(&part));
            continue;
        };
        let fits = |n: &str| n.len() >= part.len() - 1 && n.to_lowercase().starts_with(&before.to_lowercase()) && n.to_lowercase().ends_with(&after.to_lowercase());
        found = found.iter().flat_map(|p| fs::read_dir(p).into_iter().flatten().flatten()).filter(|e| fits(&e.file_name().to_string_lossy())).map(|e| e.path()).collect();
    }
    found.into_iter().filter(|p| p.is_file()).max_by_key(|p| numbers(&p.to_string_lossy()))
}

/// The numbers in a path, so that 0.100 comes after 0.99.
fn numbers(path: &str) -> Vec<u64> {
    path.split(|c: char| !c.is_ascii_digit()).filter_map(|n| n.parse().ok()).collect()
}

fn import(request: &Value) -> Result<Value, String> {
    if request["action"] != "import" {
        return Err("This plugin only opens files.".into());
    }
    let text = |k: &str| request[k].as_str().filter(|s| !s.is_empty()).map(PathBuf::from);
    let input = text("input").ok_or("No file was given.")?;
    let work = text("work_dir").ok_or("No working folder was given.")?;
    let (plugin, keep) = (text("plugin_dir"), text("keep_dir"));
    let all = Converters::load(plugin.as_deref(), keep.as_deref())?;

    let ext = input.extension().unwrap_or_default().to_string_lossy().to_lowercase();
    let stem = input.file_stem().unwrap_or_default().to_string_lossy().to_string();
    let ways = all.ways(&ext).ok_or_else(|| format!("converters.json does not tell how to open .{ext} files."))?;
    let output = work.join(format!("{stem}.step"));
    let temp = work.join("converted.mitcad");

    let (mut missing, mut failed) = (Vec::new(), Vec::new());
    for way in ways {
        let steps: Vec<Vec<&str>> = way.as_array().into_iter().flatten().map(|s| s.as_array().into_iter().flatten().filter_map(|a| a.as_str()).collect()).collect();
        // Every step's program first: half a way is of no use.
        let mut runs = Vec::new();
        for step in &steps {
            let Some((name, args)) = step.split_first() else { continue };
            let name = name.trim_matches(|c| c == '{' || c == '}');
            let Some(program) = all.program(name) else {
                missing.push(name.to_string());
                break;
            };
            let args: Vec<PathBuf> = args
                .iter()
                .map(|a| match *a {
                    "{input}" => input.clone(),
                    "{output}" => output.clone(),
                    "{temp}" => temp.clone(),
                    a => PathBuf::from(a),
                })
                .collect();
            runs.push((name.to_string(), program, args));
        }
        if runs.is_empty() || runs.len() < steps.len() {
            continue;
        }
        let _ = (fs::remove_file(&output), fs::remove_file(&temp));
        let (mut said, mut left_out) = (String::new(), Vec::new());
        for (i, (name, program, args)) in runs.iter().enumerate() {
            println!("{}", json!({ "progress": (i as f64 + 0.2) / runs.len() as f64, "message": format!("Converting {stem} with {name}") }));
            match call(program, args, &work, all.limit) {
                Ok(log) => left_out.extend(log.lines().map(str::trim).filter(|l| all.notes.iter().any(|n| l.contains(n.as_str()))).map(String::from)),
                Err(e) => {
                    said = e;
                    break;
                }
            }
        }
        if said.is_empty() && fs::read(&output).is_ok_and(|b| b.starts_with(b"ISO-10303-21")) {
            let _ = fs::remove_file(&temp);
            // A program may leave parts of an assembly out and still be content.
            let note = if left_out.is_empty() { String::new() } else { format!("NOT COMPLETE, left out: {}. ", left_out.join("; ")) };
            return Ok(json!({
                "ok": true,
                "message": format!("{note}Converted with {}. Check the sizes before you use it.", runs[0].1.display()),
                "files": [output.to_string_lossy()],
            }));
        }
        failed.push(format!("{}: {}", runs[0].0, if said.is_empty() { "it wrote no STEP file" } else { said.trim() }));
    }
    if !failed.is_empty() {
        return Err(format!("{stem} was not converted.\n{}", failed.join("\n")));
    }
    missing.dedup();
    let own = keep.unwrap_or_default().join("converters.json");
    Err(format!("To open .{ext} files, one of these programs is needed: {}. If it is installed, say where in {}.", missing.join(", "), own.display()))
}

/// Runs one step: what it said, or why it failed. That goes to a file, so that a
/// full pipe can never stop it.
fn call(program: &Path, args: &[PathBuf], work: &Path, limit: Duration) -> Result<String, String> {
    let log = work.join("converter.log");
    let out = File::create(&log).map_err(|e| e.to_string())?;
    let err = out.try_clone().map_err(|e| e.to_string())?;
    let mut c = Command::new(program);
    c.args(args).current_dir(work).stdin(Stdio::null()).stdout(out).stderr(err);
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut c, 0x0800_0000); // no console window
    let mut child = c.spawn().map_err(|e| format!("could not be started: {e}"))?;
    let from = Instant::now();
    let status = loop {
        if let Some(s) = child.try_wait().map_err(|e| e.to_string())? {
            break s;
        }
        if from.elapsed() > limit {
            let _ = child.kill();
            let _ = child.wait();
            return Err(format!("it took more than {} seconds and was stopped", limit.as_secs()));
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    let said = String::from_utf8_lossy(&fs::read(&log).unwrap_or_default()).to_string();
    if status.success() {
        return Ok(said);
    }
    // The last lines are the ones that tell why.
    let lines: Vec<&str> = said.lines().filter(|l| !l.trim().is_empty()).collect();
    // A program that does not know the command writes its whole help. An older version, most likely.
    if status.code() == Some(2) && lines.len() > 40 {
        let command = args.first().map(|a| a.to_string_lossy().to_string()).unwrap_or_default();
        return Err(format!("this version ({}) does not know \"{command}\". A newer one may.", program.display()));
    }
    let tail = lines[lines.len().saturating_sub(4)..].join("\n");
    Err(if tail.is_empty() { format!("it stopped with {status}") } else { tail })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_newest_version_is_taken() {
        let d = std::env::temp_dir().join("cad-import-newest");
        let _ = fs::remove_dir_all(&d);
        for v in ["0.85.0", "0.99.0", "0.100.0"] {
            fs::create_dir_all(d.join(format!("prog-{v}-x64/bin"))).unwrap();
            fs::write(d.join(format!("prog-{v}-x64/bin/p.exe")), "").unwrap();
        }
        // A newer folder without the program does not count.
        fs::create_dir_all(d.join("prog-0.200.0-x64/bin")).unwrap();
        let p = locate(&format!("{}/PROG-*/bin/p.exe", d.display())).unwrap();
        assert!(p.to_string_lossy().contains("0.100.0"), "{p:?}");
        assert!(locate(&format!("{}/other-*/bin/p.exe", d.display())).is_none());
        assert!(locate("%NO_SUCH_NAME%/p.exe").is_none() && locate("no-such-program").is_none());
        fs::remove_dir_all(&d).unwrap();
    }
}
