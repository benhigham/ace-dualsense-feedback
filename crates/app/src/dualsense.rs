//! The DualSense itself, which can only be reached on Windows so far.

#[cfg(not(windows))]
pub use elsewhere::{DualSense, UsbPorts};
#[cfg(windows)]
pub use on_windows::{DualSense, UsbPorts};

#[cfg(windows)]
mod on_windows {
    use std::io;
    use std::time::Duration;

    use feedback_core::usb::{INPUT_REPORT_SIZE, InputReport, Report};
    use hidapi::{BusType, HidApi, HidDevice};

    use crate::controller::{Id, Ports};
    use crate::usb::Device;

    const SONY: u16 = 0x054C;
    /// The DualSense and the DualSense Edge.
    const PRODUCTS: [u16; 2] = [0x0CE6, 0x0DF2];
    /// The usage page and usage of a game pad, in case the controller shows up as other things too.
    const GAME_PAD: (u16, u16) = (0x01, 0x05);

    /// A DualSense or DualSense Edge connected via USB.
    pub struct DualSense(HidDevice);

    /// Where to look for them.
    #[derive(Default)]
    pub struct UsbPorts {
        /// Kept because making it reads the details of every device, not only Sony's.
        hid: Option<HidApi>,
    }

    impl UsbPorts {
        fn hid(&mut self) -> io::Result<&mut HidApi> {
            match &mut self.hid {
                Some(hid) => Ok(hid),
                none => Ok(none.insert(HidApi::new().map_err(io::Error::other)?)),
            }
        }
    }

    impl Ports for UsbPorts {
        type Device = DualSense;

        fn connected(&mut self) -> io::Result<Vec<Id>> {
            let hid = self.hid()?;
            hid.reset_devices().map_err(io::Error::other)?;
            // 0 is any product.
            hid.add_devices(SONY, 0).map_err(io::Error::other)?;
            let found = hid.device_list().filter(|device| {
                PRODUCTS.contains(&device.product_id())
                    && (device.usage_page(), device.usage()) == GAME_PAD
                    && matches!(device.bus_type(), BusType::Usb)
            });
            Ok(found.map(|device| Id(device.path().to_owned())).collect())
        }

        /// Other programs can still use it.
        fn open(&mut self, id: &Id) -> io::Result<DualSense> {
            let device = self.hid()?.open_path(&id.0).map_err(io::Error::other)?;
            Ok(DualSense(device))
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

    use crate::controller::{Id, Ports};
    use crate::usb::Device;

    /// There can't be one, so none is ever found.
    pub enum DualSense {}

    #[derive(Default)]
    pub struct UsbPorts {}

    impl Ports for UsbPorts {
        type Device = DualSense;

        fn connected(&mut self) -> io::Result<Vec<Id>> {
            Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "it only works on Windows",
            ))
        }

        fn open(&mut self, _: &Id) -> io::Result<DualSense> {
            Err(io::ErrorKind::Unsupported.into())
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
