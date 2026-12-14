//! PROTOTYPE, throwaway. Answers issue #8: can our app write to the DualSense while ACE uses it
//! through Steam Input? Run `controller-sharing.exe`, or add `--sim` to try it with no controller.

mod report;
mod win;

use report::*;
use std::collections::HashMap;
use std::fs::File;
use std::io::{BufRead, BufWriter, Write};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::SeqCst};
use std::sync::{Arc, Mutex, OnceLock, mpsc};
use std::thread::sleep;
use std::time::Duration;
use win::{Pad, Sim, now};

const BRAKE: [u8; 10] = [3, 4, 4, 5, 6, 6, 7, 7, 8, 8];
const THROTTLE: [u8; 10] = [1, 1, 2, 2, 2, 3, 3, 3, 4, 4];
const MAGENTA: [u8; 3] = [255, 0, 160];
const UNKNOWN: u32 = 999;

/// The desk test showed that any report without rumble flags stops rumble. So the choices are to
/// leave the grips alone and accept that, or to own the grips and send our own rumble every time.
/// Name, flags 0, flags 2, motor strength.
const VARIANTS: [(&str, u8, u8, u8); 2] = [
    ("triggers only", 0x0C, 0x00, 0),
    ("triggers + our own gentle, steady rumble", 0x0E, 0x04, 0x50),
];

struct Core {
    dir: PathBuf,
    sim: Option<Arc<Mutex<Sim>>>,
    path: Mutex<Option<String>>,
    writer: Mutex<Option<Pad>>,
    samples: Mutex<Vec<Sample>>,
    label: Mutex<String>,
    log: Mutex<File>,
    throttle: Mutex<HashMap<&'static str, (u64, u32)>>,
    expected: AtomicU32, // effect byte we last asked for, or UNKNOWN
    last_write: AtomicU64,
    tag: AtomicU32,
    foreign: AtomicU32,
    moved: AtomicU32, // times the active effect stopped matching ours
    mutes: AtomicU32,
    errors: AtomicU32,
    variant: AtomicU32,
    poll_ace: AtomicBool,
}

static CORE: OnceLock<Core> = OnceLock::new();
fn core() -> &'static Core {
    CORE.get().unwrap()
}

/// Print a line and save it to events.log.
fn say(text: impl AsRef<str>) {
    let line = format!("{} {}", win::clock(), text.as_ref());
    println!("\r{line:<100}");
    let _ = writeln!(core().log.lock().unwrap(), "{:.3}s {line}", now() as f64 / 1e6);
}

/// Print at most one line a second of each kind.
fn say_throttled(kind: &'static str, text: String) {
    let mut t = core().throttle.lock().unwrap();
    let (last, skipped) = t.entry(kind).or_insert((0, 0));
    if *last != 0 && now() - *last < 1_000_000 {
        *skipped += 1;
        return;
    }
    let extra = if *skipped > 0 { format!(" (+{skipped} more)") } else { String::new() };
    (*last, *skipped) = (now(), 0);
    drop(t);
    say(format!("{text}{extra}"));
}

fn effects(b: u8) -> String {
    let name = |n: u8| match n {
        0 => "off",
        1 => "weight",
        2 => "click",
        3 => "vibration",
        _ => "?",
    };
    format!("L2 {}, R2 {}", name(b >> 4), name(b & 15))
}

fn open_writer() -> bool {
    let c = core();
    let pad = if let Some(s) = &c.sim {
        Some(Pad::Sim(s.clone()))
    } else {
        let path = c.path.lock().unwrap().clone();
        let found = win::find().into_iter().find(|f| Some(&f.path) == path.as_ref());
        found.and_then(|f| {
            Pad::writer(&f.path, f.output_len)
                .map_err(|e| say_throttled("open-w", format!("Can't open for writing: {e}")))
                .ok()
        })
    };
    let ok = pad.is_some();
    *c.writer.lock().unwrap() = pad;
    ok
}

/// Sign and send one report. Returns the signature.
fn send(mut out: Out) -> u32 {
    let c = core();
    let guard = c.writer.lock().unwrap();
    out.tag = TAG | (c.tag.fetch_add(1, SeqCst) & !TAG_MASK);
    if out.flags0 & 0x0C == 0x0C {
        c.expected.store((effect_id(&out.left) << 4 | effect_id(&out.right)) as u32, SeqCst);
    }
    c.last_write.store(now(), SeqCst);
    if let Some(Err(e)) = guard.as_ref().map(|w| w.write(&out)) {
        c.errors.fetch_add(1, SeqCst);
        drop(guard);
        say_throttled("write", format!("Write failed: {e}"));
    }
    out.tag
}

fn triggers(left: [u8; 11], right: [u8; 11]) -> Out {
    let (_, flags0, flags2, motor) = VARIANTS[core().variant.load(SeqCst) as usize];
    Out { flags0, flags2, motors: (motor, motor), ..Out::triggers(left, right) }
}

fn release() {
    send(Out::triggers(OFF, OFF));
}

// ---------- Background threads ----------

fn read_loop() {
    let c = core();
    let mut csv = BufWriter::new(File::create(c.dir.join("hid.csv")).unwrap());
    let _ = writeln!(
        csv,
        "t_us,label,seq,l2,r2,mute,ax,ay,az,clock,status_r,status_l,echo,effect,last_write_us"
    );
    loop {
        let pad = match &c.sim {
            Some(s) => Some(Pad::Sim(s.clone())),
            None => c.path.lock().unwrap().as_ref().and_then(|p| {
                Pad::reader(p)
                    .map_err(|e| say_throttled("open-r", format!("Can't open for reading: {e}")))
                    .ok()
            }),
        };
        let Some(pad) = pad else {
            sleep(Duration::from_millis(500));
            continue;
        };
        if c.writer.lock().unwrap().is_none() {
            open_writer();
        }
        let mut prev: Option<Sample> = None;
        let mut reported = 0;
        let mut buf = [0u8; 64];
        loop {
            let n = match pad.read(&mut buf) {
                Ok(n) => n,
                Err(e) => {
                    say(format!("Controller lost: {e}"));
                    c.expected.store(UNKNOWN, SeqCst);
                    *c.writer.lock().unwrap() = None;
                    break;
                }
            };
            let Some(s) = parse(now(), &buf[..n]) else { continue };
            watch_changes(prev, s, &mut reported);
            let _ = writeln!(
                csv,
                "{},{},{},{},{},{},{},{},{},{},{},{},{:08X},{:02X},{}",
                s.t,
                c.label.lock().unwrap(),
                s.seq,
                s.l2,
                s.r2,
                s.mute as u8,
                s.accel[0],
                s.accel[1],
                s.accel[2],
                s.clock,
                s.status_r,
                s.status_l,
                s.echo,
                s.effect,
                c.last_write.load(SeqCst)
            );
            if s.seq == 0 {
                let _ = csv.flush(); // about once a second, so a crash loses little
            }
            c.samples.lock().unwrap().push(s);
            prev = Some(s);
        }
        sleep(Duration::from_millis(500));
    }
}

fn watch_changes(prev: Option<Sample>, s: Sample, reported: &mut u8) {
    let c = core();
    let Some(p) = prev else {
        say(format!(
            "Controller connected. Active effects: {}. Last signature: {:08X}",
            effects(s.effect),
            s.echo
        ));
        *reported = s.effect;
        return;
    };
    if s.mute && !p.mute {
        c.mutes.fetch_add(1, SeqCst);
        say("** mute button pressed (marker)");
    }
    if s.echo != p.echo && s.echo & TAG_MASK != TAG {
        c.foreign.fetch_add(1, SeqCst);
        say_throttled(
            "foreign",
            format!("Another program wrote to the controller (signature {:08X})", s.echo),
        );
    }
    // Ignore the moments just after our own write, while the controller catches up.
    if s.effect != *reported && now() - c.last_write.load(SeqCst) > 100_000 {
        let want = c.expected.load(SeqCst);
        if want != UNKNOWN && s.effect as u32 != want {
            c.moved.fetch_add(1, SeqCst);
            let text = format!(
                "Active effects changed to {}, but we asked for {}",
                effects(s.effect),
                effects(want as u8)
            );
            say_throttled("effect", text);
        } else if want == UNKNOWN {
            say_throttled("effect", format!("Active effects are now {}", effects(s.effect)));
        }
        *reported = s.effect;
    }
}

/// Save ACE's own pedal values, to compare with the controller's.
fn ace_loop() {
    let c = core();
    let mut csv = BufWriter::new(File::create(c.dir.join("ace.csv")).unwrap());
    let _ = writeln!(csv, "t_us,label,packet,gas,brake");
    let (mut page, mut last, mut flushed) = (None, 0, 0);
    loop {
        if !c.poll_ace.load(SeqCst) {
            page = None; // never hold ACE's page open longer than needed
            sleep(Duration::from_millis(200));
            continue;
        }
        if page.is_none() {
            page = win::Ace::open();
            if page.is_some() {
                say("Found ACE's telemetry");
            } else {
                sleep(Duration::from_millis(500));
                continue;
            }
        }
        let (packet, gas, brake) = page.as_ref().unwrap().read();
        if packet != last {
            let label = c.label.lock().unwrap().clone();
            let _ = writeln!(csv, "{},{label},{packet},{gas:.4},{brake:.4}", now());
            last = packet;
        }
        if now() - flushed > 1_000_000 {
            let _ = csv.flush();
            flushed = now();
        }
        sleep(Duration::from_millis(1));
    }
}

// ---------- Helpers for tests ----------

struct Ui {
    lines: mpsc::Receiver<String>,
    voice: mpsc::Sender<String>,
    scripted: bool,
}

impl Ui {
    fn line(&self) -> String {
        match self.lines.recv() {
            Ok(l) => l,
            Err(_) => quit("input closed"),
        }
    }
    fn ask(&self, question: &str) -> String {
        self.drain();
        println!("\n? {question}");
        print!("> ");
        let _ = std::io::stdout().flush();
        let answer = self.line();
        say(format!("Q: {question} A: {answer}"));
        answer
    }
    fn drain(&self) {
        while !self.scripted && self.lines.try_recv().is_ok() {}
    }
    fn speak(&self, text: &str) {
        say(format!("[voice] {text}"));
        let _ = self.voice.send(text.into());
    }
    /// Show live state until Enter is pressed.
    fn until_enter(&self) {
        self.drain();
        while let Err(mpsc::RecvTimeoutError::Timeout) =
            self.lines.recv_timeout(Duration::from_millis(250))
        {
            status();
        }
    }
    /// Wait for the mute button or Enter.
    fn until_go(&self) {
        self.drain();
        let start = core().mutes.load(SeqCst);
        while core().mutes.load(SeqCst) == start
            && self.lines.recv_timeout(Duration::from_millis(50)).is_err()
        {}
    }
}

fn status() {
    let c = core();
    let s = c.samples.lock().unwrap().last().copied().unwrap_or_default();
    let live = if now().saturating_sub(s.t) < 500_000 { "live" } else { "NO INPUT" };
    print!(
        "\r  {live} | pedals L2 {:3} R2 {:3} | active: {:<28} | other writers seen {} ",
        s.l2,
        s.r2,
        effects(s.effect),
        c.foreign.load(SeqCst)
    );
    let _ = std::io::stdout().flush();
}

fn label(text: &str) {
    *core().label.lock().unwrap() = text.into();
}

fn ms(n: u64) {
    sleep(Duration::from_millis(n));
}

fn since(t: u64) -> Vec<Sample> {
    let s = core().samples.lock().unwrap();
    s[s.partition_point(|x| x.t < t)..].to_vec()
}

/// How much the accelerometer jumps between reports. Rumble raises this sharply.
fn shake(samples: &[Sample]) -> f64 {
    let jumps: i64 = samples
        .windows(2)
        .map(|w| (0..3).map(|i| (w[1].accel[i] as i64 - w[0].accel[i] as i64).abs()).sum::<i64>())
        .sum();
    jumps as f64 / samples.len().saturating_sub(1).max(1) as f64
}

fn measure(for_ms: u64) -> f64 {
    let t = now();
    ms(for_ms);
    shake(&since(t))
}

fn input_health(samples: &[Sample]) -> String {
    if samples.len() < 2 {
        return "no input reports".into();
    }
    let missed: u32 =
        samples.windows(2).map(|w| w[1].seq.wrapping_sub(w[0].seq).wrapping_sub(1) as u32).sum();
    let gap = samples.windows(2).map(|w| w[1].t - w[0].t).max().unwrap();
    let secs = (samples[samples.len() - 1].t - samples[0].t) as f64 / 1e6;
    format!(
        "{:.0} input reports/s, {missed} missed, longest gap {:.1} ms",
        samples.len() as f64 / secs,
        gap as f64 / 1e3
    )
}

fn spread(mut v: Vec<f64>) -> String {
    if v.is_empty() {
        return "never seen".into();
    }
    v.sort_by(f64::total_cmp);
    format!(
        "median {:.1} ms, worst {:.1} ms, seen {} times",
        v[v.len() / 2],
        v[v.len() - 1],
        v.len()
    )
}

// ---------- Tests ----------

/// Everything that can be measured with the controller on a desk and no game.
fn bench(ui: &Ui) {
    println!("\nPut the controller flat on the desk and don't touch it until this finishes.");
    println!("It takes about 90 seconds and will buzz on and off. Press Enter to start.");
    ui.line();
    ms(1500);

    label("bench-readback");
    say("--- 1. Does the controller report our effects and signature back?");
    for (name, e) in [
        ("off", OFF),
        ("weight", weight(BRAKE)),
        ("click", WEAPON),
        ("vibration", vibrate([0, 0, 0, 0, 0, 0, 1, 1, 1, 1], 15)),
        ("off", OFF),
    ] {
        let tag = send(Out::triggers(e, e));
        ms(300);
        let s = since(now() - 50_000).last().copied().unwrap_or_default();
        say(format!(
            "sent {name:<9} -> active {}, status L {:02X} R {:02X}, signature {}",
            effects(s.effect),
            s.status_l,
            s.status_r,
            if s.echo == tag { "ours".into() } else { format!("{:08X}", s.echo) }
        ));
    }

    label("bench-latency");
    say("--- 2. How long until a trigger write takes effect?");
    let (mut by_tag, mut by_effect) = (vec![], vec![]);
    for n in 0..60u64 {
        let e = if n % 2 == 0 { weight(THROTTLE) } else { WEAPON };
        let t = now();
        let tag = send(Out::triggers(e, e));
        ms(60 + n % 7);
        let got = since(t);
        let id = effect_id(&e) * 0x11;
        by_tag.extend(got.iter().find(|s| s.echo == tag).map(|s| (s.t - t) as f64 / 1e3));
        by_effect.extend(got.iter().find(|s| s.effect == id).map(|s| (s.t - t) as f64 / 1e3));
    }
    say(format!("signature came back: {}", spread(by_tag)));
    say(format!("effect became active: {}", spread(by_effect)));

    label("bench-replaced");
    say("--- 3. Can we tell when someone else replaces our effect? (expect warnings here)");
    let (foreign, moved) = (core().foreign.load(SeqCst), core().moved.load(SeqCst));
    for n in 0..5 {
        send(Out::triggers(weight(BRAKE), weight(THROTTLE)));
        ms(250);
        // Same handle, but unsigned: to the controller it's just another report.
        if let Some(w) = core().writer.lock().unwrap().as_ref() {
            let e = if n < 3 { OFF } else { weight([2; 10]) };
            let _ = w.write(&Out::triggers(e, e));
        }
        ms(350);
    }
    say(format!(
        "of 5 replacements, spotted {} by signature and {} of 3 by active effect",
        core().foreign.load(SeqCst) - foreign,
        core().moved.load(SeqCst) - moved
    ));
    release();
    ms(300);

    label("bench-rumble");
    say("--- 4. Which reports stop another program's rumble?");
    say("shake = accelerometer movement: at rest / rumbling / after the extra report");
    let trig = Out::triggers(weight(THROTTLE), weight(THROTTLE));
    let tests: [(&str, Option<Out>); 7] = [
        ("nothing (control)", None),
        ("triggers only 0C/00", Some(trig)),
        ("lightbar only", Some(Out::lightbar(MAGENTA))),
        ("triggers 0C/04", Some(Out { flags2: 0x04, ..trig })),
        ("triggers 0D/00", Some(Out { flags0: 0x0D, ..trig })),
        ("no flags at all", Some(Out::default())),
        ("triggers only, 60 a second", Some(trig)),
    ];
    for improved in [true, false] {
        say(format!("rumble started with {} flags:", if improved { "new" } else { "old" }));
        let stop = Out::rumble(improved, 0, 0);
        for (name, extra) in &tests {
            let mut cells = vec![];
            for _ in 0..2 {
                send(stop);
                ms(600);
                let rest = measure(300);
                send(Out::rumble(improved, 0x90, 0xC0));
                ms(350);
                let on = measure(400);
                if let Some(e) = extra {
                    for _ in 0..(if name.ends_with("second") { 30 } else { 1 }) {
                        send(*e);
                        if name.ends_with("second") {
                            ms(16);
                        }
                    }
                }
                ms(350);
                let after = measure(400);
                let verdict = if on < rest * 3.0 {
                    "couldn't sense the rumble"
                } else if after < rest + (on - rest) * 0.25 {
                    "STOPPED"
                } else if after < rest + (on - rest) * 0.75 {
                    "weaker"
                } else {
                    "kept going"
                };
                cells.push(format!("{rest:.0}/{on:.0}/{after:.0} {verdict}"));
            }
            say(format!("  {name:<27} {}", cells.join("   ")));
        }
        send(stop);
    }
    say("rumble sent once, then nothing for 8 seconds:");
    send(Out::rumble(true, 0x90, 0xC0));
    ms(400);
    let steps: Vec<_> = (0..8).map(|_| format!("{:.0}", measure(1000))).collect();
    say(format!("  shake each second: {}", steps.join(" ")));
    send(Out::rumble(true, 0, 0));
    ms(500);

    label("bench-rate");
    say("--- 5. Does writing as fast as possible disturb input?");
    let t = now();
    ms(3000);
    say(format!("not writing:  {}", input_health(&since(t))));
    let (t, mut n) = (now(), 0);
    while now() - t < 5_000_000 {
        let e = if n % 2 == 0 { weight(THROTTLE) } else { weight(BRAKE) };
        send(Out::triggers(e, e));
        n += 1;
    }
    say(format!("{} writes/s:  {}", n / 5, input_health(&since(t))));
    release();
    label("idle");
    say("Bench test finished.");
}

/// Write once, then only watch. Shows whether Steam, ACE or Windows undoes it.
fn hold(ui: &Ui) {
    let c = core();
    label("hold");
    c.poll_ace.store(true, SeqCst);
    let (foreign, moved) = (c.foreign.load(SeqCst), c.moved.load(SeqCst));
    send(Out { flags2: 0x02, light_setup: 0x02, ..Out::default() }); // wakes the lightbar
    send(triggers(weight(BRAKE), weight(THROTTLE)));
    send(Out::lightbar(MAGENTA));
    say("Wrote once: stiff brake, light throttle, magenta lightbar. Now only watching.");
    println!("Press the controller's mute button to mark any moment worth remembering.");
    println!("Come back here and press Enter to stop.\n");
    let t = now();
    ui.until_enter();
    let got = since(t);
    let want = c.expected.load(SeqCst);
    let held = got.iter().filter(|s| s.effect as u32 == want).count();
    println!();
    say(format!(
        "After {:.0} s: our effect was active in {:.1}% of reports. Other writers seen {}, effect \
         replaced {} times. {}",
        (now() - t) as f64 / 1e6,
        100.0 * held as f64 / got.len().max(1) as f64,
        c.foreign.load(SeqCst) - foreign,
        c.moved.load(SeqCst) - moved,
        input_health(&got)
    ));
    ui.ask("Was the brake still stiff at the end? Did it ever go soft?");
    ui.ask("What colour was the lightbar at the end, and when did it change?");
    c.poll_ace.store(false, SeqCst);
    label("idle");
}

/// Blind comparison: does writing triggers spoil ACE's rumble or input?
fn compare(ui: &Ui) {
    let c = core();
    let order: [u64; 8] = [0, 60, 1, 250, 1, 0, 250, 60];
    let each: u64 = if c.sim.is_some() { 1 } else { 12 };
    println!("\nThis runs 8 phases of {each} seconds. I won't say which ones write to the triggers.");
    if c.variant.load(SeqCst) == 0 {
        println!("1. Go to ACE and drive somewhere that rumbles all the time, such as on grass.");
    } else {
        println!("0. In ACE, set both vibration sliders to 0. The rumble you feel will be ours.");
        println!("1. Go to ACE and drive anywhere, including some kerbs and grass.");
    }
    println!("2. Press the controller's mute button to begin. A voice counts the phases.");
    println!("3. Keep going, and keep pressing and releasing both triggers.");
    println!("4. Press mute whenever the rumble stutters, weakens or stops.");
    c.poll_ace.store(true, SeqCst);
    label("compare-wait");
    ui.until_go();
    let mut rows = vec![];
    for (i, &rate) in order.iter().enumerate() {
        label(&format!("compare-{}-rate{rate}", i + 1));
        ui.speak(&format!("Phase {}", i + 1));
        let (t, mutes, foreign) = (now(), c.mutes.load(SeqCst), c.foreign.load(SeqCst));
        let end = t + each * 1_000_000;
        let mut n = 0u64;
        while now() < end {
            if rate == 0 {
                ms(20);
                continue;
            }
            // A small real change each time, as the finished app would send.
            let mut z = BRAKE;
            z[4] -= (n % 2) as u8;
            send(triggers(weight(z), weight(THROTTLE)));
            n += 1;
            let next = t + n * 1_000_000 / rate;
            sleep(Duration::from_micros(next.min(end).saturating_sub(now())));
        }
        let got = since(t);
        rows.push(format!(
            "phase {}: {rate:3} writes/s | mute presses {} | shake {:5.0} | other writers {:4} | {}",
            i + 1,
            c.mutes.load(SeqCst) - mutes,
            shake(&got),
            c.foreign.load(SeqCst) - foreign,
            input_health(&got)
        ));
    }
    ui.speak("Finished. You can stop.");
    release();
    label("idle");
    c.poll_ace.store(false, SeqCst);
    ui.ask("What were ACE's two vibration sliders set to?");
    ui.ask("Which phases felt wrong, and how?");
    ui.ask("Did ACE ever miss or delay a trigger, stick or button press?");
    say(format!("Results, sending {}:", VARIANTS[c.variant.load(SeqCst) as usize].0));
    for r in rows {
        say(format!("  {r}"));
    }
}

/// Reads only. Used after a crash, to see what clears a leftover effect.
fn observe(ui: &Ui) {
    let c = core();
    label("observe");
    c.expected.store(UNKNOWN, SeqCst);
    c.poll_ace.store(true, SeqCst);
    say("Observing only, writing nothing. Press Enter to stop.");
    ui.until_enter();
    println!();
    c.poll_ace.store(false, SeqCst);
    ui.ask("What did you do, and what released the triggers?");
    label("idle");
}

fn crash(ui: &Ui, watchdog: bool) {
    label("crash");
    if watchdog {
        let exe = std::env::current_exe().unwrap();
        let path = core().path.lock().unwrap().clone().unwrap_or_default();
        let child = std::process::Command::new(exe)
            .args(["--watchdog", &std::process::id().to_string(), &path])
            .arg(&core().dir)
            .creation_flags(0x0800_0000) // no window, so closing ours doesn't close it
            .spawn();
        say(format!("Watchdog started: {}", child.is_ok()));
    }
    send(triggers(weight([8; 10]), weight([8; 10])));
    let wait = if core().sim.is_some() { 1 } else { 20 };
    println!("\nBoth triggers are now fully stiff. This program will kill itself in {wait} seconds.");
    println!("Go back to ACE now. A voice says when it happens; then check the triggers.");
    println!("Afterwards start the program again: it won't write anything until you pick a test.");
    ms(wait * 1000);
    ui.speak(if watchdog { "Crashing. The triggers should go loose." } else { "Crashing now." });
    ms(3500);
    say("Killing this process without any cleanup");
    unsafe {
        use windows::Win32::System::Threading::*;
        let _ = TerminateProcess(GetCurrentProcess(), 1);
    }
}

/// Runs as a second process: waits for the main one to die, then releases the triggers.
fn run_watchdog(args: &[String]) {
    win::wait_for_exit(args[0].parse().unwrap());
    let result = match win::find().into_iter().find(|f| f.path == args[1]) {
        None => "controller not found".into(),
        Some(f) => match Pad::writer(&f.path, f.output_len)
            .and_then(|w| w.write(&Out { tag: TAG | 0xFFFFF, ..Out::triggers(OFF, OFF) }))
        {
            Ok(()) => "released the triggers".into(),
            Err(e) => format!("failed: {e}"),
        },
    };
    let line = format!("{} watchdog {result}\n", win::clock());
    let _ = std::fs::write(Path::new(&args[2]).join("watchdog.log"), line);
}

fn quit(why: &str) -> ! {
    release();
    say(format!("Released the triggers and quit ({why})"));
    println!("Logs: {}", core().dir.display());
    ms(100);
    std::process::exit(0)
}

/// Ctrl+C, closing the window, signing out.
unsafe extern "system" fn on_close(kind: u32) -> windows::core::BOOL {
    release();
    say(format!("Released the triggers from the window-close handler (event {kind})"));
    false.into()
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|a| a == "--watchdog") {
        return run_watchdog(&args[1..]);
    }
    let sim = args.iter().any(|a| a == "--sim").then(|| Arc::new(Mutex::new(Sim::default())));
    now();
    let dir = std::env::current_dir().unwrap().join("controller-sharing-logs").join(win::stamp());
    std::fs::create_dir_all(&dir).expect("can't create the log folder here");
    let _ = CORE.set(Core {
        log: Mutex::new(File::create(dir.join("events.log")).unwrap()),
        dir,
        sim: sim.clone(),
        path: Mutex::new(None),
        writer: Mutex::new(None),
        samples: Mutex::new(vec![]),
        label: Mutex::new("idle".into()),
        throttle: Mutex::new(HashMap::new()),
        expected: AtomicU32::new(UNKNOWN),
        last_write: AtomicU64::new(0),
        tag: AtomicU32::new(0),
        foreign: AtomicU32::new(0),
        moved: AtomicU32::new(0),
        mutes: AtomicU32::new(0),
        errors: AtomicU32::new(0),
        variant: AtomicU32::new(0),
        poll_ace: AtomicBool::new(false),
    });
    unsafe {
        use windows::Win32::Foundation::HANDLE;
        use windows::Win32::System::Console::*;
        let _ = SetConsoleCtrlHandler(Some(on_close), true);
        // Clicking a console window normally freezes the program. Turn that off.
        if let Ok(HANDLE(h)) = GetStdHandle(STD_INPUT_HANDLE) {
            let mut mode = CONSOLE_MODE(0);
            if GetConsoleMode(HANDLE(h), &mut mode).is_ok() {
                let mode = CONSOLE_MODE(mode.0 & !0x0040 | 0x0080);
                let _ = SetConsoleMode(HANDLE(h), mode);
            }
        }
    }

    let (tx, lines) = mpsc::channel();
    std::thread::spawn(move || {
        for l in std::io::stdin().lock().lines().map_while(Result::ok) {
            let _ = tx.send(l.trim().to_string());
        }
    });
    let ui = Ui { lines, voice: win::speaker(), scripted: sim.is_some() };

    println!("PROTOTYPE: can we share the controller with ACE? (issue #8)\n");
    say(format!("Running: {}", win::suspects()));
    if sim.is_none() {
        let found = win::find();
        for (i, f) in found.iter().enumerate() {
            say(format!(
                "Controller {}: {}, reports {} in / {} out, attached as {}",
                i + 1,
                if f.product == 0x0DF2 { "DualSense Edge" } else { "DualSense" },
                f.input_len,
                f.output_len,
                f.chain.join(" < ")
            ));
        }
        let pick = match found.len() {
            0 => {
                say("No DualSense found. Check the USB cable, and that DSX isn't hiding it.");
                println!("Press Enter to close.");
                ui.line();
                return;
            }
            1 => 0,
            n => {
                let answer = ui.ask(
                    "More than one found. One may be virtual, from DSX. Which number is the real one?",
                );
                answer.parse::<usize>().unwrap_or(1).clamp(1, n) - 1
            }
        };
        let f = &found[pick];
        if f.input_len != 64 {
            say("This one looks like Bluetooth. Connect it by USB and start again.");
            println!("Press Enter to close.");
            ui.line();
            return;
        }
        *core().path.lock().unwrap() = Some(f.path.clone());
        open_writer();
        let firmware = core().writer.lock().unwrap().as_ref().and_then(|w| w.firmware());
        say(format!("Firmware {}", firmware.map_or("unknown".into(), |v| format!("{v:04X}"))));
    }
    std::thread::spawn(read_loop);
    std::thread::spawn(ace_loop);
    ms(700);

    loop {
        let v = core().variant.load(SeqCst) as usize;
        println!("\n  1  Desk test: no game needed, 90 seconds");
        println!("  2  Hold test: write once, then watch while you play");
        println!("  3  Rumble test: drive on grass while it writes at different speeds");
        println!("  4  Observe: read only, write nothing");
        println!("  5  Crash with stiff triggers");
        println!("  6  Crash with stiff triggers, with a watchdog to release them");
        println!("  r  Release the triggers now");
        println!("  v  Change what tests 2 and 3 send (now: {})", VARIANTS[v].0);
        println!("  q  Quit\n");
        let choice = ui.line();
        if "123456".contains(&choice) && !choice.is_empty() {
            say(format!("=== Test {choice}. Running: {}", win::suspects()));
        }
        match choice.as_str() {
            "1" => bench(&ui),
            "2" => hold(&ui),
            "3" => compare(&ui),
            "4" => observe(&ui),
            "5" => crash(&ui, false),
            "6" => crash(&ui, true),
            "r" => {
                release();
                say("Released the triggers");
            }
            "v" => core().variant.store(((v + 1) % VARIANTS.len()) as u32, SeqCst),
            "q" => quit("menu"),
            _ => {}
        }
    }
}
