//! USB HID devices: how every motherboard controller here is reached. No driver and no administrator rights are needed.

use std::os::windows::io::{AsRawHandle as _, FromRawHandle as _, OwnedHandle};

use windows::Win32::Devices::DeviceAndDriverInstallation::{
    CM_GET_DEVICE_INTERFACE_LIST_PRESENT, CM_Get_Device_Interface_List_SizeW, CM_Get_Device_Interface_ListW, CR_SUCCESS,
};
use windows::Win32::Devices::HumanInterfaceDevice::{
    HIDD_ATTRIBUTES, HIDP_CAPS, HIDP_STATUS_SUCCESS, HidD_FreePreparsedData, HidD_GetAttributes,
    HidD_GetHidGuid, HidD_GetPreparsedData, HidD_GetProductString, HidD_GetSerialNumberString,
    HidD_SetFeature, HidP_GetCaps,
};
use windows::Win32::Foundation::{ERROR_IO_PENDING, GENERIC_READ, GENERIC_WRITE, GetLastError, HANDLE};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAG_OVERLAPPED, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING, ReadFile, WriteFile,
};
use windows::Win32::System::IO::{CancelIoEx, DeviceIoControl, GetOverlappedResultEx, OVERLAPPED};
use windows::Win32::System::Threading::CreateEventW;
use windows::core::PCWSTR;

/// HID usage page of lamp arrays, what Windows' Dynamic Lighting drives.
const LIGHTING: u16 = 0x59;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HidError {
    /// No controller this program knows.
    NotFound,
    /// A controller of a known maker that speaks another protocol, or a board nobody has tried it on.
    OtherFamily,
    /// The controller did not answer or did not take the state.
    Failed,
    /// It took the state but reads back another one: something else is writing too.
    Overwritten,
}

/// What the protocols need of a device. Byte 0 of a report is its id, and 0 where the device has none; answers of such a
/// device come without it.
pub trait Hid {
    /// A feature report, as long as the device made it.
    fn feature(&self, id: u8) -> Option<Vec<u8>>;
    fn set_feature(&self, report: &[u8]) -> bool;
    fn send(&self, report: &[u8]) -> bool;
    fn receive(&self, ms: u32) -> Option<Vec<u8>>;
    fn pause(&self, ms: u64) {
        std::thread::sleep(std::time::Duration::from_millis(ms));
    }

    /// Sends, and takes the first answer that `wanted` accepts.
    fn ask(&self, report: &[u8], wanted: impl Fn(&[u8]) -> bool) -> Option<Vec<u8>>
    where
        Self: Sized,
    {
        if !self.send(report) {
            return None;
        }
        // answers to other programs' questions may be waiting in front
        (0..8).map_while(|_| self.receive(300)).find(|a| wanted(a))
    }
}

pub struct Device {
    handle: OwnedHandle,
    pub vendor: u16,
    pub product_id: u16,
    pub usage_page: u16,
    pub usage: u16,
    feature_len: usize,
    in_len: usize,
    out_len: usize,
    pub product: String,
    pub serial: String,
}

/// Every HID device there is, asked but not opened for writing.
pub fn devices() -> Vec<(Vec<u16>, Device)> {
    paths().into_iter().filter_map(|p| open(&p, 0).map(|d| (p, d))).collect()
}

pub fn open_for_use(path: &[u16]) -> Option<Device> {
    open(path, (GENERIC_READ | GENERIC_WRITE).0)
}

fn paths() -> Vec<Vec<u16>> {
    unsafe {
        let guid = HidD_GetHidGuid();
        let mut len = 0u32;
        if CM_Get_Device_Interface_List_SizeW(&mut len, &guid, PCWSTR::null(), CM_GET_DEVICE_INTERFACE_LIST_PRESENT) != CR_SUCCESS {
            return Vec::new();
        }
        let mut buf = vec![0u16; len as usize];
        if CM_Get_Device_Interface_ListW(&guid, PCWSTR::null(), &mut buf, CM_GET_DEVICE_INTERFACE_LIST_PRESENT) != CR_SUCCESS {
            return Vec::new();
        }
        buf.split(|c| *c == 0).filter(|p| !p.is_empty()).map(|p| p.iter().copied().chain([0]).collect()).collect()
    }
}

/// `access` 0 is enough to ask what a device is, also for keyboards and mice Windows holds for itself.
fn open(path: &[u16], access: u32) -> Option<Device> {
    unsafe {
        let share = FILE_SHARE_READ | FILE_SHARE_WRITE;
        let h = CreateFileW(PCWSTR(path.as_ptr()), access, share, None, OPEN_EXISTING, FILE_FLAG_OVERLAPPED, None).ok()?;
        let handle = OwnedHandle::from_raw_handle(h.0);
        let mut at = HIDD_ATTRIBUTES { Size: size_of::<HIDD_ATTRIBUTES>() as u32, ..Default::default() };
        if !HidD_GetAttributes(h, &mut at) {
            return None;
        }
        let mut data = Default::default();
        if !HidD_GetPreparsedData(h, &mut data) {
            return None;
        }
        let mut caps = HIDP_CAPS::default();
        let ok = HidP_GetCaps(data, &mut caps) == HIDP_STATUS_SUCCESS;
        let _ = HidD_FreePreparsedData(data);
        if !ok {
            return None;
        }
        let text = |ask: unsafe fn(HANDLE, *mut core::ffi::c_void, u32) -> bool| {
            let mut buf = [0u16; 127];
            let named = ask(h, buf.as_mut_ptr().cast(), size_of_val(&buf) as u32);
            let n = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
            if named { String::from_utf16_lossy(&buf[..n]).trim().to_owned() } else { String::new() }
        };
        Some(Device {
            handle,
            vendor: at.VendorID,
            product_id: at.ProductID,
            usage_page: caps.UsagePage,
            usage: caps.Usage,
            feature_len: caps.FeatureReportByteLength.into(),
            in_len: caps.InputReportByteLength.into(),
            out_len: caps.OutputReportByteLength.into(),
            product: text(HidD_GetProductString),
            serial: text(HidD_GetSerialNumberString),
        })
    }
}

/// The names of the devices Windows' own Dynamic Lighting can light.
pub fn dynamic_lighting() -> Vec<String> {
    let mut v: Vec<String> = devices()
        .into_iter()
        .map(|(_, d)| d)
        .filter(|d| d.usage_page == LIGHTING)
        .map(|d| if d.product.is_empty() { "HID LampArray".into() } else { d.product })
        .collect();
    v.sort();
    v.dedup();
    v
}

/// `HidD_GetFeature` does not say how long the report was, and that length is what tells MSI's families apart.
const IOCTL_HID_GET_FEATURE: u32 = 0x000B_0192;

impl Device {
    fn raw(&self) -> HANDLE {
        HANDLE(self.handle.as_raw_handle())
    }

    /// Runs one overlapped call to its end, giving it up after `ms`. The number of bytes moved.
    fn overlapped(&self, ms: u32, start: impl FnOnce(HANDLE, *mut OVERLAPPED) -> windows::core::Result<()>) -> Option<usize> {
        unsafe {
            let event = OwnedHandle::from_raw_handle(CreateEventW(None, true, false, None).ok()?.0);
            let mut ov = OVERLAPPED { hEvent: HANDLE(event.as_raw_handle()), ..Default::default() };
            if start(self.raw(), &mut ov).is_err() && GetLastError() != ERROR_IO_PENDING {
                return None;
            }
            let mut n = 0;
            if GetOverlappedResultEx(self.raw(), &ov, &mut n, ms, false).is_ok() {
                return Some(n as usize);
            }
            // the buffer must not be written after this returns: cancel, then wait for the cancel
            let _ = CancelIoEx(self.raw(), Some(&ov));
            let _ = GetOverlappedResultEx(self.raw(), &ov, &mut n, u32::MAX, false);
            None
        }
    }
}

/// Windows wants a report at the full length the device declares.
fn padded(report: &[u8], len: usize) -> Vec<u8> {
    let mut v = report.to_vec();
    v.resize(len.max(report.len()), 0);
    v
}

impl Hid for Device {
    fn feature(&self, id: u8) -> Option<Vec<u8>> {
        let mut buf = padded(&[id], self.feature_len);
        let (p, len) = (buf.as_mut_ptr().cast(), buf.len() as u32);
        let n = self.overlapped(1000, |h, ov| unsafe {
            DeviceIoControl(h, IOCTL_HID_GET_FEATURE, Some(p), len, Some(p), len, None, Some(ov))
        })?;
        buf.truncate(n);
        Some(buf)
    }

    fn set_feature(&self, report: &[u8]) -> bool {
        let buf = padded(report, self.feature_len);
        unsafe { HidD_SetFeature(self.raw(), buf.as_ptr().cast(), buf.len() as u32) }
    }

    fn send(&self, report: &[u8]) -> bool {
        let buf = padded(report, self.out_len);
        self.overlapped(500, |h, ov| unsafe { WriteFile(h, Some(&buf), None, Some(ov)) }).is_some()
    }

    fn receive(&self, ms: u32) -> Option<Vec<u8>> {
        let mut buf = vec![0u8; self.in_len];
        let n = self.overlapped(ms, |h, ov| unsafe { ReadFile(h, Some(&mut buf), None, Some(ov)) })?;
        buf.truncate(n);
        if buf.first() == Some(&0) {
            buf.remove(0);
        }
        (!buf.is_empty()).then_some(buf)
    }
}

#[cfg(test)]
pub mod fake {
    use std::cell::RefCell;
    use std::collections::VecDeque;

    use super::Hid;

    type Answer = Box<dyn Fn(&[u8]) -> Option<Vec<u8>> + Send>;

    /// A device in memory: it keeps the last feature report it was given, unless that was only a command.
    pub struct Fake {
        state: RefCell<Vec<u8>>,
        answer: Answer,
        waiting: RefCell<VecDeque<Vec<u8>>>,
        pub sent: RefCell<Vec<Vec<u8>>>,
    }

    impl Fake {
        pub fn with_feature(state: Vec<u8>) -> Fake {
            Fake { state: state.into(), ..Fake::answering(|_| None) }
        }

        pub fn answering(f: impl Fn(&[u8]) -> Option<Vec<u8>> + Send + 'static) -> Fake {
            Fake { state: vec![].into(), answer: Box::new(f), waiting: Default::default(), sent: Default::default() }
        }
    }

    impl Hid for Fake {
        fn feature(&self, id: u8) -> Option<Vec<u8>> {
            Some(self.state.borrow().clone()).filter(|s| s.first() == Some(&id))
        }
        fn set_feature(&self, report: &[u8]) -> bool {
            if report.len() == self.state.borrow().len() && report[0] != 0xCC {
                *self.state.borrow_mut() = report.to_vec();
            }
            self.sent.borrow_mut().push(report.to_vec());
            true
        }
        fn send(&self, report: &[u8]) -> bool {
            self.sent.borrow_mut().push(report.to_vec());
            self.waiting.borrow_mut().extend((self.answer)(report));
            true
        }
        fn receive(&self, _: u32) -> Option<Vec<u8>> {
            self.waiting.borrow_mut().pop_front()
        }
        fn pause(&self, _: u64) {}
    }
}
