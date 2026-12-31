//! Phase 11 (decision 33): a UI app's components run in its native build,
//! and a host draws the tree they give. Here the app runs without a host
//! (`--target screen`), and the test does what a host does: read the tree,
//! send events, read the new tree.

use serde_json::Value;
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

struct Screen {
    child: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
    tree: Value,
    history: Value,
    theme: Value,
    // The section the last answer asked the host to scroll to.
    section: Option<String>,
    // What the last answer asked the host to do (share.file, clipboard).
    effects: Value,
    // The whole last answer (its `asks` and `wake` too).
    reply: Value,
    exe: std::path::PathBuf,
}

impl Screen {
    fn start(example: &str) -> Screen {
        Screen::start_with(example, &[])
    }
    fn start_with(example: &str, env: &[(&str, &str)]) -> Screen {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        // One driver per test: tests run at once, and some share an app.
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let name = example.replace(['/', '.'], "_");
        let exe = std::env::temp_dir().join(format!("ely-screen-{}-{}-{}", name, std::process::id(), n));
        let build = Command::new(env!("CARGO_BIN_EXE_elysium"))
            .args(["build", "--target", "screen"])
            .arg(root.join("examples").join(example))
            .arg("-o")
            .arg(&exe)
            .output()
            .unwrap();
        assert!(build.status.success(), "{}: build failed\n{}", example, String::from_utf8_lossy(&build.stderr));
        let mut child = Command::new(&exe).envs(env.iter().copied()).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        let input = child.stdin.take().unwrap();
        let output = BufReader::new(child.stdout.take().unwrap());
        let mut s = Screen { child, input, output, tree: Value::Null, history: Value::Null, theme: Value::Null, section: None, effects: Value::Null, reply: Value::Null, exe };
        s.send("start");
        s
    }

    fn send(&mut self, line: &str) {
        writeln!(self.input, "{}", line).unwrap();
        let mut reply = String::new();
        self.output.read_line(&mut reply).unwrap();
        let v: Value = serde_json::from_str(&reply).unwrap_or_else(|e| panic!("not JSON ({}): {}", e, reply));
        assert!(v.get("error").is_none(), "`{}` failed: {}", line, v["error"]);
        self.tree = v["tree"].clone();
        self.history = v["history"].clone();
        self.section = v["section"].as_str().map(String::from);
        self.effects = v["effects"].clone();
        self.reply = v.clone();
        if !v["theme"].is_null() {
            self.theme = v["theme"].clone();
        }
    }

    /// A time travel step: `$back`, `$forward`, `$goto`.
    fn travel(&mut self, step: &str, value: &str) {
        self.send(&format!("event 0 {} {}", step, value));
    }

    /// Every view, depth first.
    fn views(&self) -> Vec<Value> {
        fn walk(v: &Value, out: &mut Vec<Value>) {
            out.push(v.clone());
            for c in v["children"].as_array().unwrap() {
                walk(c, out);
            }
        }
        let mut out = Vec::new();
        walk(&self.tree, &mut out);
        out
    }

    /// The first view of this type that shows `text` (a value or an argument).
    fn find(&self, ty: &str, text: &str) -> Value {
        self.views()
            .into_iter()
            .find(|v| {
                v["type"] == ty
                    && (text.is_empty()
                        || v["values"].as_array().unwrap().iter().any(|x| x == text)
                        || v["args"].as_object().unwrap().values().any(|x| x == text))
            })
            .unwrap_or_else(|| panic!("no {} showing {:?} in {}", ty, text, self.tree))
    }

    fn event(&mut self, ty: &str, text: &str, event: &str, value: &str) {
        let id = self.find(ty, text)["id"].clone();
        self.send(&format!("event {} {} {}", id, event, value));
    }

    /// What the texts and checkboxes say, in order.
    fn words(&self) -> Vec<String> {
        self.views()
            .iter()
            .filter_map(|v| match v["type"].as_str() {
                Some("Text") => Some(v["values"][0].as_str().unwrap().to_string()),
                Some("Checkbox") => Some(format!("[{}] {}", if v["args"]["checked"] == true { "x" } else { " " }, v["args"]["label"].as_str().unwrap())),
                _ => None,
            })
            .collect()
    }
}

impl Drop for Screen {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_file(&self.exe);
    }
}

#[test]
fn a_layout_follows_the_screen() {
    let mut s = Screen::start("responsive.dnx");
    // No size yet: the host sends it once it knows the window.
    assert_eq!(s.words(), ["Showing the none layout", "Open: Inbox"]);
    s.send("event 0 $size {\"w\":390,\"h\":844}");
    assert_eq!(s.words(), ["Showing the phone layout", "Open: Inbox"]);
    s.event("Button", "Sent", "onClick", "null");
    // The phone turns: wider than 600, the tablet layout, and the choice stays.
    s.send("event 0 $size {\"w\":844,\"h\":390}");
    assert_eq!(s.words(), ["Showing the tablet layout", "Open: Sent"]);
    s.send("event 0 $size {\"w\":1280,\"h\":800}");
    assert_eq!(s.words(), ["Showing the desktop layout", "Open: Sent"]);
}

#[test]
fn a_layout_follows_the_fold_the_turn_and_the_keyboard() {
    let mut s = Screen::start("foldable.dnx");
    // A phone held upright, with a notch and a home bar.
    s.send(r#"event 0 $size {"w":390,"h":844,"safe":{"top":47,"bottom":34,"left":0,"right":0},"keyboard":0,"fold":{"state":"none"}}"#);
    assert_eq!(s.words(), ["Turned portrait, not folding", "Safe area: top 47.0, bottom 34.0", "Note: Groceries"]);
    s.event("Button", "Ideas", "onClick", "null");
    // A foldable opened flat: two panels, the hinge down the middle.
    s.send(r#"event 0 $size {"w":884,"h":1104,"safe":{"top":30},"fold":{"state":"flat","angle":180,"panels":2,"hinges":[{"x":442,"y":0,"w":0,"h":1104}]}}"#);
    assert_eq!(s.words(), ["Turned portrait, open flat in 2 panels at 180.0°", "Safe area: top 30.0, bottom 0.0", "Note: Ideas"]);
    // Folded halfway like a laptop, turned, typing: the keyboard is up.
    s.send(r#"event 0 $size {"w":1104,"h":884,"keyboard":300,"fold":{"state":"half","angle":95,"hinges":[{"x":0,"y":442,"w":1104,"h":0}]}}"#);
    assert_eq!(s.words(), ["Turned landscape, half open at 95.0°", "Safe area: top 0.0, bottom 0.0", "Keyboard up: 300.0 points", "Note: Ideas"]);
}

/// The phone's host says when the app goes to the background and comes back.
#[test]
fn an_app_knows_when_it_is_away() {
    let mut s = Screen::start("../tests/screens/away.dnx");
    let onappear = s.views().iter().find(|v| v["events"].as_array().is_some_and(|e| e.iter().any(|x| x == "onAppear"))).map(|v| v["id"].clone()).unwrap();
    s.send(&format!("event {} onAppear null", onappear));
    s.event("Button", "Next", "onClick", "null");
    assert_eq!(s.words(), ["Step 2", "Here", "Back 0 times"]);
    s.send("event 0 $hidden true");
    assert_eq!(s.words(), ["Step 2", "Away", "Back 0 times"]);
    s.send("event 0 $hidden false");
    assert_eq!(s.words(), ["Step 2", "Here", "Back 1 times"]);
}

#[test]
fn counter_counts() {
    let mut s = Screen::start("counter.dnx");
    assert_eq!(s.words(), ["Count: 0"]);
    s.event("Button", "Increment", "onClick", "null");
    s.event("Button", "Increment", "onClick", "null");
    assert_eq!(s.words(), ["Count: 2"]);
}

#[test]
fn todo_app_adds_ticks_and_removes() {
    let mut s = Screen::start("todo_app.dnx");
    assert_eq!(s.words(), ["1 left", "[x] Try Damn", "[ ] Build an app"]);
    // Typing sets the draft (`value <- draft`); Add adds it and clears it.
    s.event("TextField", "", "onChange", "\"Ship it\"");
    assert_eq!(s.find("TextField", "")["args"]["value"], "Ship it");
    s.event("Button", "Add", "onClick", "null");
    assert_eq!(s.words(), ["2 left", "[x] Try Damn", "[ ] Build an app", "[ ] Ship it"]);
    assert_eq!(s.find("TextField", "")["args"]["value"], "");
    // A row's checkbox calls back into the app, which changes the todo.
    s.event("Checkbox", "Build an app", "onChange", "true");
    assert_eq!(s.words(), ["1 left", "[x] Try Damn", "[x] Build an app", "[ ] Ship it"]);
    // The first row's Remove.
    s.event("Button", "Remove", "onClick", "null");
    assert_eq!(s.words(), ["1 left", "[x] Build an app", "[ ] Ship it"]);
}

#[test]
fn shop_uses_its_core_module() {
    let mut s = Screen::start("shop/app.dnx");
    assert_eq!(s.words()[0], "2 items, 16.47");
    s.event("Button", "Add 2.50", "onClick", "null");
    assert_eq!(s.words()[0], "3 items, 19.22");
}

/// The SwiftUI host compiles against an app's core and drives it (on this
/// Mac; the iOS Simulator build is the same host for another SDK).
/// `theme { ... }` and `theme dark { ... }` come with the first tree, for
/// the host to style its views; a colour that names a role stays the
/// role's name, and the host looks it up.
#[test]
fn a_theme_comes_with_the_first_tree() {
    let mut s = Screen::start("theme.dnx");
    assert_eq!(s.theme["light"]["primary"], "#1f3a5f");
    assert_eq!(s.theme["light"]["radius"], 6.0);
    assert_eq!(s.theme["dark"]["primary"], "#93c5fd");
    assert_eq!(s.find("Button", "Delete")["args"]["variant"], "danger");
    s.event("Button", "Save", "onClick", "null");
    assert!(s.words().contains(&"Saved 1 times".to_string()), "{:?}", s.words());
}

/// A Video's events carry its length, its times and why it can't play.
#[test]
fn a_video_says_where_it_is() {
    let mut s = Screen::start("video/player.dnx");
    let id = s.find("Video", "")["id"].clone();
    let say = |s: &mut Screen, event: &str, value: &str| s.send(&format!("event {} {} {}", id, event, value));
    say(&mut s, "onReady", r#"{"duration":4.0,"width":320.0,"height":180.0}"#);
    say(&mut s, "onPlaying", "true");
    assert_eq!(s.find("Video", "")["args"]["playing"], true);
    let before = s.history["at"].as_u64().unwrap();
    for t in ["2.1", "2.2", "2.3"] {
        say(&mut s, "onTime", t);
    }
    assert_eq!(s.find("Video", "")["args"]["time"], 2.3);
    assert_eq!(s.find("Text", "two")["args"]["bold"], true);
    assert_eq!(s.history["at"].as_u64().unwrap(), before + 1, "its times are one step back, not three");
    say(&mut s, "onError", "\"it's damaged\"");
    assert!(s.words().contains(&"it's damaged".to_string()), "{:?}", s.words());
}

/// The recorder's host (Swift), with a test tone in the microphone's place:
/// what's said while it's paused is left out, the file is a WAV of the right
/// length, and a file that's there is never written over.
#[test]
fn a_recording_is_a_wav_of_the_right_length() {
    if !cfg!(target_os = "macos") || Command::new("xcrun").args(["--find", "swiftc"]).output().map_or(true, |o| !o.status.success()) {
        eprintln!("no Xcode here: skipped");
        return;
    }
    let dir = std::env::temp_dir().join(format!("ely-mic-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let main = dir.join("main.swift");
    std::fs::write(&main, r#"
import Foundation
setvbuf(stdout, nil, _IONBF, 0)
let path = CommandLine.arguments[1]
let mics = ElysiumRecorders.shared
func act(_ a: String, _ more: [String: Any] = [:]) { mics.ask(2, ["act": a, "on": 1].merging(more) { $1 }) { _, _, _ in } }
mics.ask(1, ["act": "open"]) { _, e, last in
    if e["kind"] as? String == "level" { return }
    print(e["kind"]!, e["seconds"] ?? "", e["why"] ?? "", last)
}
act("record", ["path": path])
Thread.sleep(forTimeInterval: 0.6)
act("pause")
Thread.sleep(forTimeInterval: 0.6)
act("resume")
Thread.sleep(forTimeInterval: 0.6)
act("stop")
act("record", ["path": path])
Thread.sleep(forTimeInterval: 0.2)
act("close")
Thread.sleep(forTimeInterval: 0.2)
"#).unwrap();
    let exe = dir.join("mic");
    let host = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/backend/swiftui");
    let built = Command::new("xcrun").arg("swiftc").arg(host.join("ElysiumMicrophone.swift")).arg(host.join("ElysiumCamera.swift")).arg(host.join("ElysiumTracker.swift")).arg(&main).arg("-o").arg(&exe).output().unwrap();
    assert!(built.status.success(), "{}", String::from_utf8_lossy(&built.stderr));
    let wav = dir.join("take.wav");
    let ran = Command::new(&exe).arg(&wav).env("ELYSIUM_MICROPHONE", "tone").output().unwrap();
    let said = String::from_utf8_lossy(&ran.stdout).to_string();
    let bytes = std::fs::read(&wav).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    let number = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap()) as usize;
    assert_eq!((&bytes[..4], &bytes[8..16], number(24)), (&b"RIFF"[..], &b"WAVEfmt "[..], 48000), "{said}");
    // (An odd size has a byte after it, as WAV asks.)
    assert_eq!(number(40).next_multiple_of(2), bytes.len() - 44, "the header has the sound's size");
    // 24 bits, one channel. (A busy machine sleeps longer: never the pause's
    // 0.6 s beside what was said, so under 1.75 of 1.8.)
    let seconds = number(40) as f64 / 144_000.0;
    assert!((1.0..1.75).contains(&seconds), "{seconds} seconds\n{said}");
    assert!(said.contains("saved") && said.contains("there's already a file") && said.contains("closed"), "{said}");
}

/// A camera and a microphone in one file: the flash and the beep of each
/// second stay together through two pauses, with a microphone whose clock runs
/// fast (much more than a real one, for a short test), and no pause is in it.
#[test]
fn a_film_keeps_its_sound_with_its_picture() {
    if !cfg!(target_os = "macos") || Command::new("xcrun").args(["--find", "swiftc"]).output().map_or(true, |o| !o.status.success()) {
        eprintln!("no Xcode here: skipped");
        return;
    }
    let dir = std::env::temp_dir().join(format!("ely-film-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let main = dir.join("main.swift");
    std::fs::write(&main, r#"
import AVFoundation
let path = CommandLine.arguments[1]
// (Settings with no size, as some cameras give: that ended the app.)
let film = try ElysiumFilm(path, picture: ElysiumCamera.whole([AVVideoCodecKey: AVVideoCodecType.h264, AVVideoCompressionPropertiesKey: [AVVideoAverageBitRateKey: 900000]], 320, 180), sound: true)
let test = ElysiumTestPicture(320, 180)
func t(_ s: Double) -> CMTime { CMTime(seconds: 500 + s, preferredTimescale: 1_000_000_000) }
let r = 48000 * 1.0005
var acts: [(Double, Bool)] = [(0.31, true), (5.123, false), (9.777, true), (40.2, false), (41.9, true), (60, false)]
var chunk = 0
for frame in 0..<1210 {
    let now = Double(frame) / 20
    while let a = acts.first, a.0 <= now { a.1 ? film.go(at: t(a.0)) : film.halt(at: t(a.0)); acts.removeFirst() }
    var n = 0
    while !film.ready && n < 4000 { usleep(500); n += 1 }
    autoreleasepool { if let b = test.frame(t(now), flash: frame % 20 < 2) { film.see(b) } }
    while Double(chunk * 512) / r < now - 0.03 {
        let at = Double(chunk * 512) / r
        film.hear(ElysiumSound(samples: (0..<512).map { i in (at + Double(i) / r).truncatingRemainder(dividingBy: 1) < 0.1 ? 0.5 : 0 }, channels: 1, at: t(at)))
        chunk += 1
    }
}
print("problem", film.finish() ?? "none", "dropped", film.dropped)
let asset = AVURLAsset(url: URL(fileURLWithPath: path))
func read(_ kind: AVMediaType, _ s: [String: Any], _ each: (CMSampleBuffer) -> Void) throws {
    let reader = try AVAssetReader(asset: asset)
    let out = AVAssetReaderTrackOutput(track: asset.tracks(withMediaType: kind)[0], outputSettings: s)
    reader.add(out)
    reader.startReading()
    while let b = out.copyNextSampleBuffer() { each(b) }
}
var flashes: [Double] = [], beeps: [Double] = [], bright = true, loud = true
try read(.video, [kCVPixelBufferPixelFormatTypeKey as String: kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange]) { b in
    guard let p = CMSampleBufferGetImageBuffer(b) else { return }
    CVPixelBufferLockBaseAddress(p, .readOnly)
    let now = CVPixelBufferGetBaseAddressOfPlane(p, 0)!.load(fromByteOffset: 5000, as: UInt8.self) > 128
    CVPixelBufferUnlockBaseAddress(p, .readOnly)
    if now && !bright { flashes.append(CMSampleBufferGetPresentationTimeStamp(b).seconds) }
    bright = now
}
var place = 0
try read(.audio, [AVFormatIDKey: kAudioFormatLinearPCM, AVLinearPCMBitDepthKey: 32, AVLinearPCMIsFloatKey: true, AVLinearPCMIsNonInterleaved: false, AVLinearPCMIsBigEndianKey: false]) { b in
    guard let s = ElysiumSound(b) else { return }
    for v in s.samples { let now = v > 0.2; if now && !loud { beeps.append(Double(place) / 48000) }; loud = now; place += 1 }
}
let off = flashes.map { f in beeps.map { abs($0 - f) }.min() ?? 9 }.filter { $0 < 0.4 }
print("seconds", (asset.duration.seconds * 10).rounded() / 10, "together", off.count > 45 && off.max()! < 0.002, off.count, off.max() ?? 9)
do { _ = try ElysiumFilm(path, picture: ElysiumCamera.plain(320, 180), sound: true) } catch { print((error as? ElysiumWav.Problem)?.why ?? "\(error)") }
"#).unwrap();
    let exe = dir.join("film");
    let host = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/backend/swiftui");
    let built = Command::new("xcrun").arg("swiftc").arg("-O").arg(host.join("ElysiumMicrophone.swift")).arg(host.join("ElysiumCamera.swift")).arg(host.join("ElysiumTracker.swift")).arg(&main).arg("-o").arg(&exe).output().unwrap();
    assert!(built.status.success(), "{}", String::from_utf8_lossy(&built.stderr));
    let ran = Command::new(&exe).arg(dir.join("take.mov")).output().unwrap();
    let said = String::from_utf8_lossy(&ran.stdout).to_string();
    let _ = std::fs::remove_dir_all(&dir);
    // 60 seconds less the start (0.31), and the pauses of 4.654 and 1.7.
    assert!(said.starts_with("problem none dropped 0\nseconds 53.3 together true") && said.contains("there's already a file"), "{said}{}", String::from_utf8_lossy(&ran.stderr));
}

/// A drawn person moves across a movie by a known amount: each picture has a
/// record with its own time, the lips are where they were drawn, and the
/// eyes' left is the person's. With "picture": false, a recording has the
/// sound and the tracking, and no picture.
#[test]
fn a_person_is_followed_and_kept_out_of_the_file() {
    if !cfg!(target_os = "macos") || Command::new("xcrun").args(["--find", "swiftc"]).output().map_or(true, |o| !o.status.success()) {
        eprintln!("no Xcode here: skipped");
        return;
    }
    let dir = std::env::temp_dir().join(format!("ely-track-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let main = dir.join("main.swift");
    std::fs::write(&main, r#"
import AVFoundation
let dir = CommandLine.arguments[1], movie = CommandLine.arguments[2]
setvbuf(stdout, nil, _IOLBF, 0)
nonisolated(unsafe) var all: [[String: Any]] = []
nonisolated(unsafe) var cam: ElysiumCamera!
func live() {
    cam = ElysiumCamera(["track": true, "picture": false]) { v, last in
        switch v["kind"] as? String {
        case "ready":
            cam.record(dir + "/take.mov")
            DispatchQueue.main.asyncAfter(deadline: .now() + 2) { cam.stop() }
        case "saved":
            let asset = AVURLAsset(url: URL(fileURLWithPath: dir + "/take.mov"))
            let lines = try! String(contentsOfFile: v["tracking"] as! String, encoding: .utf8).split(separator: "\n").map { try! JSONSerialization.jsonObject(with: Data($0.utf8)) as! [String: Any] }
            let times = lines.map { $0["time"] as! Double }
            print("pictures", asset.tracks(withMediaType: .video).count, "sounds", asset.tracks(withMediaType: .audio).count, "lines", lines.count > 3 && times == times.sorted() && times.last! <= asset.duration.seconds)
            exit(0)
        case "failed": print(v); exit(1)
        default: break
        }
    }
    cam.start()
}
let follow = ElysiumFollow(["path": movie, "options": ["body": false]]) { v, last in
    all += v["frames"] as? [[String: Any]] ?? []
    guard last else { return }
    var off = 0.0, sides = true, times = true
    for (i, r) in all.enumerated() {
        times = times && abs((r["time"] as! Double) - Double(i) / 30) < 0.001
        guard let f = r["face"] as? [String: Any], let lips = f["outerLips"] as? [[String: Double]], !lips.isEmpty else { print("no face in", i); continue }
        let x = lips.map { $0["x"]! }.reduce(0, +) / Double(lips.count) * 1280
        off = max(off, abs(x - (540 + Double(i) * 200 / 59)))
        if let l = f["leftPupil"] as? [String: Double], let p = f["rightPupil"] as? [String: Double] { sides = sides && l["x"]! > p["x"]! }
    }
    print("followed", all.count, "times", times, "sides", sides, "near", off < 12, off)
    DispatchQueue.main.async { live() }
}
// (Apple's own finders can wait for ever on a virtual Mac, and exit() for
// them: _exit doesn't.)
DispatchQueue.global().asyncAfter(deadline: .now() + 90) { print("out of time after", all.count, "pictures"); fflush(stdout); _exit(2) }
follow.start()
RunLoop.main.run()
"#).unwrap();
    let exe = dir.join("track");
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let host = root.join("src/backend/swiftui");
    let built = Command::new("xcrun").args(["swiftc", "-O", "-target", if cfg!(target_arch = "aarch64") { "arm64-apple-macos14.0" } else { "x86_64-apple-macos14.0" }])
        .args(["ElysiumMicrophone.swift", "ElysiumCamera.swift", "ElysiumTracker.swift"].map(|f| host.join(f))).arg(&main).arg("-o").arg(&exe).output().unwrap();
    assert!(built.status.success(), "{}", String::from_utf8_lossy(&built.stderr));
    let movie = root.join("tests/screens/drawn_person.mp4");
    // Its words go to files, and it's stopped from here if it doesn't end by
    // itself: a check on GitHub waited two hours for it.
    let (out, err) = (dir.join("out.txt"), dir.join("err.txt"));
    let mut ran = Command::new(&exe).arg(&dir).arg(&movie).env("ELYSIUM_CAMERA", &movie)
        .stdout(std::fs::File::create(&out).unwrap()).stderr(std::fs::File::create(&err).unwrap()).spawn().unwrap();
    let started = std::time::Instant::now();
    let mut stopped = "";
    while ran.try_wait().unwrap().is_none() {
        if started.elapsed().as_secs() > 150 {
            let _ = ran.kill();
            let _ = ran.wait();
            stopped = "out of time, and stopped";
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    let said = std::fs::read_to_string(&out).unwrap_or_default() + stopped;
    let complaint = std::fs::read_to_string(&err).unwrap_or_default();
    let _ = std::fs::remove_dir_all(&dir);
    let virtual_mac = Command::new("sysctl").args(["-n", "kern.hv_vmm_present"]).output().is_ok_and(|o| o.stdout.starts_with(b"1"));
    if virtual_mac && said.contains("out of time") {
        eprintln!("this virtual Mac can't find people in pictures: skipped ({})", said.trim());
        return;
    }
    assert!(said.contains("followed 30 times true sides true near true") && said.contains("pictures 0 sounds 1 lines true"), "{said}{complaint}");
}

/// What the host says of its own accord reaches the app (apphost.tell).
#[test]
fn a_microphone_tells_the_app() {
    let mut s = Screen::start("microphone/recorder.dnx");
    let id = s.find("Column", "")["id"].clone();
    s.send(&format!("event {} onAppear null", id));
    let ask = s.reply["asks"][0].clone();
    assert_eq!((&ask["kind"], &ask["tell"]["act"]), (&Value::from("microphone"), &Value::from("ask")));
    s.send(&format!(r#"event 0 $told {{"id":{},"value":{{"answer":"allowed"}},"last":true}}"#, ask["id"]));
    let asks = s.reply["asks"].as_array().unwrap().clone();
    let open = asks.iter().find(|a| a["tell"]["act"] == "open").expect("it opens one").clone();
    for (level, seconds) in [(0.2, 1.0), (0.4, 7.0)] {
        s.send(&format!(r#"event 0 $told {{"id":{},"value":{{"kind":"level","level":{},"clipped":false,"seconds":{},"recording":true}},"last":false}}"#, open["id"], level, seconds));
    }
    assert!(s.words().contains(&"7 seconds".to_string()), "{:?}", s.words());
    s.send(&format!(r#"event 0 $told {{"id":{},"value":{{"kind":"failed","why":"the microphone was unplugged","path":null,"seconds":7}},"last":true}}"#, open["id"]));
    assert!(s.words().contains(&"the microphone was unplugged".to_string()), "{:?}", s.words());
}

/// A microphone is refused where it doesn't work, and without its reason.
#[test]
fn a_microphone_needs_a_mac_app_and_a_reason() {
    let example = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/microphone/recorder.dnx");
    let dir = std::env::temp_dir().join(format!("ely-mic-why-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let film = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/screens/camera_only.dnx");
    let track = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/screens/tracking_only.dnx");
    let alone = dir.join("recorder.dnx");
    std::fs::copy(&example, &alone).unwrap();
    for (target, file, why) in [("web", &example, "swiftui-macos"), ("flutter", &example, "swiftui-macos"), ("compose", &example, "swiftui-macos"), ("swiftui-macos", &alone, "damn.json has to say why"), ("web", &film, "swiftui-macos"), ("swiftui", &film, "swiftui-macos"), ("web", &track, "swiftui-macos"), ("native", &track, "swiftui-macos")] {
        let out = Command::new(env!("CARGO_BIN_EXE_elysium")).args(["build", "--target", target]).arg(file).arg("-o").arg(dir.join("out")).output().unwrap();
        let said = String::from_utf8_lossy(&out.stderr).to_string();
        assert!(!out.status.success() && said.contains(why), "{target}: {said}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// A Video's parts, one after another at their speeds, with another file's
/// sound cut where the picture is. (The edit is written out to look at it.)
#[test]
fn a_video_plays_its_parts() {
    if !cfg!(target_os = "macos") || Command::new("xcrun").args(["--find", "swiftc"]).output().map_or(true, |o| !o.status.success()) {
        eprintln!("no Xcode here: skipped");
        return;
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let dir = std::env::temp_dir().join(format!("ely-parts-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    // The other sound: 4 seconds, silent but for the third.
    let mut wav = Vec::new();
    let samples: Vec<i16> = (0..4 * 8000).map(|i| if (16000..24000).contains(&i) { if i % 16 < 8 { 9000 } else { -9000 } } else { 0 }).collect();
    let size = samples.len() as u32 * 2;
    wav.extend(b"RIFF");
    wav.extend((36 + size).to_le_bytes());
    wav.extend(b"WAVEfmt ");
    for (n, len) in [(16u32, 4), (1, 2), (1, 2), (8000, 4), (16000, 4), (2, 2), (16, 2)] {
        wav.extend(&n.to_le_bytes()[..len]);
    }
    wav.extend(b"data");
    wav.extend(size.to_le_bytes());
    wav.extend(samples.iter().flat_map(|s| s.to_le_bytes()));
    std::fs::write(dir.join("voice.wav"), wav).unwrap();
    let main = dir.join("main.swift");
    std::fs::write(&main, r#"
import AVFoundation
enum Value { case number(Double), record([String: Value])
    var number: Double? { if case .number(let n) = self { return n } else { return nil } } }
let film = URL(fileURLWithPath: CommandLine.arguments[1]), voice = URL(fileURLWithPath: CommandLine.arguments[2])
func part(_ f: Double, _ t: Double, _ r: Double? = nil) -> VideoPart {
    var v: [String: Value] = ["from": .number(f), "to": .number(t)]
    if let r { v["rate"] = .number(r) }
    return VideoPart(.record(v))
}
do {
    // Silence, half the loud second, silence, all of it twice as fast.
    let edit = try await videoEdit(film, voice, [part(0, 1), part(2, 2.5), part(1, 2), part(2, 3, 2)])
    print("seconds", (edit.duration.seconds * 100).rounded() / 100, "tracks", edit.tracks.count)
    let reader = try AVAssetReader(asset: edit)
    let out = AVAssetReaderTrackOutput(track: edit.tracks(withMediaType: .audio)[0], outputSettings: [AVFormatIDKey: kAudioFormatLinearPCM, AVSampleRateKey: 8000, AVNumberOfChannelsKey: 1, AVLinearPCMBitDepthKey: 32, AVLinearPCMIsFloatKey: true, AVLinearPCMIsNonInterleaved: false, AVLinearPCMIsBigEndianKey: false])
    reader.add(out)
    reader.startReading()
    var all: [Float] = []
    while let b = out.copyNextSampleBuffer() {
        guard let d = CMSampleBufferGetDataBuffer(b) else { continue }
        var part = [Float](repeating: 0, count: CMBlockBufferGetDataLength(d) / 4)
        _ = part.withUnsafeMutableBytes { CMBlockBufferCopyDataBytes(d, atOffset: 0, dataLength: $0.count, destination: $0.baseAddress!) }
        all += part
    }
    // Loud or not, in the middle of each quarter second.
    print("loud", stride(from: 0.125, to: 3, by: 0.25).map { t in
        let i = Int(t * 8000)
        return i + 100 < all.count && all[i..<i + 100].contains { abs($0) > 0.1 } ? "x" : "." }.joined())
    _ = try await videoEdit(film, nil, [part(2, 1)])
} catch { print((error as? VideoProblem)?.why ?? "\(error)") }
"#).unwrap();
    let exe = dir.join("parts");
    let built = Command::new("xcrun").arg("swiftc").arg(root.join("src/backend/swiftui/ElysiumVideo.swift")).arg(&main).arg("-o").arg(&exe).output().unwrap();
    assert!(built.status.success(), "{}", String::from_utf8_lossy(&built.stderr));
    let ran = Command::new(&exe).arg(root.join("examples/video/assets/clock.mp4")).arg(dir.join("voice.wav")).output().unwrap();
    let said = String::from_utf8_lossy(&ran.stdout).to_string();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(said.starts_with("seconds 3.0 tracks 2\nloud ....xx....xx\npart 1 isn't right"), "{said}");
}

/// Where a Video doesn't play yet, the build says so, and where it does.
#[test]
fn a_video_is_refused_where_it_does_not_play() {
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/video/player.dnx");
    for target in ["flutter", "compose"] {
        let out = Command::new(env!("CARGO_BIN_EXE_elysium")).args(["build", "--target", target]).arg(&file).arg("-o").arg(std::env::temp_dir().join("ely-no-video")).output().unwrap();
        let said = String::from_utf8_lossy(&out.stderr).to_string();
        assert!(!out.status.success() && said.contains("`Video` doesn't play in") && said.contains("swiftui-macos"), "{target}: {said}");
    }
}

#[test]
fn swiftui_host_draws_and_answers() {
    if !cfg!(target_os = "macos") || Command::new("xcrun").args(["--find", "swiftc"]).output().map_or(true, |o| !o.status.success()) {
        eprintln!("no Xcode here: skipped");
        return;
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let dir = std::env::temp_dir().join(format!("ely-swiftui-{}", std::process::id()));
    let build = Command::new(env!("CARGO_BIN_EXE_elysium"))
        .args(["build", "--target", "swiftui-macos"])
        .arg(root.join("examples/counter.dnx"))
        .arg("-o")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(build.status.success(), "build failed\n{}", String::from_utf8_lossy(&build.stderr));
    let run = Command::new(dir.join("Counter.app/Contents/MacOS/Counter")).env("ELYSIUM_SCREEN_CHECK", "1").output().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(String::from_utf8_lossy(&run.stdout), "Count: 0 | [Increment]\nCount: 1 | [Increment]\n");
}

/// A growing child takes the room that's left (its long text wraps, its list
/// scrolls), a Row's minHeight stretches its children, a Card's padding
/// replaces its own, and a light theme stays light: read off a picture.
#[test]
fn a_mac_app_keeps_its_views_in_the_window() {
    if !cfg!(target_os = "macos") || Command::new("xcrun").args(["--find", "swiftc"]).output().map_or(true, |o| !o.status.success()) {
        eprintln!("no Xcode here: skipped");
        return;
    }
    let dir = std::env::temp_dir().join(format!("ely-layout-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("damn.json"), r#"{"name": "layout-check", "version": "0.1.0", "ui": {"desktop": {"window": {"width": 1280, "minHeight": 720}}}}"#).unwrap();
    let rows: Vec<String> = (0..60).map(|i| i.to_string()).collect();
    std::fs::write(dir.join("app.dnx"), r##"theme { background: "#ffffff", text: "#000000" }
component App {
    state rows = [ROWS]
    render {
        <Column grow={1} align="stretch" spacing={0}>
            <Row grow={1} align="stretch" spacing={0}>
                <Column width={100} spacing={0}>
                    <Row minHeight={60} align="stretch"><Column width={40} background="#ff0000"><Text>"x"</Text></Column></Row>
                    <Card background="#00ff00" radius={0} padding={0}><Spacer size={20} /></Card>
                    <Button label="" width={100} height={40} radius={0} background="#0000ff" onClick={rows = [1]} />
                </Column>
                <Column grow={1} align="stretch" spacing={0}>
                    <Text>"A long line that says far more than fits in the room beside the panel, so it wraps onto several lines and leaves the window's edge where it is."</Text>
                    <ScrollView grow={1}>for r in rows { <Text>"Row " + r</Text> }</ScrollView>
                    <Row height={20} background="#0000ff"><Text>""</Text></Row>
                </Column>
            </Row>
        </Column>
    }
}
"##.replace("ROWS", &rows.join(", "))).unwrap();
    let build = Command::new(env!("CARGO_BIN_EXE_elysium")).args(["build", "--target", "swiftui-macos"]).arg(dir.join("app.dnx")).arg("-o").arg(dir.join("out")).output().unwrap();
    assert!(build.status.success(), "{}", String::from_utf8_lossy(&build.stderr));
    let app = dir.join("out/LayoutCheck.app/Contents");
    let plist = std::fs::read_to_string(app.join("Info.plist")).unwrap();
    assert!(plist.contains("dev.damn.layout-check") && plist.contains("<string>Layout Check</string>"), "{plist}");
    assert!(plist.contains("<key>width</key><real>1280</real><key>minHeight</key><real>720</real>"), "{plist}");
    let png = dir.join("shot.png");
    let run = Command::new(app.join("MacOS/LayoutCheck")).env("ELYSIUM_SCREEN_CHECK", format!("{} 400x300", png.display())).output().unwrap();
    assert!(png.exists(), "no picture: {}", String::from_utf8_lossy(&run.stderr));
    // A bitmap without compression is read here with no library.
    let bmp = dir.join("shot.bmp");
    let made = Command::new("sips").args(["-z", "300", "400", "-s", "format", "bmp"]).arg(&png).arg("--out").arg(&bmp).output().unwrap();
    assert!(made.status.success());
    let b = std::fs::read(&bmp).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    let n = |at: usize| i32::from_le_bytes(b[at..at + 4].try_into().unwrap());
    let (start, w, h, bytes) = (n(10) as usize, n(18) as usize, n(22), u16::from_le_bytes([b[28], b[29]]) as usize / 8);
    let line = (w * bytes + 3) / 4 * 4;
    // The strongest of red, green and blue there ('w' white, '.' none).
    let at = |x: usize, y: usize| {
        let row = if h > 0 { h as usize - 1 - y } else { y };
        let p = &b[start + row * line + x * bytes..];
        let (blue, green, red) = (p[0] as i32, p[1] as i32, p[2] as i32);
        if red.min(green).min(blue) > 230 { 'w' } else if red > green.max(blue) + 90 { 'r' } else if green > red.max(blue) + 60 { 'g' } else if blue > red.max(green) + 90 { 'b' } else { '.' }
    };
    // The stretched column to the Row's full height; the card right under it,
    // 20 high; the bar at the bottom edge, from the panel to the window's
    // edge; the page's own white; the button filled to its own size.
    let seen: String = [(35, 55), (50, 70), (5, 83), (95, 117), (105, 290), (395, 290), (50, 200)].into_iter().map(|(x, y)| at(x, y)).collect();
    assert_eq!(seen, "rgbbbbw");
}

/// `--target xcode` writes an Xcode project that builds for the Simulator
/// and for devices (signing is left to Xcode and your team).
#[test]
fn xcode_project_builds_for_simulator_and_device() {
    let targets = Command::new("rustup").args(["target", "list", "--installed"]).output();
    let have = targets.map(|o| String::from_utf8_lossy(&o.stdout).to_string()).unwrap_or_default();
    if !cfg!(target_os = "macos")
        || Command::new("xcodebuild").arg("-version").output().map_or(true, |o| !o.status.success())
        || !have.lines().any(|l| l == "aarch64-apple-ios")
        || !have.lines().any(|l| l == "aarch64-apple-ios-sim")
    {
        eprintln!("no Xcode or Rust's iOS targets here: skipped");
        return;
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let dir = std::env::temp_dir().join(format!("ely-xcode-{}", std::process::id()));
    let build = Command::new(env!("CARGO_BIN_EXE_elysium"))
        .args(["build", "--target", "xcode"])
        .arg(root.join("examples/gallery/gallery.dnx"))
        .arg("-o")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(build.status.success(), "build failed\n{}", String::from_utf8_lossy(&build.stderr));
    for sdk in ["iphonesimulator", "iphoneos"] {
        let out = Command::new("xcodebuild")
            .args(["-project", "Gallery.xcodeproj", "-target", "Gallery", "-sdk", sdk, "-configuration", "Debug", "CODE_SIGNING_ALLOWED=NO"])
            .current_dir(&dir)
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&out.stdout).to_string();
        assert!(out.status.success() && text.contains("** BUILD SUCCEEDED **"), "{sdk}:\n{}", text.lines().filter(|l| l.contains("error")).collect::<Vec<_>>().join("\n"));
        let app = dir.join(format!("build/Debug-{sdk}/Gallery.app"));
        assert!(app.join("Gallery").exists() && app.join("assets/rocket.png").exists(), "{sdk}: the app or its picture is missing");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The Compose host compiles (Kotlin, Gradle) into an APK with the app's
/// core inside, when the Android SDK, its NDK and Gradle are here.
#[test]
fn compose_host_builds_an_apk() {
    let sdk = std::env::var_os("ANDROID_HOME")
        .map(std::path::PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| Path::new(&h).join("Library/Android/sdk")))
        .filter(|p| p.join("ndk").is_dir());
    if sdk.is_none() || Command::new("gradle").arg("--version").output().map_or(true, |o| !o.status.success()) {
        eprintln!("no Android SDK, NDK or Gradle here: skipped");
        return;
    }
    // Rust's Android target too (CI machines have the SDK but not this).
    let targets = Command::new("rustup").args(["target", "list", "--installed"]).output();
    if targets.map_or(false, |o| !String::from_utf8_lossy(&o.stdout).contains("aarch64-linux-android")) {
        eprintln!("Rust's aarch64-linux-android target isn't installed: skipped");
        return;
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let dir = std::env::temp_dir().join(format!("ely-compose-{}", std::process::id()));
    let build = Command::new(env!("CARGO_BIN_EXE_elysium"))
        .args(["build", "--target", "compose"])
        .arg(root.join("examples/counter.dnx"))
        .arg("-o")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(build.status.success(), "build failed\n{}", String::from_utf8_lossy(&build.stderr));
    let apk = dir.join("app/build/outputs/apk/debug/app-debug.apk");
    let listing = Command::new("unzip").arg("-l").arg(&apk).output().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    let listing = String::from_utf8_lossy(&listing.stdout);
    assert!(listing.contains("lib/arm64-v8a/libelysium_app.so"), "{}", listing);
    assert!(listing.contains("classes.dex"), "{}", listing);
}

#[test]
fn gallery_inputs_change_state() {
    let mut s = Screen::start("gallery/gallery.dnx");
    assert_eq!(s.words(), ["Hello!", "Wi-Fi is on", "Volume 3", "[ ] I agree", "A card", "Tapped 0 times", "A picture from the app's assets folder", "On top of each other", "Sent 0 times"]);
    assert_eq!(s.find("Button", "Send")["args"]["enabled"], false);
    s.event("TextField", "", "onChange", "\"Ana\"");
    s.event("Switch", "Wi-Fi", "onChange", "false");
    s.event("Slider", "", "onChange", "7.6");
    s.event("Checkbox", "I agree", "onChange", "true");
    assert_eq!(s.find("Button", "Send")["args"]["enabled"], true);
    s.event("Button", "Send", "onClick", "null");
    s.event("Card", "", "onClick", "null");
    assert_eq!(s.words(), ["Hello, Ana!", "Wi-Fi is off", "Volume 8", "[x] I agree", "A card", "Tapped 2 times", "A picture from the app's assets folder", "On top of each other", "Sent 2 times"]);
    s.event("Button", "Reset", "onClick", "null");
    assert_eq!(s.words()[0], "Hello!");
    assert_eq!(s.words()[8], "Sent 0 times");
}

#[test]
fn keyed_rows_keep_their_state() {
    let mut s = Screen::start("../tests/screens/keyed.dnx");
    s.event("Button", "Like Bo", "onClick", "null");
    s.event("Button", "Like Bo", "onClick", "null");
    s.event("Button", "Like Cy", "onClick", "null");
    assert_eq!(s.words(), ["Ana 0", "Bo 2", "Cy 1"]);
    // Without keys, Bo would now show Ana's 0 likes and Cy Bo's 2.
    s.event("Button", "Drop first", "onClick", "null");
    assert_eq!(s.words(), ["Bo 2", "Cy 1"]);
}

/// A component's views from between its tags (`children: Views`) are
/// drawn inside it, and their handlers change the state of the component
/// that wrote them.
#[test]
fn a_component_holds_the_views_it_is_given() {
    let mut s = Screen::start("../tests/screens/children.dnx");
    assert_eq!(s.words(), ["Counter", "Count: 0", "Empty"]);
    s.event("Button", "Add", "onClick", "null");
    assert_eq!(s.words(), ["Counter", "Count: 1", "Empty"]);
}

#[test]
fn a_button_holds_views() {
    let mut s = Screen::start("buttons.dnx");
    let button = &s.tree["children"][0];
    assert_eq!(button["type"], "Button");
    assert_eq!(button["children"][0]["children"][1]["values"][0], "Save");
    s.event("Button", "Save again", "onClick", "null");
    assert!(s.words().iter().any(|w| w == "Saved 1 times"), "{:?}", s.words());
}

#[test]
fn props_left_out_take_their_defaults() {
    let s = Screen::start("props.dnx");
    let chips = &s.tree["children"];
    assert_eq!(chips[0]["children"][0]["args"]["size"], 14);
    assert_eq!(chips[1]["children"][0]["args"]["size"], 20);
    assert_eq!(chips[0]["args"]["background"], "#1f3a5f");
    assert!(chips[0]["args"]["pressed"].is_null());
    assert!(s.words().iter().any(|w| w == "(tap)"), "{:?}", s.words());
}

#[test]
fn an_svg_draws_several_paths() {
    let s = Screen::start("vector.dnx");
    let svgs: Vec<&Value> = s.tree["children"].as_array().unwrap().iter().filter(|v| v["type"] == "Svg").collect();
    // The roof, the star and the route (the ring's two are in a Stack).
    let paths = &svgs[2]["args"]["paths"];
    assert_eq!(paths.as_array().map(|p| p.len()), Some(3));
    assert_eq!(paths[0]["dash"], "6 4");
    assert_eq!(paths[1]["fill"], "#e9a23b");
}

#[test]
fn a_sheet_tells_the_app_it_opened() {
    let mut s = Screen::start("sheet.dnx");
    let sheet = s.find("Sheet", "");
    assert_eq!(sheet["args"]["peek"], 120);
    assert_eq!(sheet["args"]["open"], false);
    s.event("Sheet", "", "onChange", "true");
    assert_eq!(s.find("Sheet", "")["args"]["open"], true);
    assert_eq!(s.find("Button", "")["args"]["label"], "Close the inspector");
}

#[test]
fn a_screen_title_can_only_name_the_app() {
    let s = Screen::start("titled.dnx");
    let screen = s.find("Screen", "");
    assert_eq!(screen["args"]["title"], "Pricing · Acme");
    assert_eq!(screen["args"]["showTitle"], false);
    assert_eq!(screen["args"]["padding"], 0);
}

#[test]
fn a_link_holds_views_and_takes_type() {
    let mut s = Screen::start("links.dnx");
    let how = s.find("Link", "How it works");
    assert_eq!((how["args"]["weight"].clone(), how["args"]["underline"].clone()), (500.into(), false.into()));
    s.event("Link", "/start", "onClick", "null");
    assert_eq!(s.words().last().map(String::as_str), Some("At /start"));
}

#[test]
fn a_link_to_a_section_asks_the_screen_to_scroll() {
    let mut s = Screen::start("sections.dnx");
    s.event("Link", "Pricing", "onClick", "null");
    assert_eq!(s.section.as_deref(), Some("pricing"));
    assert_eq!(s.words().last().map(String::as_str), Some("At /"));
}

/// share.file and clipboard.copy under a phone's UI: the host is asked to
/// show the share sheet with the file and to fill the clipboard.
#[test]
fn sharing_and_copying_ask_the_host() {
    let mut s = Screen::start("share_notes.dnx");
    s.event("TextField", "", "onChange", "\"hi\"");
    s.event("Button", "Share notes", "onClick", "null");
    assert_eq!(s.effects, serde_json::json!([{"share": "notes.txt", "bytes": "aGk="}]));
    assert_eq!(s.words().last().map(String::as_str), Some("Shared"));
    s.event("Button", "Share link", "onClick", "null");
    assert_eq!(s.effects, serde_json::json!([{"shareText": "https://example.com/house/3", "link": true, "title": "Oak Lane"}]));
    assert_eq!(s.words().last().map(String::as_str), Some("Link shared"));
    s.event("Button", "Copy link", "onClick", "null");
    assert_eq!(s.effects, serde_json::json!([{"copy": "https://example.com/house/3"}]));
    assert_eq!(s.words().last().map(String::as_str), Some("Link copied"));
}

#[test]
fn time_travel_steps_through_changes() {
    let mut s = Screen::start("../tests/screens/keyed.dnx");
    s.event("Button", "Like Bo", "onClick", "null");
    s.event("Button", "Like Cy", "onClick", "null");
    s.event("Button", "Drop first", "onClick", "null");
    assert_eq!(s.words(), ["Bo 1", "Cy 1"]);
    assert_eq!(s.history["at"], 3);
    assert_eq!(s.history["label"], "App: Button onClick");
    // Back past the drop: Ana's row comes back, with Bo's and Cy's likes kept.
    s.travel("$back", "null");
    assert_eq!(s.words(), ["Ana 0", "Bo 1", "Cy 1"]);
    assert_eq!(s.history["label"], "Row1: Button onClick");
    s.travel("$goto", "0");
    assert_eq!(s.words(), ["Ana 0", "Bo 0", "Cy 0"]);
    s.travel("$forward", "null");
    assert_eq!(s.words(), ["Ana 0", "Bo 1", "Cy 0"]);
    // A new change from the past drops the future.
    s.event("Button", "Like Ana", "onClick", "null");
    assert_eq!((s.history["at"].clone(), s.history["of"].clone()), (2.into(), 2.into()));
    assert_eq!(s.words(), ["Ana 1", "Bo 1", "Cy 0"]);
}

#[test]
fn typing_is_one_change() {
    let mut s = Screen::start("todo_app.dnx");
    for text in ["\"M\"", "\"Mi\"", "\"Milk\""] {
        s.event("TextField", "", "onChange", text);
    }
    assert_eq!(s.history["of"], 1);
    s.event("Button", "Add", "onClick", "null");
    assert_eq!(s.history["of"], 2);
    s.travel("$back", "null");
    s.travel("$back", "null");
    assert_eq!(s.find("TextField", "")["args"]["value"], "");
}

/// A Form natively: the submit button checks the fields with the form
/// module and shows a message under each one that breaks its rules.
#[test]
fn a_form_checks_its_fields() {
    let mut s = Screen::start("signup.dnx");
    s.event("Button", "Sign up", "onClick", "null");
    let words = s.words();
    assert_eq!(words.iter().filter(|w| *w == "Fill this in.").count(), 5, "{:?}", words);
}

#[test]
fn a_component_has_functions_of_its_own() {
    let mut s = Screen::start("../tests/screens/component_funcs.dnx");
    assert_eq!(s.words(), ["Count: 0", "ready"]);
    s.event("Button", "Add", "onClick", "null");
    assert_eq!(s.words(), ["Count: 2", "ready"]);
    s.event("Button", "Load", "onClick", "null");
    assert_eq!(s.words(), ["Count: 42", "loaded"]);
}

/// A phone's sign-in sheet: the handler waits while the host shows it (the
/// answer asks for it), the screen goes on meanwhile, and the host's answer
/// carries the handler on. A timer asks the host to wake the core.
#[test]
fn a_phone_signs_in_through_its_host() {
    let mut s = Screen::start_with("../tests/screens/phone_signin.dnx", &[("ELYSIUM_SIGNIN", "host")]);
    s.send(r#"event 0 $size {"w": 390, "h": 844, "app": "com.Example.Notes"}"#);
    s.event("Button", "Sign in", "onClick", "null");
    assert_eq!(s.words()[0], "waiting");
    assert_eq!(s.words()[2], "com.example.notes:/auth/done");
    let ask = s.reply["asks"][0].clone();
    assert_eq!(ask["kind"], "signin", "{}", s.reply);
    assert_eq!(ask["scheme"], "com.example.notes");
    let url = ask["url"].as_str().unwrap().to_string();
    assert!(url.starts_with("https://accounts.example.com/authorize?client_id=abc&redirect_uri=com.example.notes%3A%2Fauth%2Fdone&state="), "{}", url);
    let state = url.rsplit("state=").next().unwrap().to_string();
    // While the sheet is up, the screen goes on: a timer, and the wake it asks for.
    s.event("Button", "Tick", "onClick", "null");
    let wake = s.reply["wake"].as_i64().expect("a wake for the timer");
    assert!(wake <= 30, "{}", wake);
    std::thread::sleep(std::time::Duration::from_millis(40));
    s.send("event 0 $wake null");
    assert_eq!(s.words()[1], "ticks 1");
    assert_eq!(s.words()[0], "waiting");
    assert!(s.reply["wake"].is_null(), "nothing left to wake for: {}", s.reply);
    // The provider sends the sheet back to the app's scheme.
    let id = ask["id"].as_i64().unwrap();
    s.send(&format!(r#"event 0 $answer {{"id": {}, "value": {{"url": "com.example.notes:/auth/done?code=xyz&state={}"}}}}"#, id, state));
    assert_eq!(s.words()[0], "signed in at /auth/done with xyz");
    // A sheet the user closes, and an answer with someone else's state.
    s.event("Button", "Sign in", "onClick", "null");
    let id = s.reply["asks"][0]["id"].as_i64().unwrap();
    s.send(&format!(r#"event 0 $answer {{"id": {}, "value": {{"error": "closed"}}}}"#, id));
    assert_eq!(s.words()[0], "not signed in: closed");
    s.event("Button", "Sign in", "onClick", "null");
    let id = s.reply["asks"][0]["id"].as_i64().unwrap();
    s.send(&format!(r#"event 0 $answer {{"id": {}, "value": {{"url": "com.example.notes:/auth/done?code=xyz&state=other"}}}}"#, id));
    assert_eq!(s.words()[0], "not signed in: state differs");
}

/// A <Float> on a native screen: nothing floats natively yet, so opening
/// one runs its onUnavailable (once), and the screen shows what it changed.
#[test]
fn a_float_says_it_cant_float_natively() {
    let mut s = Screen::start("../tests/screens/float.dnx");
    assert_eq!(s.words()[0], "not floating");
    s.event("Button", "Float", "onClick", "null");
    assert_eq!(s.words()[0], "can't float here");
    assert_eq!(s.find("Float", "")["args"]["open"], false);
}
