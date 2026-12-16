//! wheel_preview: draws the MoreSlots weapon card with the REAL extracted game art through a real Direct3D 9 device and writes PNGs.
//! Device/readback/PNG helpers copied from the user's hud_overlay hud_preview (STEALTHREWORKED_ZSABOTEUR). Backdrop is flat, not the game.
//! usage: wheel_preview <art_dir> <out_dir> [width height]
use core::ffi::c_void;
use moreslots::hud::{load_art};
#[link(name = "user32")]
extern "system" {
    fn LoadLibraryA(n: *const u8) -> *mut c_void;
    fn GetProcAddress(m: *mut c_void, n: *const u8) -> *mut c_void;
    fn CreateWindowExA(ex: u32, cls: *const u8, name: *const u8, style: u32, x: i32, y: i32, w: i32, h: i32, parent: *mut c_void, menu: *mut c_void, inst: *mut c_void, p: *mut c_void) -> *mut c_void;
}
unsafe fn slot(o: *mut c_void, i: usize) -> usize { *(*(o as *const *const usize)).add(i) }
#[repr(C)] struct Pp { w: u32, h: u32, fmt: u32, count: u32, ms: u32, msq: u32, swap: u32, wnd: *mut c_void, windowed: i32, auto_ds: i32, ds_fmt: u32, flags: u32, hz: u32, interval: u32 }
#[repr(C)] struct Rect { l: i32, t: i32, r: i32, b: i32 }
#[repr(C)] struct Locked { pitch: i32, bits: *mut u8 }

struct Dev { wnd: *mut c_void, dev: *mut c_void, w: u32, h: u32 }
impl Dev {
    unsafe fn new(w: u32, h: u32) -> Result<Dev, String> {
        let m = LoadLibraryA(b"d3d9.dll\0".as_ptr()); if m.is_null() { return Err("no d3d9.dll".into()) }
        let p = GetProcAddress(m, b"Direct3DCreate9\0".as_ptr()); if p.is_null() { return Err("no Direct3DCreate9".into()) }
        let create: extern "system" fn(u32) -> *mut c_void = core::mem::transmute(p);
        let d3d = create(32); if d3d.is_null() { return Err("Direct3DCreate9 failed".into()) }
        let wnd = CreateWindowExA(0, b"STATIC\0".as_ptr(), b"hud_preview\0".as_ptr(), 0x8000_0000, 0, 0, w as i32, h as i32, core::ptr::null_mut(), core::ptr::null_mut(), core::ptr::null_mut(), core::ptr::null_mut());
        if wnd.is_null() { return Err("no window".into()) }
        let pp = Pp { w, h, fmt: 22, count: 1, ms: 0, msq: 0, swap: 1, wnd, windowed: 1, auto_ds: 0, ds_fmt: 0, flags: 0, hz: 0, interval: 0 };
        let cd: extern "system" fn(*mut c_void, u32, u32, *mut c_void, u32, *const Pp, *mut *mut c_void) -> i32 = core::mem::transmute(slot(d3d, 16));
        let mut dev = core::ptr::null_mut();
        for (ty, beh) in [(1u32, 0x20u32), (1, 0x40), (4, 0x20)] { if cd(d3d, 0, ty, wnd, beh, &pp, &mut dev) >= 0 && !dev.is_null() { return Ok(Dev { wnd, dev, w, h }) } }
        Err("CreateDevice failed (HAL and REF)".into())
    }
    unsafe fn clear_rect(&self, r: Rect, argb: u32) {
        let f: extern "system" fn(*mut c_void, u32, *const Rect, u32, u32, f32, u32) -> i32 = core::mem::transmute(slot(self.dev, 43));
        f(self.dev, 1, &r, 1, argb, 1.0, 0);
    }
    unsafe fn begin(&self) { let f: extern "system" fn(*mut c_void) -> i32 = core::mem::transmute(slot(self.dev, 41)); f(self.dev); }
    unsafe fn end(&self) { let f: extern "system" fn(*mut c_void) -> i32 = core::mem::transmute(slot(self.dev, 42)); f(self.dev); }
    unsafe fn present(&self) -> i32 { let f: extern "system" fn(*mut c_void, *const c_void, *const c_void, *mut c_void, *const c_void) -> i32 = core::mem::transmute(slot(self.dev, 17)); f(self.dev, core::ptr::null(), core::ptr::null(), core::ptr::null_mut(), core::ptr::null()) }
    #[allow(dead_code)]
    unsafe fn rs(&self, s: u32, v: u32) { let f: extern "system" fn(*mut c_void, u32, u32) -> i32 = core::mem::transmute(slot(self.dev, 57)); f(self.dev, s, v); }
    unsafe fn get_rs(&self, s: u32) -> u32 { let f: extern "system" fn(*mut c_void, u32, *mut u32) -> i32 = core::mem::transmute(slot(self.dev, 58)); let mut v = 0; f(self.dev, s, &mut v); v }
    /// BGRA rows, top first.
    unsafe fn readback(&self) -> Result<Vec<u8>, String> {
        let gbb: extern "system" fn(*mut c_void, u32, u32, u32, *mut *mut c_void) -> i32 = core::mem::transmute(slot(self.dev, 18));
        let mk: extern "system" fn(*mut c_void, u32, u32, u32, u32, *mut *mut c_void, *mut c_void) -> i32 = core::mem::transmute(slot(self.dev, 36));
        let grtd: extern "system" fn(*mut c_void, *mut c_void, *mut c_void) -> i32 = core::mem::transmute(slot(self.dev, 32));
        let (mut bb, mut sys) = (core::ptr::null_mut(), core::ptr::null_mut());
        if gbb(self.dev, 0, 0, 0, &mut bb) < 0 { return Err("GetBackBuffer".into()) }
        if mk(self.dev, self.w, self.h, 22, 2, &mut sys, core::ptr::null_mut()) < 0 { return Err("CreateOffscreenPlainSurface".into()) }
        if grtd(self.dev, bb, sys) < 0 { return Err("GetRenderTargetData".into()) }
        let lock: extern "system" fn(*mut c_void, *mut Locked, *const Rect, u32) -> i32 = core::mem::transmute(slot(sys, 13));
        let unlock: extern "system" fn(*mut c_void) -> i32 = core::mem::transmute(slot(sys, 14));
        let mut lr = Locked { pitch: 0, bits: core::ptr::null_mut() };
        if lock(sys, &mut lr, core::ptr::null(), 0x10) < 0 { return Err("LockRect".into()) }
        let mut out = Vec::with_capacity((self.w * self.h * 4) as usize);
        for y in 0..self.h { out.extend_from_slice(core::slice::from_raw_parts(lr.bits.offset(y as isize * lr.pitch as isize), (self.w * 4) as usize)); }
        unlock(sys);
        for o in [sys, bb] { let rel: extern "system" fn(*mut c_void) -> u32 = core::mem::transmute(slot(o, 2)); rel(o); }
        Ok(out)
    }
}

fn crc32(d: &[u8]) -> u32 { let mut c = 0xffff_ffffu32; for &b in d { c ^= b as u32; for _ in 0..8 { c = if c & 1 != 0 { 0xedb8_8320 ^ (c >> 1) } else { c >> 1 } } } !c }
fn adler(d: &[u8]) -> u32 { let (mut a, mut b) = (1u32, 0u32); for &x in d { a = (a + x as u32) % 65521; b = (b + a) % 65521; } (b << 16) | a }
fn png(path: &std::path::Path, w: u32, h: u32, bgra: &[u8]) {
    let mut raw = Vec::with_capacity((w * h * 3 + h) as usize);
    for y in 0..h as usize { raw.push(0); for x in 0..w as usize { let i = (y * w as usize + x) * 4; raw.extend_from_slice(&[bgra[i + 2], bgra[i + 1], bgra[i]]); } }
    let mut z = vec![0x78, 0x01]; let mut i = 0;
    while i < raw.len() { let n = (raw.len() - i).min(65535); let last = i + n >= raw.len(); z.push(last as u8); z.extend_from_slice(&(n as u16).to_le_bytes()); z.extend_from_slice(&(!(n as u16)).to_le_bytes()); z.extend_from_slice(&raw[i..i + n]); i += n; }
    z.extend_from_slice(&adler(&raw).to_be_bytes());
    let mut out = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
    let mut chunk = |t: &[u8; 4], d: &[u8]| { out.extend_from_slice(&(d.len() as u32).to_be_bytes()); let mut b = t.to_vec(); b.extend_from_slice(d); out.extend_from_slice(&b); out.extend_from_slice(&crc32(&b).to_be_bytes()); };
    let mut ihdr = Vec::new(); ihdr.extend_from_slice(&w.to_be_bytes()); ihdr.extend_from_slice(&h.to_be_bytes()); ihdr.extend_from_slice(&[8, 2, 0, 0, 0]);
    chunk(b"IHDR", &ihdr); chunk(b"IDAT", &z); chunk(b"IEND", &[]);
    std::fs::write(path, out).unwrap();
}
#[allow(dead_code)]
fn crop_zoom(src: &[u8], w: u32, x0: u32, y0: u32, cw: u32, ch: u32, z: u32) -> Vec<u8> {
    let mut o = Vec::new();
    for y in 0..ch * z { for x in 0..cw * z { let i = (((y0 + y / z) * w) + x0 + x / z) as usize * 4; o.extend_from_slice(&src[i..i + 4]); } }
    o
}
#[allow(dead_code)]
fn px(img: &[u8], w: u32, x: u32, y: u32) -> [u8; 3] { let i = ((y * w + x) * 4) as usize; [img[i + 2], img[i + 1], img[i]] }



fn main() {
    let a: Vec<String> = std::env::args().collect();
    let art = a.get(1).cloned().expect("art dir");
    let out = std::path::PathBuf::from(a.get(2).cloned().unwrap_or_else(|| ".".into()));
    let (w, h) = (a.get(3).and_then(|v| v.parse().ok()).unwrap_or(1920u32), a.get(4).and_then(|v| v.parse().ok()).unwrap_or(1080u32));
    std::fs::create_dir_all(&out).unwrap();
    println!("art loaded: {}", load_art(&art));
    unsafe {
        let d = Dev::new(w, h).expect("device");

        for (name,count,selected) in [("eight",8,Some(1)),("full",17,Some(5)),("gear",17,Some(12)),("dagger",8,Some(6)),("twelve",12,Some(7)),("open",6,None),("three",3,Some(2))] {
            if std::env::var_os("WHEEL_RESET").is_some() {
                let reset: extern "system" fn(*mut c_void, *mut Pp) -> i32 = core::mem::transmute(slot(d.dev, 16));
                let mut pp = Pp { w, h, fmt:22, count:1, ms:0, msq:0, swap:1, wnd:d.wnd, windowed:1, auto_ds:0,
                    ds_fmt:0, flags:0, hz:0, interval:0 };
                assert_eq!(reset(d.dev, &mut pp), 0, "D3D9 reset before {name}");
            }
            let (wi, hi) = (w as i32, h as i32);
            d.begin();
            d.clear_rect(Rect { l: 0, t: 0, r: wi, b: hi / 2 }, 0xff7fa8cf);
            d.clear_rect(Rect { l: 0, t: hi / 2, r: wi, b: hi }, 0xff4a4d44);
            d.clear_rect(Rect { l: wi * 6 / 10, t: 0, r: wi, b: hi * 2 / 5 }, 0xff2b2f2a);
            d.end();
            let before = (d.get_rs(27), d.get_rs(7), d.get_rs(137));
            if std::env::var("HOSTILE").is_ok() {
                // game-like leftovers: stage 0 tex coords from camera space + projected transform, stage 1 modulating, no texture bound
                let vt = *(d.dev as *const *const usize);
                let tss: extern "system" fn(*mut c_void, u32, u32, u32) -> i32 = core::mem::transmute(*vt.add(67));
                tss(d.dev as *mut c_void, 0, 11, 0x0002_0000); tss(d.dev as *mut c_void, 0, 24, 0x102);
                tss(d.dev as *mut c_void, 1, 1, 4); tss(d.dev as *mut c_void, 1, 2, 1); tss(d.dev as *mut c_void, 1, 4, 4);
            }
            let n = moreslots::wheel::preview(d.dev,count,selected);
            let after = (d.get_rs(27), d.get_rs(7), d.get_rs(137));
            let im = d.readback().unwrap();
            png(&out.join(format!("{name}.png")), w, h, &im);


            assert!(n && before==after); println!("{name} drawn and device state restored");
            let _ = d.present();
        }
    }
}

