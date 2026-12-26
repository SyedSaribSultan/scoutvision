//! Plays films through the C functions alone, without a picture and without a sound, on a Mac or on Linux.
//! checks/engine-mpv.sh and checks/linux.sh start it: play <folder for pictures> <film>...

#[cfg(windows)]
fn main() {
    println!("skipped: this check runs on a Mac or on Linux");
}

#[cfg(unix)]
fn main() {
    check::main();
}

#[cfg(unix)]
mod check {
    #[cfg(target_os = "macos")]
    use std::ffi::c_void;
    use std::ffi::{c_char, CStr, CString};
    use std::sync::Mutex;
    use std::time::{Duration, Instant};

    use scoutvision_engine_mpv::*;
    use serde_json::{json, Value};

    #[cfg(target_os = "macos")]
    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        static kCFRunLoopDefaultMode: *const c_void;
        fn CFRunLoopRunInMode(mode: *const c_void, seconds: f64, once: u8) -> i32;
    }

    static EVENTS: Mutex<Vec<Value>> = Mutex::new(vec![]);
    static FAILED: Mutex<u32> = Mutex::new(0);

    extern "C" fn on_event(text: *const c_char) {
        let event: Value = serde_json::from_str(&unsafe { CStr::from_ptr(text) }.to_string_lossy()).unwrap();
        // An event may lead to a call. That must not hang.
        let _ = snapshot();
        EVENTS.lock().unwrap().push(event);
    }

    fn take(text: *mut c_char) -> Option<String> {
        if text.is_null() {
            return None;
        }
        let owned = unsafe { CStr::from_ptr(text) }.to_string_lossy().into_owned();
        unsafe { sv_free(text) };
        Some(owned)
    }
    fn c(text: impl ToString) -> CString {
        CString::new(text.to_string()).unwrap()
    }
    fn snapshot() -> Value {
        serde_json::from_str(&take(sv_snapshot()).unwrap()).unwrap()
    }
    fn send(command: Value) {
        unsafe { sv_command(c(command).as_ptr()) };
    }
    fn events() -> Vec<Value> {
        EVENTS.lock().unwrap().clone()
    }
    fn of(kind: &str, from: usize) -> Vec<Value> {
        events().into_iter().skip(from).filter(|event| event["type"] == kind).collect()
    }
    fn mark() -> usize {
        EVENTS.lock().unwrap().len()
    }
    fn position() -> f64 {
        snapshot()["position"].as_f64().unwrap()
    }
    fn state() -> String {
        snapshot()["state"].as_str().unwrap().into()
    }
    fn check(passed: bool, what: &str, detail: impl ToString) {
        println!("{}{what}: {}", if passed { "ok      " } else { "FAILED  " }, detail.to_string().chars().take(300).collect::<String>());
        *FAILED.lock().unwrap() += u32::from(!passed);
    }
    fn run(seconds: f64) {
        let end = Instant::now() + Duration::from_secs_f64(seconds);
        while Instant::now() < end {
            turn();
        }
    }
    /// Lets the main thread do what waits for it.
    #[cfg(target_os = "macos")]
    fn turn() {
        unsafe { CFRunLoopRunInMode(kCFRunLoopDefaultMode, 0.01, 1) };
    }
    #[cfg(target_os = "linux")]
    fn turn() {
        if !gtk::glib::MainContext::default().iteration(false) {
            std::thread::sleep(Duration::from_millis(2));
        }
    }
    fn wait(seconds: f64, done: impl Fn() -> bool) -> bool {
        let end = Instant::now() + Duration::from_secs_f64(seconds);
        while !done() {
            if Instant::now() > end {
                return false;
            }
            run(0.02);
        }
        true
    }
    fn open(path: &str, start: f64, audio: &Value, subtitle: Value, files: Value) {
        let film = json!({"path": path, "title": "Test film", "subtitle": null, "startPosition": start, "audioId": audio, "subtitleId": subtitle,
            "externalSubtitles": files, "heights": false, "clearVoices": "off", "nightSound": false, "volume": 0.5, "muted": false});
        unsafe { sv_open(c(film).as_ptr()) };
    }
    fn seek(to: f64, wanted: &str, what: &str) {
        let (from, asked) = (mark(), Instant::now());
        send(json!({"type": "seek", "position": to, "exact": true}));
        let there = wait(15.0, || state() == wanted && (position() - to).abs() < 0.5);
        run(0.2);
        let said = of("position", from).last().and_then(|event| event["position"].as_f64()).unwrap_or(-1.0);
        check(there && (said - to).abs() < 1.0, what, format!("{:.2} for {to:.2}, event {said:.2}, after {:.2} s", position(), asked.elapsed().as_secs_f64()));
    }

    pub fn main() {
        let mut args = std::env::args().skip(1).filter(|arg| !arg.starts_with('-'));
        let Some(folder) = args.next() else { return println!("skipped: start it with checks/engine-mpv.sh") };
        assert!(std::env::var_os("SV_MUTE").is_some(), "SV_MUTE=1 is missing");
        let error = take(unsafe { sv_attach(std::ptr::null_mut(), on_event) });
        check(error.is_none(), "starts", error.unwrap_or_default());
        let films: Vec<_> = args.collect();
        for (number, film) in films.iter().enumerate() {
            println!("\n{}", film.rsplit('/').next().unwrap());
            play(film, &format!("{folder}/{}", number + 1));
        }
        if std::env::var_os("ODD").is_some() {
            println!("\nOdd cases");
            odd(&films[0], &folder);
        }
        let failed = *FAILED.lock().unwrap();
        println!("\n{failed} failed");
        std::process::exit(i32::from(failed > 0));
    }

    fn play(film: &str, output: &str) {
        let asked = Instant::now();
        let probe: Value = serde_json::from_str(&take(unsafe { sv_probe(c(film).as_ptr()) }).unwrap()).unwrap();
        println!("        probe took {:.2} s", asked.elapsed().as_secs_f64());
        println!("        picture {}", probe["picture"]);
        for track in probe["audio"].as_array().into_iter().flatten() {
            println!("        sound {} {} {} {}ch {} {}", track["id"], track["language"], track["codec"], track["channels"], track["profile"], track["objects"]);
        }
        for track in probe["subtitles"].as_array().into_iter().flatten().take(6) {
            println!("        subtitles {} {} {} {}", track["id"], track["language"], track["codec"], track["title"]);
        }
        let length = probe["duration"].as_f64().unwrap_or(0.0);
        check(length > 60.0, "length", length);
        let start = (length * 0.2).round();

        // A cue every 5 s with its own number, so a wrong time shows at once.
        let file = format!("{output} Test, one.en.srt");
        let stamp = |t: usize| format!("{:02}:{:02}:{:02},000", t / 3600, t / 60 % 60, t % 60);
        let lines: String = (0..length as usize / 5)
            .map(|n| format!("{}\n{} --> {}\n{{\\an8}}<i>Line</i> <font color=\"#ff8000\">{}</font>\n\n", n + 1, stamp(n * 5), stamp(n * 5 + 2), n * 5))
            .collect();
        std::fs::write(&file, lines).unwrap();
        let beside = json!([{"id": 10000, "path": file, "language": "eng", "isForced": false, "isHearingImpaired": true}]);

        let (from, asked) = (mark(), Instant::now());
        open(film, start, &probe["audio"][0]["id"], json!(10000), beside);
        let started = wait(20.0, || state() == "playing" && !of("firstFrame", from).is_empty());
        check(started, "plays", format!("after {:.2} s", asked.elapsed().as_secs_f64()));
        check((position() - start).abs() < 3.0, "starts where asked", format!("{:.2} for {start}", position()));
        let positions = of("position", from);
        check(positions.iter().all(|event| (event["position"].as_f64().unwrap() - start).abs() < 3.0), "no position of anything else", positions.len());
        run(1.5);
        let now = snapshot();
        check(now["audio"] == probe["audio"], "sound tracks as in the probe", now["audio"].as_array().map_or(0, Vec::len));
        let ids = |list: &Value| list.as_array().unwrap().iter().map(|track| track["id"].as_i64().unwrap()).collect::<Vec<_>>();
        let mut wanted = ids(&probe["subtitles"]);
        wanted.push(10000);
        check(ids(&now["subtitles"]) == wanted, "subtitle tracks as in the probe, and the file beside", ids(&now["subtitles"]).len());
        check(now["subtitleId"] == 10000 && now["subtitles"].as_array().unwrap().last().unwrap()["isHearingImpaired"] == true, "the file beside is on from the start", &now["subtitleId"]);
        check(now["audioId"] == probe["audio"][0]["id"], "the chosen sound", &now["audioId"]);
        check(now["chapters"] == probe["chapters"], "chapters", now["chapters"].as_array().map_or(0, Vec::len));
        check(of("picture", from).len() == 1 && of("sound", from).len() == 1, "one word on picture and sound", format!("{} {}", now["picture"]["shown"], now["sound"]));

        // The clock.
        let (from, before, clock) = (mark(), position(), Instant::now());
        run(4.0);
        let (ran, passed) = (position() - before, clock.elapsed().as_secs_f64());
        let count = of("position", from).len();
        check((14..=18).contains(&count) && (ran - passed).abs() < 0.3, "the clock", format!("{count} positions, {ran:.2} s in {passed:.2} s"));

        // Lines, each on time.
        let from = mark();
        let shown_now = || snapshot()["position"].as_f64().unwrap();
        let mut late: f64 = 0.0;
        let mut seen = 0;
        let end = Instant::now() + Duration::from_secs(11);
        let mut known = from;
        while Instant::now() < end {
            run(0.01);
            for event in of("cues", known) {
                if let Some(cue) = event["cues"].as_array().unwrap().first() {
                    let runs = cue["body"]["runs"].as_array().unwrap();
                    let number: f64 = runs.last().unwrap()["text"].as_str().unwrap().parse().unwrap_or(-1.0);
                    let right = number == cue["start"].as_f64().unwrap() && cue["body"]["align"] == 8 && runs[0]["italic"] == true
                        && runs.last().unwrap()["color"] == "#FF8000";
                    if !right { check(false, "a line", cue) }
                    late = late.max(shown_now() - number);
                    seen += 1;
                }
            }
            known = mark();
        }
        check((2..=3).contains(&seen) && late < 0.2, "lines come on time, with style and place", format!("{seen} lines, at most {late:.3} s late"));

        // Pause and jumps.
        send(json!({"type": "pause"}));
        check(wait(2.0, || state() == "paused"), "pauses", "");
        run(0.3);
        let (from, standing) = (mark(), position());
        run(1.0);
        let said: Vec<_> = events().into_iter().skip(from).collect();
        check(said.is_empty() && position() == standing, "silent while paused", json!(said));
        seek(start + 60.0, "paused", "jumps while paused");
        run(0.5);
        send(json!({"type": "toggle"}));
        check(wait(3.0, || state() == "playing"), "plays again", "");
        seek((length * 0.5).round(), "playing", "jumps while playing");
        send(json!({"type": "speed", "speed": 1.5}));
        run(0.5);
        let (before, clock) = (position(), Instant::now());
        run(2.0);
        let rate = (position() - before) / clock.elapsed().as_secs_f64();
        check((rate - 1.5).abs() < 0.15, "speed", format!("{rate:.2}"));
        send(json!({"type": "speed", "speed": 1.0}));
        send(json!({"type": "volume", "volume": 0.8}));
        send(json!({"type": "mute", "muted": true}));
        check(snapshot()["volume"] == 0.8 && snapshot()["muted"] == true, "volume and mute", "");
        send(json!({"type": "mute", "muted": false}));

        // Every sound track, playing and paused.
        for track in probe["audio"].as_array().unwrap().iter().rev().take(4) {
            let (from, before) = (mark(), position());
            send(json!({"type": "audioTrack", "id": track["id"]}));
            let there = wait(5.0, || snapshot()["audioId"] == track["id"]);
            run(0.8);
            let steps: Vec<_> = of("position", from).iter().map(|event| event["position"].as_f64().unwrap()).collect();
            check(there && state() == "playing" && steps.iter().all(|step| (step - before).abs() < 4.0) && of("picture", from).is_empty(),
                &format!("sound track {}", track["id"]), &snapshot()["sound"]);
        }

        // Clear voices and night sound. A filter mpv does not take would stop the sound, and with it the clock.
        for (voices, night) in [("some", false), ("more", true), ("off", true), ("off", false)] {
            let (from, before, clock) = (mark(), position(), Instant::now());
            send(json!({"type": "shapeSound", "clearVoices": voices, "nightSound": night}));
            run(1.5);
            let (ran, passed) = (position() - before, clock.elapsed().as_secs_f64());
            check(state() == "playing" && of("error", from).is_empty() && (ran - passed).abs() < 0.4, &format!("voices {voices}, night {night}"), format!("{ran:.2} s in {passed:.2} s"));
        }
        send(json!({"type": "fade", "level": 0.5}));
        check(snapshot()["volume"] == 0.8, "fading leaves the volume as it was set", &snapshot()["volume"]);
        send(json!({"type": "fade", "level": 1.0}));

        // Subtitles.
        for codec in ["pgs", "vobsub", "subrip", "ass"] {
            let Some(track) = probe["subtitles"].as_array().unwrap().iter().find(|t| t["codec"] == codec && !t["title"].as_str().unwrap_or("").to_lowercase().contains("forced")) else { continue };
            let from = mark();
            send(json!({"type": "subtitleTrack", "slot": "main", "id": track["id"]}));
            check(wait(3.0, || snapshot()["subtitleId"] == track["id"]), &format!("{codec} subtitles"), &track["id"]);
            if track["kind"] == "text" {
                let has_line = || of("cues", from).iter().any(|event| event["slot"] == "main" && event["cues"].as_array().unwrap().iter().any(|cue| cue["body"]["runs"][0]["color"] != "#FF8000"));
                let mut there = false;
                for _ in 0..6 {
                    there = wait(5.0, has_line);
                    if there { break }
                    send(json!({"type": "seek", "position": position() + 60.0, "exact": true}));
                }
                let lines = of("cues", from);
                check(there, "a line of it", lines.iter().rev().find(|event| !event["cues"].as_array().unwrap().is_empty()).cloned().unwrap_or_default());
            }
        }
        send(json!({"type": "subtitleTrack", "slot": "second", "id": 10000}));
        check(wait(3.0, || snapshot()["secondSubtitleId"] == 10000), "the second language", &snapshot()["subtitleId"]);
        let from = mark();
        send(json!({"type": "subtitleDelay", "seconds": 1.5}));
        let moved = wait(8.0, || of("cues", from).iter().any(|event| event["slot"] == "second" && event["cues"].as_array().unwrap().iter().any(|cue| {
            let number: f64 = cue["body"]["runs"].as_array().unwrap().last().unwrap()["text"].as_str().unwrap().parse().unwrap_or(-9.0);
            (cue["start"].as_f64().unwrap() - number - 1.5).abs() < 0.01 && position() >= number + 1.4
        })));
        check(moved, "a delay moves the lines", "");
        send(json!({"type": "subtitleDelay", "seconds": 0.0}));
        for slot in ["main", "second"] {
            send(json!({"type": "subtitleTrack", "slot": slot, "id": null}));
        }
        let last = |slot: &str| of("cues", 0).into_iter().rfind(|event| event["slot"] == slot).map_or(0, |event| event["cues"].as_array().unwrap().len());
        check(wait(3.0, || snapshot()["subtitleId"].is_null() && snapshot()["secondSubtitleId"].is_null() && last("main") == 0 && last("second") == 0), "both turn off", "");
        let added = format!("{output} Added.srt");
        std::fs::write(&added, "1\n00:00:00,000 --> 09:00:00,000\nAdded\n").unwrap();
        send(json!({"type": "addSubtitle", "path": added}));
        check(wait(3.0, || snapshot()["subtitleId"] == 20000 && last("main") == 1), "a file added while watching", &snapshot()["subtitleId"]);

        // Pictures, while the film plays on.
        for (name, seconds) in [("still", length * 0.35), ("preview", length * 0.6), ("cover", length)] {
            let path = format!("{output} {name}.jpg");
            let (film, out) = (film.to_owned(), path.clone());
            let (asked, before) = (Instant::now(), position());
            let work = std::thread::spawn(move || {
                let (film, out) = (c(film), c(out));
                let make = match name {
                    "still" => sv_still,
                    "preview" => sv_preview,
                    _ => sv_cover,
                };
                take(unsafe { make(film.as_ptr(), seconds, out.as_ptr()) })
            });
            while !work.is_finished() {
                run(0.05);
            }
            let (error, took) = (work.join().unwrap(), asked.elapsed().as_secs_f64());
            let size = std::fs::metadata(&path).map_or(0, |file| file.len());
            check(error.is_none() && size > 2000 && (position() - before - took).abs() < 0.5, name, format!("{size} bytes in {took:.2} s {}", error.unwrap_or_default()));
        }

        // The end, and on from there.
        send(json!({"type": "seek", "position": length - 2.0, "exact": true}));
        check(wait(12.0, || state() == "ended"), "ends", format!("{:.2} of {length:.2}", position()));
        send(json!({"type": "play"}));
        check(wait(6.0, || state() == "playing" && position() < 5.0), "plays again from the beginning", format!("{:.2}", position()));
        let from = mark();
        send(json!({"type": "stop"}));
        run(0.8);
        check(state() == "idle" && of("error", from).is_empty() && of("position", from).is_empty(), "stops", state());
    }

    fn odd(film: &str, folder: &str) {
        let none = Value::Null;
        for (name, bytes, kinds) in [("missing.mkv", None, vec!["notFound"]), ("broken.mkv", Some(vec![7u8; 300_000]), vec!["cannotOpen", "unsupported"])] {
            let path = format!("{folder}/{name}");
            if let Some(bytes) = bytes {
                std::fs::write(&path, bytes).unwrap();
            }
            let answer = take(unsafe { sv_probe(c(&path).as_ptr()) }).unwrap();
            check(answer.contains("\"error\""), &format!("the probe of {name}"), answer);
            let from = mark();
            open(&path, 0.0, &none, json!(null), json!([]));
            wait(8.0, || state() == "error");
            let error = of("error", from).last().map_or(json!({}), |event| event["error"].clone());
            check(state() == "error" && kinds.iter().any(|kind| error["kind"] == *kind), name, &error);
        }
        // Films opened over each other, without the probe the shell makes.
        let from = mark();
        for start in [100.0, 200.0, 300.0] {
            open(film, start, &none, json!(null), json!([]));
        }
        send(json!({"type": "seek", "position": 400.0, "exact": true}));
        let there = wait(10.0, || state() == "playing" && (position() - 400.0).abs() < 1.0);
        check(there && of("error", from).is_empty(), "the last of three films opened at once, and a jump asked for while it loads", format!("{:.2}", position()));
        open(film, 500.0, &none, json!(null), json!([]));
        send(json!({"type": "stop"}));
        run(1.0);
        check(state() == "idle", "stopped while it loads", state());
    }
}
