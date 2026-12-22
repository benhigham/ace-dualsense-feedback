//! The DualSense itself, which can only be reached on Windows so far.

#[cfg(not(windows))]
pub use elsewhere::DualSense;
#[cfg(windows)]
pub use on_windows::DualSense;

#[cfg(windows)]
mod on_windows {
    use std::io;
    use std::time::Duration;

    use feedback_core::usb::{INPUT_REPORT_SIZE, InputReport, Report};
    use hidapi::{BusType, HidApi, HidDevice};

    use crate::usb::Device;

    const SONY: u16 = 0x054C;
    /// The DualSense and the DualSense Edge.
    const PRODUCTS: [u16; 2] = [0x0CE6, 0x0DF2];
    /// The usage page and usage of a game pad, in case the controller shows up as other things too.
    const GAME_PAD: (u16, u16) = (0x01, 0x05);

    /// A DualSense or DualSense Edge connected via USB.
    pub struct DualSense(HidDevice);

    impl DualSense {
        /// Opens the first one found. Other programs can still use it.
        pub fn find() -> io::Result<Self> {
            let hid = HidApi::new().map_err(io::Error::other)?;
            let found = hid.device_list().find(|device| {
                device.vendor_id() == SONY
                    && PRODUCTS.contains(&device.product_id())
                    && (device.usage_page(), device.usage()) == GAME_PAD
                    && matches!(device.bus_type(), BusType::Usb)
            });
            let found = found.ok_or(io::Error::new(
                io::ErrorKind::NotFound,
                "no controller found. Connect your DualSense via USB. If it's already connected, \
                 close DSX or similar apps, which can hide it",
            ))?;
            let device = found.open_device(&hid).map_err(io::Error::other)?;
            Ok(Self(device))
        }
    }

    impl Device for DualSense {
        /// `hidapi` does the padding, to the `OutputReportByteLength` that Windows gives for the
        /// device.
        fn write(&mut self, report: &Report) -> io::Result<()> {
            self.0.write(report).map_err(io::Error::other)?;
            Ok(())
        }

        /// Windows queues them from when the device is opened, and drops the oldest if they aren't
        /// read for long enough.
        fn read(&mut self, wait: Duration) -> io::Result<Option<InputReport>> {
            let mut report = [0; INPUT_REPORT_SIZE];
            let length = (self.0)
                .read_timeout(&mut report, wait.as_millis() as i32)
                .map_err(io::Error::other)?;
            Ok((length > 0).then_some(report))
        }
    }
}

#[cfg(not(windows))]
mod elsewhere {
    use std::io;
    use std::time::Duration;

    use feedback_core::usb::{InputReport, Report};

    use crate::usb::Device;

    /// There can't be one, so none is ever found.
    pub enum DualSense {}

    impl DualSense {
        pub fn find() -> io::Result<Self> {
            Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "it only works on Windows",
            ))
        }
    }

    impl Device for DualSense {
        fn write(&mut self, _: &Report) -> io::Result<()> {
            match *self {}
        }

        fn read(&mut self, _: Duration) -> io::Result<Option<InputReport>> {
            match *self {}
        }
    }
}
