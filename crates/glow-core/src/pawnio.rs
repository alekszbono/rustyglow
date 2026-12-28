//! The chipset's SMBus through PawnIO: a signed driver that runs only signed modules, here `SmbusPIIX4` for AMD and
//! `SmbusI801` for Intel.

use std::ffi::c_void;
use std::os::windows::ffi::OsStrExt as _;

use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_ABANDONED, WAIT_OBJECT_0};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LOAD_WITH_ALTERED_SEARCH_PATH, LoadLibraryExW};
use windows::Win32::System::Threading::{CreateMutexW, ReleaseMutex, WaitForSingleObject};
use windows::core::{HRESULT, PCSTR, PCWSTR, s, w};

use crate::ene::{Addr, BusError, RamError, SmBus};
use crate::sys;

/// github.com/namazso/PawnIO.Modules 0.2.12, unmodified (LGPL-2.1-or-later).
const AMD: &[u8] = include_bytes!("../../../vendor/pawnio/SmbusPIIX4.bin");
const INTEL: &[u8] = include_bytes!("../../../vendor/pawnio/SmbusI801.bin");

/// AMD's SMBus controller, vendor in the low half: the only one of AMD's this talks to.
const AMD_SMBUS: u64 = 0x790B_1022;
/// The Intel module looks for the controller itself: an SMBus device of Intel's at its fixed place.
const INTEL_VENDOR: u64 = 0x8086;

const WRITE: u64 = 0;
const READ: u64 = 1;
const BYTE: u64 = 1;
const BYTE_DATA: u64 = 2;
const WORD_DATA: u64 = 3;

type Open = unsafe extern "system" fn(*mut HANDLE) -> HRESULT;
type Load = unsafe extern "system" fn(HANDLE, *const u8, usize) -> HRESULT;
type Execute = unsafe extern "system" fn(HANDLE, PCSTR, *const u64, usize, *mut u64, usize, *mut usize) -> HRESULT;
type Close = unsafe extern "system" fn(HANDLE) -> HRESULT;

/// The mutex every hardware tool takes for the SMBus. Held for the whole job: a register is named in one transfer and
/// written in the next, and nobody may come between.
struct Lock(HANDLE);

impl Lock {
    fn take() -> Result<Lock, RamError> {
        unsafe {
            let h = CreateMutexW(None, false, w!(r"Global\Access_SMBUS.HTP.Method")).map_err(|_| RamError::Busy)?;
            let r = WaitForSingleObject(h, 5000);
            if r == WAIT_OBJECT_0 || r == WAIT_ABANDONED {
                return Ok(Lock(h));
            }
            let _ = CloseHandle(h);
            Err(RamError::Busy)
        }
    }
}

impl Drop for Lock {
    fn drop(&mut self) {
        unsafe {
            let _ = ReleaseMutex(self.0);
            let _ = CloseHandle(self.0);
        }
    }
}

pub struct Bus {
    handle: HANDLE,
    execute: Execute,
    close: Close,
    _lock: Lock,
}

impl Bus {
    /// Needs administrator rights and an installed PawnIO.
    pub fn open() -> Result<Bus, RamError> {
        // a module refuses to load where its chipset is not
        match Bus::load(AMD) {
            Ok(bus) if bus.pci_id() == Some(AMD_SMBUS) => {
                // port 0 is where the memory slots are
                bus.call(s!("ioctl_piix4_port_sel"), &[0], &mut [0]).map_err(|_| RamError::Unsupported)?;
                return Ok(bus);
            }
            Ok(_) | Err(RamError::Unsupported) => {}
            Err(e) => return Err(e),
        }
        let bus = Bus::load(INTEL)?;
        if bus.pci_id().is_some_and(|id| id & 0xFFFF == INTEL_VENDOR) { Ok(bus) } else { Err(RamError::Unsupported) }
    }

    fn load(module: &[u8]) -> Result<Bus, RamError> {
        let dll = sys::program_files().ok_or(RamError::DriverMissing)?.join(r"PawnIO\PawnIOLib.dll");
        let wide: Vec<u16> = dll.as_os_str().encode_wide().chain([0]).collect();
        let lock = Lock::take()?;
        unsafe {
            let lib = LoadLibraryExW(PCWSTR(wide.as_ptr()), None, LOAD_WITH_ALTERED_SEARCH_PATH)
                .map_err(|_| RamError::DriverMissing)?;
            let get = |name: PCSTR| GetProcAddress(lib, name).ok_or(RamError::DriverMissing);
            // the signatures are PawnIOLib.h's
            let open: Open = std::mem::transmute(get(s!("pawnio_open"))?);
            let load: Load = std::mem::transmute(get(s!("pawnio_load"))?);
            let execute: Execute = std::mem::transmute(get(s!("pawnio_execute"))?);
            let close: Close = std::mem::transmute(get(s!("pawnio_close"))?);
            let mut handle = HANDLE(std::ptr::null_mut::<c_void>());
            open(&mut handle).ok().map_err(|_| RamError::DriverMissing)?;
            let bus = Bus { handle, execute, close, _lock: lock };
            load(handle, module.as_ptr(), module.len()).ok().map_err(|_| RamError::Unsupported)?;
            Ok(bus)
        }
    }

    /// Device and vendor of the controller the loaded module found.
    fn pci_id(&self) -> Option<u64> {
        let mut id = [0u64; 3];
        self.call(s!("ioctl_identity"), &[], &mut id).ok()?;
        Some(id[2] & 0xFFFF_FFFF)
    }

    fn call(&self, name: PCSTR, input: &[u64], out: &mut [u64]) -> Result<(), BusError> {
        let mut n = 0usize;
        unsafe { (self.execute)(self.handle, name, input.as_ptr(), input.len(), out.as_mut_ptr(), out.len(), &mut n) }
            .ok()
            .map_err(|_| BusError)
    }

    fn transfer(&self, a: Addr, dir: u64, command: u8, kind: u64, data: u16) -> Result<u8, BusError> {
        let input = [u64::from(a.get()), dir, u64::from(command), kind, u64::from(data), 0, 0, 0, 0];
        let mut out = [0u64; 5];
        self.call(s!("ioctl_smbus_xfer"), &input, &mut out)?;
        Ok(out[0] as u8)
    }
}

impl Drop for Bus {
    fn drop(&mut self) {
        unsafe {
            let _ = (self.close)(self.handle);
        }
    }
}

impl SmBus for Bus {
    fn read_byte(&self, a: Addr) -> Result<u8, BusError> {
        self.transfer(a, READ, 0, BYTE, 0)
    }
    fn read_byte_data(&self, a: Addr, command: u8) -> Result<u8, BusError> {
        self.transfer(a, READ, command, BYTE_DATA, 0)
    }
    fn write_byte_data(&self, a: Addr, command: u8, value: u8) -> Result<(), BusError> {
        self.transfer(a, WRITE, command, BYTE_DATA, value.into()).map(drop)
    }
    fn write_word_data(&self, a: Addr, command: u8, value: u16) -> Result<(), BusError> {
        self.transfer(a, WRITE, command, WORD_DATA, value).map(drop)
    }
}
