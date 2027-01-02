//! The real tray icon, on a thread of its own. Windows sends its messages to the thread that made
//! it, so that way it never waits for the window, hidden or not.

use std::ops::ControlFlow;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use tray_icon::menu::{CheckMenuItem, IsMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

use super::{ICON_SIZE, Look};
use crate::log::Log;
use crate::presets::BuiltIn;
use crate::window::{Remote, TrayIconState};
use crate::windows::handle_messages;

/// How often to look for a new status.
const UPDATE_EVERY: Duration = Duration::from_millis(100);

/// How often to check that the icon is still there. It goes when the taskbar crashes, for example.
const CHECK_EVERY: Duration = Duration::from_secs(2);

const OPEN: &str = "open";
const QUIT: &str = "quit";

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

/// The tray icon and its menu, while the player wants them. The icon goes when this is dropped.
pub struct Tray {
    stopping: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Tray {
    /// Starts showing the remote's status. The window can close to the tray once the icon is there.
    pub fn start(remote: Remote, log: Log) -> Self {
        let stopping = Arc::new(AtomicBool::new(false));
        let thread = thread::spawn({
            let stopping = stopping.clone();
            move || {
                if let Err(error) = run(&remote, stopping) {
                    let problem = format!("Carrying on without a tray icon: {error}");
                    log.write(&problem);
                    eprintln!("{problem}");
                }
                remote.set_tray_icon(TrayIconState::Unavailable);
            }
        });
        Self {
            stopping,
            thread: Some(thread),
        }
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        self.stopping.store(true, Relaxed);
        if let Some(thread) = self.thread.take() {
            // A panic has already been printed.
            let _ = thread.join();
        }
    }
}

fn run(remote: &Remote, stopping: Arc<AtomicBool>) -> Result<()> {
    let mut shown = Shown::new(remote.clone())?;
    // Now, not at the first tick, so that closing the window hides it as soon as the icon is there.
    shown.update();
    handle_messages(UPDATE_EVERY, move || {
        if stopping.load(Relaxed) {
            return ControlFlow::Break(());
        }
        shown.update();
        ControlFlow::Continue(())
    })?;
    Ok(())
}

/// The icon as it is in the tray, or as it was before the player turned it off.
struct Shown {
    remote: Remote,
    menu: Menu,
    /// The first line of the menu.
    status: MenuItem,
    /// The presets, with a tick beside the one in use. They're only in the menu if there's a choice.
    presets: [(BuiltIn, CheckMenuItem); BuiltIn::ALL.len()],
    icon: Option<TrayIcon>,
    look: Look,
    /// When the app last checked that the icon is really there, if it has.
    checked: Option<Instant>,
}

impl Shown {
    fn new(remote: Remote) -> Result<Self> {
        MenuEvent::set_event_handler(Some(Arc::new({
            let remote = remote.clone();
            move |event: MenuEvent| match event.id().as_ref() {
                OPEN => {
                    remote.open();
                }
                QUIT => remote.quit(),
                other => {
                    let mut presets = BuiltIn::ALL.into_iter();
                    if let Some(preset) = presets.find(|preset| preset.name() == other) {
                        remote.choose_preset(preset);
                    }
                }
            }
        })));
        let look = Look::from(remote.status());
        let status = MenuItem::new(look.words(), false, None);
        // The letter after each & chooses it from the keyboard.
        let presets = BuiltIn::ALL.map(|preset| {
            let name = preset.name();
            let in_use = preset == remote.preset();
            let item = CheckMenuItem::with_id(name, format!("&{name}"), true, in_use, None);
            (preset, item)
        });
        let menu = Menu::with_items(&[&status])?;
        if BuiltIn::ANY_CHOICE {
            menu.append(&PredefinedMenuItem::separator())?;
            menu.append_items(&presets.each_ref().map(|(_, item)| item as &dyn IsMenuItem))?;
        }
        menu.append_items(&[
            &PredefinedMenuItem::separator(),
            &MenuItem::with_id(OPEN, "&Open", true, None),
            &MenuItem::with_id(QUIT, "&Quit", true, None),
        ])?;
        let icon = match remote.wants_tray_icon() {
            true => Some(add(&menu, &look)?),
            false => None,
        };
        Ok(Self {
            remote,
            menu,
            status,
            presets,
            icon,
            look,
            checked: None,
        })
    }

    /// Shows the latest status, and adds the icon again if it's gone. If the player doesn't want
    /// one, it takes the icon away.
    ///
    /// Adding an icon seems to work even if Windows turned it down, for example because the taskbar
    /// isn't there. Changing it does fail then, so that's how the app knows.
    fn update(&mut self) {
        if !self.remote.wants_tray_icon() {
            self.icon = None;
            self.checked = None;
            self.remote.set_tray_icon(TrayIconState::Off);
            return;
        }
        self.mark_preset();
        let look = Look::from(self.remote.status());
        let changed = look != self.look;
        let checked_lately = (self.checked).is_some_and(|at| at.elapsed() < CHECK_EVERY);
        if !changed && checked_lately {
            return;
        }
        if changed {
            self.look = look;
            self.status.set_text(look.words());
        }
        let there = self.show(changed).is_ok() || self.add_again().is_ok();
        self.remote.set_tray_icon(match there {
            true => TrayIconState::Shown,
            false => TrayIconState::Unavailable,
        });
        self.checked = Some(Instant::now());
    }

    /// Choosing a preset flips its own tick, even if it was in use already, so this goes by what
    /// each item shows now.
    fn mark_preset(&self) {
        let in_use = self.remote.preset();
        for (preset, item) in &self.presets {
            if item.is_checked() != (*preset == in_use) {
                item.set_checked(*preset == in_use);
            }
        }
    }

    fn show(&self, changed: bool) -> Result<()> {
        let icon = self.icon.as_ref().ok_or("there's no icon yet")?;
        if changed {
            icon.set_icon(Some(picture(&self.look)?))?;
        }
        icon.set_tooltip(Some(self.look.tooltip()))?;
        Ok(())
    }

    fn add_again(&mut self) -> Result<()> {
        self.icon = Some(add(&self.menu, &self.look)?);
        self.show(false)
    }
}

fn add(menu: &Menu, look: &Look) -> Result<TrayIcon> {
    Ok(TrayIconBuilder::new()
        .with_menu(Box::new(menu.clone()))
        .with_icon(picture(look)?)
        .with_tooltip(look.tooltip())
        .build()?)
}

fn picture(look: &Look) -> Result<Icon> {
    Ok(Icon::from_rgba(look.icon(), ICON_SIZE, ICON_SIZE)?)
}
