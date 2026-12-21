//! The checks that catch an ACE update changing its telemetry, so that the app stops instead of
//! giving wrong feedback.

use std::fmt;
use std::ops::RangeInclusive;
use std::time::Duration;

use crate::pages::{LIVE, Pages, Values, Version};
use crate::state::FRESH;

/// The only `sm_version` ACE has ever published, from 0.6.2 to 0.10.1 at least.
const FORMAT_VERSION: &[u8] = b"1.0";

/// The versions of ACE the app has been tested with. Anything else gets a warning, and still runs,
/// because most updates change nothing. Adding a version means a new release.
///
/// 0.10.1 is where the recordings come from, and 0.10.2 has been driven since it came out.
const TESTED_VERSIONS: [&[u8]; 2] = [b"0.10.1", b"0.10.2"];

/// How long ACE can say it's live without a physics page. While a session loads, which takes up to
/// 38 s, the page is missing but the status isn't live.
const LIVE_WITHOUT_PHYSICS: Duration = Duration::from_secs(5);

/// How long ACE's process can run without any of its pages opening. In the 24 recordings, a page
/// opens within 7 ms when ACE was already running, and 1.7 to 2.0 s after its process starts in the
/// two that catch it starting, `amg-kill` and `amg-quit`. Loading a session leaves only the physics
/// page missing, for up to 38 s, and the graphics and static pages stay open. 2 minutes is a
/// starting value, with a wide margin.
const NO_PAGES_FOR_MINUTES: u64 = 2;
const NO_PAGES_FOR: Duration = Duration::from_secs(60 * NO_PAGES_FOR_MINUTES);

/// How long values can make no sense for before the telemetry is unrecognised. Until then, the
/// frames are skipped.
const IMPLAUSIBLE_FOR: Duration = Duration::from_secs(1);

/// Off, replay, live and paused.
const STATUSES: RangeInclusive<i32> = 0..=3;

/// How far apart the three speeds can be, in m/s. They're further apart for up to 20 ms in a crash,
/// and those frames are skipped.
const SPEEDS_AGREE: f32 = 1.0;

/// From reverse and neutral up to eleventh gear.
const GEARS: RangeInclusive<i32> = 0..=12;

/// Far wider than any redline, because rpm can go far past it: 11,926 in the i30 N, whose redline
/// is 6,750. The electric Junior reaches 15,248, and reads slightly negative as it rolls back.
const RPMS: RangeInclusive<i32> = -2_000..=30_000;

/// How far apart the physics and graphics rpm can be. The graphics page lags, so they're further
/// apart for a few milliseconds when the revs change quickly, and those frames are skipped.
const RPM_READINGS_AGREE: u32 = 2_000;

/// One of ACE's three pages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PageKind {
    Physics,
    Graphics,
    Static,
}

impl PageKind {
    fn name(self) -> &'static str {
        match self {
            Self::Physics => "physics",
            Self::Graphics => "graphics",
            Self::Static => "static",
        }
    }

    /// The size of the struct the app reads from the page. ACE's mappings are bigger, because
    /// they're rounded up to whole memory pages.
    fn struct_size(self) -> usize {
        match self {
            Self::Physics => 800,
            Self::Graphics => 4900,
            Self::Static => 208,
        }
    }
}

/// Why ACE's telemetry wasn't recognised.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unrecognised {
    /// ACE's process has been running for a while without any of its pages opening, as if an
    /// update had renamed them all.
    NoPages,
    /// ACE has been live for a while without its physics page. If an update renamed every page, as
    /// 0.6 did, the status would be missing too and this couldn't fail. `NoPages` catches that.
    NoPhysicsPage,
    PageTooSmall(PageKind),
    /// `sm_version` isn't 1.0.
    FormatVersion(Version),
    /// Values made no sense for 1 s in a row. This is the last thing that was wrong.
    Implausible(Implausible),
}

/// A value that makes no sense, so that the frame it's in can't be used.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Implausible {
    /// `velocity`, `localVelocity` and `speedKmh` disagree.
    Speeds,
    /// `abs` or `tc` isn't 0 or 1.
    Aid,
    /// The status isn't 0 to 3.
    Status,
    /// The throttle or brake isn't 0 to 1.
    Pedal,
    Gear,
    Rpm,
    /// The physics and graphics pages disagree about rpm.
    RpmReadings,
    /// The car's name isn't text.
    CarName,
}

impl fmt::Display for Implausible {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(match self {
            Self::Speeds => "the three speeds disagree",
            Self::Aid => "abs or tc isn't 0 or 1",
            Self::Status => "the status isn't 0 to 3",
            Self::Pedal => "a pedal isn't 0 to 1",
            Self::Gear => "the gear is out of range",
            Self::Rpm => "the rpm is out of range",
            Self::RpmReadings => "the two rpm readings disagree",
            Self::CarName => "the car's name isn't text",
        })
    }
}

impl fmt::Display for Unrecognised {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::NoPages => write!(
                f,
                "none of ACE's telemetry pages opened within {NO_PAGES_FOR_MINUTES} minutes"
            ),
            Self::NoPhysicsPage => write!(f, "ACE is live but its physics page is missing"),
            Self::PageTooSmall(kind) => write!(
                f,
                "the {} page is smaller than {} bytes",
                kind.name(),
                kind.struct_size()
            ),
            Self::FormatVersion(version) => {
                let expected = String::from_utf8_lossy(FORMAT_VERSION);
                write!(f, "ACE's telemetry format is {version}, not {expected}")
            }
            Self::Implausible(what) => write!(f, "{what}, for {} s", IMPLAUSIBLE_FOR.as_secs()),
        }
    }
}

/// Runs every check, step by step. Once one fails, the telemetry stays unrecognised until ACE
/// stops running, so that a changed layout doesn't flicker on and off.
#[derive(Debug, Default)]
pub(crate) struct Checks {
    unrecognised: Option<Unrecognised>,
    /// Whether the layout has been seen to be the one the app expects.
    layout_checked: bool,
    /// ACE's version, once it's known. The static page empties while a session loads.
    game_version: Option<Version>,
    /// When the checks first saw ACE's process running. That's when they start waiting for a page,
    /// even if ACE was already running when the app started.
    running_since: Option<Duration>,
    /// Whether any page has opened since then. It may have closed again.
    page_opened: bool,
    /// When ACE became live without a physics page, if it still hasn't one.
    live_without_physics_since: Option<Duration>,
    frame: Judged,
    /// Whether ACE was live at the last step.
    was_live: bool,
    /// When the current run of implausible frames started, if there is one.
    implausible_since: Option<Duration>,
}

/// The physics frame last seen, and what was wrong with it, if it was checked.
#[derive(Debug, Default)]
struct Judged {
    counter: Option<i32>,
    /// When it arrived.
    at: Duration,
    wrong: Option<Implausible>,
}

/// What the checks made of one step.
pub(crate) struct Verdict {
    pub unrecognised: Option<Unrecognised>,
    pub layout_checked: bool,
    pub untested_version: Option<Version>,
    /// Whether the physics frame can be used. If not, the last one that could stands in.
    pub frame_is_plausible: bool,
}

impl Checks {
    /// Runs every check on the pages as they are at `now`.
    pub(crate) fn check(&mut self, now: Duration, pages: &Pages) -> Verdict {
        if !pages.ace_running {
            // Any pages left behind are from the ACE that closed, so they aren't checked.
            *self = Self::default();
            return Verdict {
                unrecognised: None,
                layout_checked: false,
                untested_version: None,
                frame_is_plausible: true,
            };
        }
        if let Some(version) = pages.game_version().filter(|version| !version.is_empty()) {
            self.game_version = Some(version);
        }
        let checks = page_sizes(pages)
            .and(format_version(pages))
            .and(self.any_page(now, pages))
            .and(self.physics_page(now, pages))
            .and(self.plausibility(now, pages));
        if self.unrecognised.is_none() {
            self.unrecognised = checks.err();
        }
        let tested = |version: &Version| TESTED_VERSIONS.contains(&version.as_bytes());
        self.layout_checked |= self.game_version.is_some_and(|version| tested(&version));
        Verdict {
            unrecognised: self.unrecognised,
            layout_checked: self.layout_checked && self.unrecognised.is_none(),
            untested_version: self.game_version.filter(|version| !tested(version)),
            frame_is_plausible: self.frame.wrong.is_none(),
        }
    }

    fn any_page(&mut self, now: Duration, pages: &Pages) -> Result<(), Unrecognised> {
        let since = *self.running_since.get_or_insert(now);
        self.page_opened |= pages.any_open();
        match !self.page_opened && now - since >= NO_PAGES_FOR {
            true => Err(Unrecognised::NoPages),
            false => Ok(()),
        }
    }

    fn physics_page(&mut self, now: Duration, pages: &Pages) -> Result<(), Unrecognised> {
        let missing = pages.ace_running && pages.physics.is_none() && pages.status() == Some(LIVE);
        self.live_without_physics_since =
            missing.then(|| (self.live_without_physics_since).unwrap_or(now));
        match self.live_without_physics_since {
            Some(since) if now - since >= LIVE_WITHOUT_PHYSICS => Err(Unrecognised::NoPhysicsPage),
            _ => Ok(()),
        }
    }

    /// Checks each new physics frame that Driving would use. Skipping the frames that fail stops
    /// the state from being Driving for long, so the checks run whenever it would have been.
    ///
    /// A run of failures counts only while frames keep coming. A counter that's still for longer
    /// than Driving allows starts a new run, so two failures either side of a stall aren't one.
    fn plausibility(&mut self, now: Duration, pages: &Pages) -> Result<(), Unrecognised> {
        let live = pages.live();
        let counter = pages.counter();
        let new_frame = counter != self.frame.counter;
        let gap = now - self.frame.at;
        if new_frame {
            // A move in the same step as ACE going live may have come before it, as the state
            // tracker knows, so only a frame after that is checked.
            let checked = live && self.was_live;
            let values = pages.values().filter(|_| checked);
            let judgement = values.map(|values| plausible(&values));
            self.layout_checked |= judgement == Some(Ok(()));
            self.frame = Judged {
                counter,
                at: now,
                wrong: judgement.and_then(Result::err),
            };
        }
        self.was_live = live;

        // The status is checked at every step, because a status out of range would keep the app
        // Idle without saying why.
        let wrong = match pages.status() {
            Some(status) if !STATUSES.contains(&status) => Some(Implausible::Status),
            _ if !live => None,
            // A still counter brings nothing new, so it neither breaks a run nor extends it.
            _ if !new_frame => return Ok(()),
            _ => self.frame.wrong,
        };
        let Some(wrong) = wrong else {
            self.implausible_since = None;
            return Ok(());
        };
        if new_frame && gap > FRESH {
            self.implausible_since = None;
        }
        let since = *self.implausible_since.get_or_insert(now);
        match now - since >= IMPLAUSIBLE_FOR {
            true => Err(Unrecognised::Implausible(wrong)),
            false => Ok(()),
        }
    }
}

fn plausible(values: &Values) -> Result<(), Implausible> {
    let length = |[x, y, z]: [f32; 3]| (x * x + y * y + z * z).sqrt();
    let speeds = [
        length(values.velocity),
        length(values.local_velocity),
        values.speed_kmh.abs() / 3.6,
    ];
    // Folding with `max` and `min` would pass over a NaN.
    let speeds_agree = speeds.iter().all(|speed| speed.is_finite()) && {
        let fastest = speeds.into_iter().fold(f32::MIN, f32::max);
        let slowest = speeds.into_iter().fold(f32::MAX, f32::min);
        fastest - slowest <= SPEEDS_AGREE
    };
    let is_flag = |value| value == 0.0 || value == 1.0;
    let is_pedal = |value| (0.0..=1.0).contains(&value);
    // Bytes above ASCII are allowed, because nothing says whether ACE writes UTF-8 or a Windows
    // code page, and a car's name with an accent mustn't stop the app.
    let is_text = |bytes: &[u8]| {
        let end = bytes.iter().position(|&byte| byte == 0);
        end.is_some_and(|end| end > 0 && !bytes[..end].iter().any(u8::is_ascii_control))
    };

    let checks = [
        (speeds_agree, Implausible::Speeds),
        (is_flag(values.abs) && is_flag(values.tc), Implausible::Aid),
        (
            is_pedal(values.gas) && is_pedal(values.brake),
            Implausible::Pedal,
        ),
        (GEARS.contains(&values.gear), Implausible::Gear),
        (RPMS.contains(&values.rpm), Implausible::Rpm),
        (
            values.rpm.abs_diff(values.graphics_rpm.into()) <= RPM_READINGS_AGREE,
            Implausible::RpmReadings,
        ),
        (is_text(values.car_model), Implausible::CarName),
    ];
    match checks.into_iter().find(|(passed, _)| !passed) {
        Some((_, implausible)) => Err(implausible),
        None => Ok(()),
    }
}

fn page_sizes(pages: &Pages) -> Result<(), Unrecognised> {
    let pages = [
        (PageKind::Physics, pages.physics),
        (PageKind::Graphics, pages.graphics),
        (PageKind::Static, pages.static_page),
    ];
    for (kind, page) in pages {
        if page.is_some_and(|page| page.len() < kind.struct_size()) {
            return Err(Unrecognised::PageTooSmall(kind));
        }
    }
    Ok(())
}

fn format_version(pages: &Pages) -> Result<(), Unrecognised> {
    match pages.format_version() {
        Some(version) if !version.is_empty() && version.as_bytes() != FORMAT_VERSION => {
            Err(Unrecognised::FormatVersion(version))
        }
        _ => Ok(()),
    }
}
