use jadro::Jazyk;
use windows::{
    Win32::{
        Foundation::{CloseHandle, HANDLE},
        Globalization::GetUserDefaultUILanguage,
        System::{
            Power::*,
            Threading::{POWER_REQUEST_CONTEXT_SIMPLE_STRING, REASON_CONTEXT, REASON_CONTEXT_0},
        },
    },
    core::PWSTR,
};

pub fn nastav_jazyk(j: Jazyk) {
    jadro::nastav_jazyk(j)
}
pub fn jazyk_systemu() -> Jazyk {
    match unsafe { GetUserDefaultUILanguage() } & 0x3ff {
        0x05 | 0x1b => Jazyk::Cestina,
        _ => Jazyk::Anglictina,
    }
}

#[must_use]
pub struct Cinnost(Option<HANDLE>);
// Požadavek patří procesu, ukončit ho smí libovolné vlákno.
unsafe impl Send for Cinnost {}
unsafe impl Sync for Cinnost {}

pub fn zacni_cinnost() -> Cinnost {
    let mut text: Vec<_> = "TimeLapse export\0".encode_utf16().collect();
    let duvod = REASON_CONTEXT {
        Version: 0,
        Flags: POWER_REQUEST_CONTEXT_SIMPLE_STRING,
        Reason: REASON_CONTEXT_0 {
            SimpleReasonString: PWSTR(text.as_mut_ptr()),
        },
    };
    unsafe {
        Cinnost(PowerCreateRequest(&duvod).ok().filter(|&h| {
            if PowerSetRequest(h, PowerRequestSystemRequired).is_ok() {
                true
            } else {
                let _ = CloseHandle(h);
                false
            }
        }))
    }
}
impl Drop for Cinnost {
    fn drop(&mut self) {
        if let Some(h) = self.0 {
            unsafe {
                let _ = PowerClearRequest(h, PowerRequestSystemRequired);
                let _ = CloseHandle(h);
            }
        }
    }
}
