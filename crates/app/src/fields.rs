//! Reads JSON one value at a time, so that one bad value doesn't lose the rest. A file can come
//! from another version of the app, have been edited by hand, or be damaged.

use std::cell::Cell;
use std::ops::RangeInclusive;
use std::time::Duration;

use serde_json::{Map, Value};

/// Part of a file, which may be missing.
pub struct Fields<'a> {
    values: Option<&'a Map<String, Value>>,
    /// Set if there's a value that can't be used.
    lost: &'a Cell<bool>,
}

/// Reads the whole file. It fails if that isn't JSON with named values.
pub fn parse(json: &[u8]) -> serde_json::Result<Map<String, Value>> {
    serde_json::from_slice(json)
}

impl<'a> Fields<'a> {
    pub fn new(values: &'a Map<String, Value>, lost: &'a Cell<bool>) -> Self {
        Self {
            values: Some(values),
            lost,
        }
    }

    pub fn part(&self, name: &str) -> Self {
        Self {
            values: self.get(name, Value::as_object),
            lost: self.lost,
        }
    }

    pub fn switch(&self, name: &str, otherwise: bool) -> bool {
        self.get(name, Value::as_bool).unwrap_or(otherwise)
    }

    /// The nearest whole number in the range.
    pub fn number(&self, name: &str, range: RangeInclusive<u8>, otherwise: u8) -> u8 {
        let (start, end) = range.into_inner();
        self.nearest(name, start, end)
            .map_or(otherwise, |number| number as u8)
    }

    pub fn milliseconds(
        &self,
        name: &str,
        range: RangeInclusive<u16>,
        otherwise: Duration,
    ) -> Duration {
        let (start, end) = range.into_inner();
        self.nearest(name, start, end)
            .map_or(otherwise, |number| Duration::from_millis(number as u64))
    }

    fn nearest(&self, name: &str, start: impl Into<f64>, end: impl Into<f64>) -> Option<f64> {
        let number = self.get(name, Value::as_f64)?;
        Some(number.clamp(start.into(), end.into()).round())
    }

    /// One of these, by its name in the file.
    pub fn choice<T: Copy>(&self, name: &str, choices: &[(&str, T)], otherwise: T) -> T {
        self.get(name, |value| {
            let chosen = value.as_str()?;
            let (_, choice) = choices.iter().find(|(name, _)| *name == chosen)?;
            Some(*choice)
        })
        .unwrap_or(otherwise)
    }

    fn get<T>(&self, name: &str, read: impl FnOnce(&'a Value) -> Option<T>) -> Option<T> {
        let read = read(self.values?.get(name)?);
        if read.is_none() {
            self.lost.set(true);
        }
        read
    }
}
