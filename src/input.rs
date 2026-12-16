use super::*;
use crate::chain::{callbacks, Chain, Watch, N};
use std::cell::Cell;

extern "C" {
    fn input_table(unicode: i32) -> usize;
    fn on_state(dev: Handle, len: u32, data: Handle);
    fn on_events(dev: Handle, stride: u32, data: Handle, count: *mut u32, flags: u32);
}
type StateFn = unsafe extern "system" fn(Handle, u32, Handle) -> i32;
type EventsFn = unsafe extern "system" fn(Handle, u32, Handle, *mut u32, u32) -> i32;
static STATES: Chain = Chain::new();
static EVENTS: Chain = Chain::new();
thread_local! {
    static DEVICE_STATUS: Cell<[(usize, bool); 8]> = const { Cell::new([(0, false); 8]) };
    static IN_STATE: Cell<bool> = const { Cell::new(false) };
    static IN_EVENTS: Cell<bool> = const { Cell::new(false) };
}

// A device left unacquired may report the same error every frame. Only
// interrupt on a transition from a successful read, once for that device.
fn device_status(dev: Handle, hr: i32) {
    const INPUT_LOST: i32 = 0x8007001e_u32 as i32;
    const NOT_ACQUIRED: i32 = 0x8007000c_u32 as i32;
    if hr < 0 && !matches!(hr, INPUT_LOST | NOT_ACQUIRED) {
        return;
    }
    DEVICE_STATUS.with(|devices| {
        let mut entries = devices.get();
        let id = dev as usize;
        if let Some((_, ready)) = entries.iter_mut().find(|e| e.0 == id) {
            if *ready && hr < 0 {
                interrupt();
            }
            *ready = hr >= 0;
        } else if hr >= 0 {
            entries.rotate_right(1);
            entries[0] = (id, true);
        }
        devices.set(entries);
    });
}

// An overlay may still forward to a previous link. Apply each filter once.
unsafe extern "system" fn state<const I: usize>(dev: Handle, len: u32, data: Handle) -> i32 {
    let next: StateFn = core::mem::transmute(STATES.forward(I));
    IN_STATE.with(|busy| {
        if busy.replace(true) {
            return next(dev, len, data);
        }
        let hr = next(dev, len, data);
        device_status(dev, hr);
        if hr >= 0 && !data.is_null() {
            on_state(dev, len, data);
        }
        busy.set(false);
        hr
    })
}
unsafe extern "system" fn events<const I: usize>(
    dev: Handle,
    stride: u32,
    data: Handle,
    count: *mut u32,
    flags: u32,
) -> i32 {
    let next: EventsFn = core::mem::transmute(EVENTS.forward(I));
    IN_EVENTS.with(|busy| {
        if busy.replace(true) {
            return next(dev, stride, data, count, flags);
        }
        let hr = next(dev, stride, data, count, flags);
        device_status(dev, hr);
        if hr >= 0 && !count.is_null() {
            on_events(dev, stride, data, count, flags);
        }
        busy.set(false);
        hr
    })
}

#[derive(Default)]
pub struct Input {
    tables: [usize; 2],
    watches: [[Watch; 2]; 2],
    count: usize,
}
impl Input {
    pub fn poll(&mut self, live: bool, rediscover: bool) {
        if !enabled() {
            return;
        }
        let states: [StateFn; N] = callbacks!(state);
        let events: [EventsFn; N] = callbacks!(events);
        let mut count = 0;
        let mut changed = false;
        for i in 0..2 {
            if self.tables[i] == 0 || rediscover {
                let found = unsafe { input_table(i as i32) };
                if found != 0 {
                    self.tables[i] = found;
                }
            }
            let vt = self.tables[i];
            if vt == 0 || (i == 1 && vt == self.tables[0]) {
                continue;
            }
            let [a, b] = &mut self.watches[i];
            let r1 = a.refresh(vt, 9, &STATES, states.map(|f| f as usize), live);
            let r2 = b.refresh(vt, 10, &EVENTS, events.map(|f| f as usize), live);
            changed |= r1 == Ok(true) || r2 == Ok(true);
            if r1.is_err() || r2.is_err() {
                self.tables[i] = 0;
                continue;
            }
            if a.linked() && b.linked() {
                count += 1;
            }
        }
        INPUT_OK.store(count > 0, SeqCst);
        if changed || count != self.count {
            log(&format!("wheel: DirectInput chains {count}"));
            self.count = count;
        }
    }
}
