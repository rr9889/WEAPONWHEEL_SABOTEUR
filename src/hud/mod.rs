//! Weapon card on screen, drawn by chaining IDirect3DDevice9::Present with the game's own HUD art (parchment, weapon icons, ink),
//! copied out of the player's installed packs by tools/extract_art.py into <scripts>\MoreSlots\*.dds.
//! The device chain and state-block discipline are copied from the user's own hud_overlay (HITMAN MIRROR, STEALTHREWORKED_ZSABOTEUR),
//! which drew in this game on 2026-12-05. The game thread updates `CARD`; the render thread only reads it (try_lock, never blocks).
pub mod card;
pub mod d3d9;
pub mod overlay;

use core::ffi::c_void;
use overlay::{Coop, Gfx, Prim};
use crate::chain::{callbacks, Chain, Watch, N};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::SeqCst};
use std::sync::Mutex;

pub static CARD: Mutex<card::Card> = Mutex::new(card::Card { cur: None, prev: None, appear: 0, changed: 0, last: 0, shown: false });
/// GetTickCount64 of the last player-inventory Update (the card hides when the game stops updating: menus, pause, loading)
pub static LAST_UPDATE: AtomicU64 = AtomicU64::new(0);
pub static ENABLED: AtomicBool = AtomicBool::new(true);
/// card anchor, thousandths of the screen: right edge, top edge, card height
pub static CARD_RIGHT: AtomicU64 = AtomicU64::new(980);
pub static CARD_TOP: AtomicU64 = AtomicU64::new(40);
pub static CARD_HEIGHT: AtomicU64 = AtomicU64::new(120);
pub const HIDE_AFTER_NO_UPDATE_MS: u64 = 300;
/// diagnostic: draw three panels every frame at the card position (solid rectangle | parchment | parchment + icon), no input needed
pub static TEST: AtomicBool = AtomicBool::new(false);
pub fn present_active() -> bool {
    let last = LAST_PRESENT.load(SeqCst);
    last != 0 && now_ms().saturating_sub(last) < 300
}

extern "system" {
    fn GetTickCount64() -> u64;
    fn Sleep(ms: u32);
    fn CreateThread(a: *mut c_void, s: usize, f: extern "system" fn(*mut c_void) -> u32, p: *mut c_void, fl: u32, id: *mut u32) -> *mut c_void;
    fn CloseHandle(h: *mut c_void) -> i32;
}
pub fn now_ms() -> u64 {
    unsafe { GetTickCount64() }
}

/// key 5 picked a gun (template hash): show / advance the card
pub fn select(hash: Option<u32>) {
    let icon = hash.and_then(card::icon_for);
    if let Some(h) = hash {
        if icon.is_none() {
            crate::log(&format!("card: no HUD icon known for weapon template {:#010x}", h));
        }
    }
    T_PRESSES.fetch_add(1, SeqCst);
    crate::log(&format!("card: show {}", icon.unwrap_or("(no icon)")));
    CARD.lock().unwrap_or_else(|e| e.into_inner()).press(now_ms(), icon);
}

// ---- art (DDS files) --------------------------------------------------------------------------------------------------------
#[derive(Clone)]
pub struct Art {
    pub w: u32,
    pub h: u32,
    pub fourcc: u32,
    pub blocks: Vec<u8>,
}
/// parse a DXT1/DXT5 DDS (as written by sab_dtex extract): 128-byte header, mip 0 blocks follow
pub fn parse_dds(b: &[u8]) -> Option<Art> {
    if b.len() < 128 || &b[..4] != b"DDS " {
        return None;
    }
    let u = |o: usize| u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]);
    let (h, w, fourcc) = (u(12), u(16), u(84));
    if fourcc != 0x3154_5844 && fourcc != 0x3554_5844 {
        return None; // DXT1 / DXT5 only
    }
    let bpb = if fourcc == 0x3154_5844 { 8 } else { 16 };
    let n = (w.div_ceil(4) * h.div_ceil(4)) as usize * bpb;
    if b.len() < 128 + n || w == 0 || h == 0 {
        return None;
    }
    Some(Art { w, h, fourcc, blocks: b[128..128 + n].to_vec() })
}
pub static ART: Mutex<Option<HashMap<&'static str, Art>>> = Mutex::new(None);

pub fn art_names() -> Vec<&'static str> {
    let mut v = vec![card::PAPER, card::INK];
    v.extend_from_slice(&ICONS);
    v
}
pub const ICONS: [&str; 28] = [
    "shr_icon_rdx_explosive_AB", "shr_icon_rdx_detonator_AB", "shr_icon_short_fuse_AB", "shr_icon_long_fuse_AB", "shr_weapon_molotov_AB",
    "shr_weapon_mp40_AB", "shr_weapon_mp44_AB", "shr_weapon_mp60_AB", "shr_weapon_sten_AB", "shr_weapon_thompson_AB", "shr_weapon_thompson_mag_AB",
    "shr_weapon_shotgun_AB", "shr_weapon_shotgunhunter_AB", "shr_weapon_sawed-off_AB", "shr_weapon_shotgun_terrorsquad_AB", "shr_weapon_mauser_AB",
    "shr_weapon_walther_silencer_AB", "shr_weapon_waltherppk_AB", "shr_weapon_luger_AB", "shr_weapon_dierker_AB", "shr_weapon_magnum_AB",
    "shr_weapon_hunting_rifle_AB", "shr_weapon_gewher_AB", "shr_weapon_karbine_AB", "shr_weapon_flamethrower_AB", "shr_weapon_panzershrek_AB",
    "shr_weapon_bazooka_AB", "shr_weapon_grenade_AB",
];

pub fn load_art(dir: &str) -> usize {
    let mut m = HashMap::new();
    let mut missing = Vec::new();
    for n in art_names() {
        match std::fs::read(format!("{}\\{}.dds", dir, n)).ok().and_then(|b| parse_dds(&b)) {
            Some(a) => {
                m.insert(n, a);
            }
            None => missing.push(n),
        }
    }
    if !missing.is_empty() {
        crate::log(&format!("card: art missing or unreadable in {}: {:?}", dir, missing));
    }
    let k = m.len();
    *ART.lock().unwrap_or_else(|e| e.into_inner()) = Some(m);
    k
}

// textures live in D3DPOOL_MANAGED (survive Reset); recreated only if the device object changes
// Detect transparent DXT5 padding once per texture, keeping a one pixel guard.
fn bounds(a:&Art)->[f32;4]{
    let full=[0.,0.,1.,1.];
    if a.fourcc!=0x35545844{return full;}
    let (mut x0,mut y0,mut x1,mut y1)=(a.w,a.h,0,0);
    let stride=a.w.div_ceil(4);
    for (block,b) in a.blocks.chunks_exact(16).enumerate(){
        let bits=u64::from_le_bytes(b[..8].try_into().unwrap())>>16;
        let (u,v)=(b[0] as u32,b[1] as u32);
        for j in 0..16{
            let index=((bits>>(3*j))&7) as u32;
            let alpha=match index{
                0=>u,1=>v,i if u>v=>((8-i)*u+(i-1)*v)/7,
                6=>0,7=>255,i=>((6-i)*u+(i-1)*v)/5,
            };
            if alpha<48{continue;}
            let x=block as u32%stride*4+j%4;
            let y=block as u32/stride*4+j/4;
            x0=x0.min(x);y0=y0.min(y);x1=x1.max(x+1);y1=y1.max(y+1);
        }
    }
    if x1<=x0 || y1<=y0{return full;}
    [x0.saturating_sub(1) as f32/a.w as f32,y0.saturating_sub(1) as f32/a.h as f32,
        (x1+1).min(a.w) as f32/a.w as f32,(y1+1).min(a.h) as f32/a.h as f32]
}
pub(crate) struct Texs {
    pub(crate) uv:HashMap<&'static str,[f32;4]>,
    dev: usize,
    pub(crate) map: HashMap<&'static str, (usize, f32, f32)>,
}
impl Drop for Texs {
    fn drop(&mut self) {
        for &(tex, _, _) in self.map.values() {
            unsafe { d3d9::release_texture(tex); }
        }
    }
}
static TEXS: Mutex<Option<Texs>> = Mutex::new(None);

pub(crate) unsafe fn textures(dev: *mut c_void) -> Option<std::sync::MutexGuard<'static, Option<Texs>>> {
    let mut g = match TEXS.try_lock() {
        Ok(g) => g,
        Err(std::sync::TryLockError::Poisoned(e)) => e.into_inner(),
        Err(std::sync::TryLockError::WouldBlock) => return None,
    };
    if g.as_ref().map_or(true, |t| t.dev != dev as usize) {
        let art = ART.lock().ok()?;
        let art = art.as_ref()?;
        let mut map = HashMap::new(); let mut uv=HashMap::new();
        for (n, a) in art {
            if let Some(t) = d3d9::create_dxt_texture(dev, a.w, a.h, a.fourcc, &a.blocks) {
                uv.insert(*n,bounds(a));
                map.insert(*n, (t, a.w as f32, a.h as f32));
            }
        }
        crate::log(&format!("card: {} of {} textures created on device {:p}", map.len(), art.len(), dev));
        *g = Some(Texs { dev: dev as usize, map, uv });
    }
    Some(g)
}

// ---- live half: Present chain -------------------------------------------------------------------------------------------------
pub const PRESENT_SLOT: usize = 17;
/// the engine's device pointer: [[0x15cffe8]+0x5f68] (proven by the hud_overlay research, research/HUD_RENDERING_OPTIONS.md)
pub const DEVICE_ROOT: usize = 0x015C_FFE8;
pub const DEVICE_OFF: usize = 0x5F68;

static PRESENT: Chain = Chain::new();
static ENGINE_DEVICE: AtomicUsize = AtomicUsize::new(0);
static LAST_PRESENT: AtomicU64 = AtomicU64::new(0);
static RETRY_AT: AtomicU64 = AtomicU64::new(0);
static REBUILD: AtomicBool = AtomicBool::new(false);
static BUSY: AtomicBool = AtomicBool::new(false);
pub static DRAWN: AtomicU64 = AtomicU64::new(0);
/// telemetry (read by the status line in hook_thread; never affects drawing)
pub static T_PRESENT: AtomicU64 = AtomicU64::new(0);
pub static T_SKIP_OFF: AtomicU64 = AtomicU64::new(0);
pub static T_SKIP_STALE: AtomicU64 = AtomicU64::new(0);
pub static T_SKIP_LOCK: AtomicU64 = AtomicU64::new(0);
pub static T_HIDDEN: AtomicU64 = AtomicU64::new(0);
pub static T_RENDER: AtomicU64 = AtomicU64::new(0);
pub static T_PRIMS: AtomicU64 = AtomicU64::new(0);
pub static T_PRESSES: AtomicU64 = AtomicU64::new(0);
static LAST_GEOM: Mutex<String> = Mutex::new(String::new());
static STATE: Mutex<Option<overlay::Overlay>> = Mutex::new(None);

type PresentFn = extern "system" fn(*mut c_void, *const c_void, *const c_void, *mut c_void, *const c_void) -> i32;

// Draw once for the engine device only. Keep BUSY through the entire
// chain because an overlay can forward to an earlier wheel callback.
extern "system" fn present_hook<const I: usize>(dev: *mut c_void, a1: *const c_void, a2: *const c_void, a3: *mut c_void, a4: *const c_void) -> i32 {
    let orig: PresentFn = unsafe { core::mem::transmute(PRESENT.forward(I)) };
    if dev as usize != ENGINE_DEVICE.load(SeqCst) || BUSY.swap(true, SeqCst) {
        return orig(dev,a1,a2,a3,a4);
    }
    let now = now_ms();
    if now >= RETRY_AT.load(SeqCst) {
        let result = std::panic::catch_unwind(|| unsafe {
            let mut gfx = d3d9::D3d9::new(dev, 0, 0);
            if gfx.test_coop() != Coop::Ok {
                lost();
                return;
            }
            if REBUILD.swap(false, SeqCst) {
                // Only release COM objects from the host render thread.
                TEXS.lock().unwrap_or_else(|e| e.into_inner()).take();
                crate::wheel::release_font();
            }
            LAST_PRESENT.store(now, SeqCst);
            draw(dev);
        });
        if result.is_err() {
            lost();
            RETRY_AT.store(now + 1500, SeqCst);
            crate::log("wheel: draw panic, retrying after cooldown");
        }
    }
    let hr = orig(dev, a1, a2, a3, a4);
    if hr < 0 { lost(); }
    BUSY.store(false, SeqCst);
    hr
}

fn lost() {
    LAST_PRESENT.store(0, SeqCst);
    REBUILD.store(true, SeqCst);
    crate::wheel::invalidate_frame();
}

unsafe fn draw(dev: *mut c_void) {
    T_PRESENT.fetch_add(1, SeqCst);
    crate::poll_keys_frame();
    if crate::wheel::present(dev) {return;}
    if TEST.load(SeqCst) {
        T_RENDER.fetch_add(1, SeqCst);
        let n = render_test(dev, now_ms());
        T_PRIMS.fetch_add(n as u64, SeqCst);
        return;
    }
    if !ENABLED.load(SeqCst) {
        T_SKIP_OFF.fetch_add(1, SeqCst);
        return;
    }
    let now = now_ms();
    let c = match CARD.try_lock() {
        Ok(g) => g.clone(),
        Err(_) => {
            T_SKIP_LOCK.fetch_add(1, SeqCst);
            return;
        }
    };
    if !c.visible_at(now) {
        T_HIDDEN.fetch_add(1, SeqCst);
        return;
    }
    let lu = LAST_UPDATE.load(SeqCst);
    if lu == 0 || now.saturating_sub(lu) > HIDE_AFTER_NO_UPDATE_MS {
        T_SKIP_STALE.fetch_add(1, SeqCst); // card wanted, but the player inventory is not updating (menu / pause / load)
        return;
    }
    T_RENDER.fetch_add(1, SeqCst);
    let n = render_card(dev, &c, now);
    T_PRIMS.fetch_add(n as u64, SeqCst);
}

/// draw the card state `c` at time `now` (Present hook and offline preview). Returns primitives drawn.
pub unsafe fn render_card(dev: *mut c_void, c: &card::Card, now: u64) -> usize {
    let Some((w, h)) = d3d9::backbuffer_size(dev) else { note("back buffer size unavailable"); return 0 };
    let Some(g) = textures(dev) else { note("textures not ready (art not loaded?)"); return 0 };
    let Some(t) = g.as_ref() else { return 0 };
    let size = |n: &str| t.map.get(n).map(|e| (e.1, e.2));
    let r = |a: &AtomicU64| a.load(SeqCst) as f32 / 1000.0;
    let quads = card::layout(c, now, w as f32, h as f32, r(&CARD_RIGHT), r(&CARD_TOP), r(&CARD_HEIGHT), &size);
    if let (Some(p), Ok(mut g)) = (quads.first(), LAST_GEOM.try_lock()) {
        *g = format!("{}x{} paper at ({:.0},{:.0}) {:.0}x{:.0} alpha {} | {} quads",
            w, h, p.1.x, p.1.y, p.1.w, p.1.h, p.1.argb >> 24, quads.len());
    }
    let prims: Vec<Prim> = quads.into_iter().filter_map(|(n, q)| t.map.get(n).map(|e| Prim::Tex(e.0, q))).collect();
    if prims.is_empty() {
        note("nothing to draw (textures missing)");
        return 0;
    }
    let mut gfx = d3d9::D3d9::new(dev, w, h);
    let Ok(mut st) = STATE.lock() else { return 0 };
    let ov = st.get_or_insert_with(overlay::Overlay::new);
    let n = ov.frame_prims(&mut gfx, &prims);
    if let Ok(mut g) = OV_STATE.try_lock() {
        *g = format!("{:?} failures {}", ov.state, ov.failures);
    }
    if n > 0 && DRAWN.fetch_add(1, SeqCst) == 0 {
        crate::log(&format!("card: first frame drawn ({} textured quads, {}x{})", n, w, h));
    }
    n
}

static NOTED: AtomicU64 = AtomicU64::new(0);
/// log a draw-path problem at most 5 times per session
fn note(what: &str) {
    if NOTED.fetch_add(1, SeqCst) < 5 {
        crate::log(&format!("card: not drawn: {}", what));
    }
}

/// diagnostic panels, right to left: [parchment + ink + icon] at the card position, [parchment only] left of it, [solid red quad] left of that.
/// The solid quad uses the same untextured path the 0.5.0 slot bar drew with in game.
pub unsafe fn render_test(dev: *mut c_void, now: u64) -> usize {
    let Some((w, h)) = d3d9::backbuffer_size(dev) else { note("back buffer size unavailable"); return 0 };
    let Some(g) = textures(dev) else { note("textures not ready (art not loaded?)"); return 0 };
    let Some(t) = g.as_ref() else { return 0 };
    let size = |n: &str| t.map.get(n).map(|e| (e.1, e.2));
    let r = |a: &AtomicU64| a.load(SeqCst) as f32 / 1000.0;
    let now = now.max(10_000); // fully faded in, no swap in progress
    let c = card::Card { cur: Some("shr_weapon_mp40_AB"), prev: None, appear: 0, changed: 0, last: now, shown: true };
    let full = card::layout(&c, now, w as f32, h as f32, r(&CARD_RIGHT), r(&CARD_TOP), r(&CARD_HEIGHT), &size);
    let mut prims: Vec<Prim> = Vec::new();
    let geom;
    if let Some((_, p)) = full.first() {
        let step = p.w + 16.0;
        prims.push(Prim::Quad(overlay::Quad { x: p.x - 2.0 * step, y: p.y, w: p.w, h: p.h, argb: 0xffc0_2020 }));
        if let Some(e) = t.map.get(card::PAPER) {
            prims.push(Prim::Tex(e.0, overlay::Quad { x: p.x - step, ..*p }));
        }
        geom = format!("TEST {}x{} card at ({:.0},{:.0}) {:.0}x{:.0}, panels at x {:.0} / {:.0} / {:.0}", w, h, p.x, p.y, p.w, p.h, p.x - 2.0 * step, p.x - step, p.x);
    } else {
        // paper texture missing: still draw the solid quad where the card should be
        let ch = (r(&CARD_HEIGHT) * h as f32).round();
        let q = overlay::Quad { x: r(&CARD_RIGHT) * w as f32 - 2.0 * ch, y: r(&CARD_TOP) * h as f32, w: 2.0 * ch, h: ch, argb: 0xffc0_2020 };
        geom = format!("TEST {}x{} paper texture missing; solid quad only at ({:.0},{:.0})", w, h, q.x, q.y);
        prims.push(Prim::Quad(q));
    }
    prims.extend(full.into_iter().filter_map(|(n, q)| t.map.get(n).map(|e| Prim::Tex(e.0, q))));
    if let Ok(mut g) = LAST_GEOM.try_lock() {
        *g = format!("{} | {} prims", geom, prims.len());
    }
    let mut gfx = d3d9::D3d9::new(dev, w, h);
    let Ok(mut st) = STATE.lock() else { return 0 };
    let ov = st.get_or_insert_with(overlay::Overlay::new);
    let n = ov.frame_prims(&mut gfx, &prims);
    if let Ok(mut g) = OV_STATE.try_lock() {
        *g = format!("{:?} failures {}", ov.state, ov.failures);
    }
    if n > 0 && DRAWN.fetch_add(1, SeqCst) == 0 {
        crate::log(&format!("card TEST: first frame drawn ({} of {} prims, {}x{})", n, prims.len(), w, h));
    }
    n
}

fn rd32(a: usize) -> Option<usize> {
    crate::rd_u32(a).map(|v| v as usize)
}
pub fn engine_device() -> Option<*mut c_void> {
    let r = rd32(DEVICE_ROOT).filter(|r| *r != 0)?;
    rd32(r + DEVICE_OFF).filter(|d| *d != 0).map(|d| d as *mut c_void)
}

fn install(dev: *mut c_void, watch: &mut Watch, live: bool) -> Result<bool, &'static str> {
    // Read through the guarded reader. Device recreation can overlap this poll.
    let vt = rd32(dev as usize).ok_or("device unavailable")?;
    let hooks: [PresentFn;N] = callbacks!(present_hook);
    if ENGINE_DEVICE.swap(dev as usize, SeqCst) != dev as usize { lost(); }
    watch.refresh(vt, PRESENT_SLOT, &PRESENT, hooks.map(|f| f as usize), live)
}

static ART_DIR: Mutex<Option<String>> = Mutex::new(None);
static OV_STATE: Mutex<String> = Mutex::new(String::new());

/// one status line every 5 s, only when something moved: every stage of input -> card -> screen, so a live run shows where it stops
fn status_line(last: &mut [u64; 12]) {
    let now = [crate::T_KEY_RAW.load(SeqCst), crate::T_KEY_BLOCKED.load(SeqCst), crate::T_UPDATES.load(SeqCst), T_PRESSES.load(SeqCst),
        T_PRESENT.load(SeqCst), T_HIDDEN.load(SeqCst), T_SKIP_STALE.load(SeqCst), T_SKIP_LOCK.load(SeqCst), T_RENDER.load(SeqCst), T_PRIMS.load(SeqCst),
        crate::T_KEY_FRAME.load(SeqCst), crate::T_KEY_UPDATE.load(SeqCst)];
    let d: Vec<u64> = now.iter().zip(last.iter()).map(|(a, b)| a - b).collect();
    let tex = TEXS.try_lock().ok().and_then(|g| g.as_ref().map(|t| t.map.len())).map_or("not created".to_string(), |n| n.to_string());
    crate::log(&format!(
        "card status (last 5 s): key5 down {} (window not focused {}) | key5 edges: frame poll {}, given to Update {} | player updates {} | card shows {} | Present {}, hidden {}, stale-skip {}, lock-skip {}, rendered {} frames / {} prims | textures {} | overlay {} | last {}",
        d[0], d[1], d[10], d[11], d[2], d[3], d[4], d[5], d[6], d[7], d[8], d[9], tex,
        OV_STATE.try_lock().map(|g| g.clone()).unwrap_or_default(), LAST_GEOM.try_lock().map(|g| g.clone()).unwrap_or_default()));
    *last = now;
}

/// loads the art, waits for the device (only after the player inventory has updated once: past intro movies and SkipIntro's chain),
/// then chains Present
extern "system" fn hook_thread(_: *mut c_void) -> u32 {
    let dir = ART_DIR.lock().ok().and_then(|g| g.clone()).unwrap_or_default();
    let k = load_art(&dir);
    crate::log(&format!("card: {} textures loaded from {}", k, dir));
    let mut input = crate::wheel::input::Input::default();
    input.poll(false, true);
    let mut watch = Watch::default();
    let mut was_live = false;
    let mut n = 0u32;
    let mut last = [0u64; 12];
    loop {
        unsafe { Sleep(500) };
        n = n.wrapping_add(1);
        let updated = LAST_UPDATE.load(SeqCst);
        let live = updated != 0 && now_ms().saturating_sub(updated) < 300 && crate::foreground_is_ours();
        if !live { crate::wheel::interrupt(); }
        if live && !was_live { crate::log("wheel: foreground gameplay resumed"); }
        if !live && was_live { crate::log("wheel: input suspended (focus or player updates)"); }
        input.poll(live, live && !was_live);
        was_live = live;
        if (ENABLED.load(SeqCst) || TEST.load(SeqCst)) && n % 10 == 0 && watch.linked() {
            status_line(&mut last);
        }
        if LAST_UPDATE.load(SeqCst) == 0 {
            continue;
        }
        let Some(dev) = engine_device() else {
            if ENGINE_DEVICE.swap(0, SeqCst) != 0 { lost(); }
            if n % 60 == 1 {
                crate::log("card: waiting for the game's D3D9 device");
            }
            continue;
        };
        match install(dev, &mut watch, live) {
            Ok(true) => crate::log(&format!("card: Present chained on device {:p}", dev)),
            Ok(false) => {}
            Err(e) => {
                if n % 10 == 1 { crate::log(&format!("card: hook not installed: {}", e)); }
            }
        }
    }
}

pub fn start(art_dir: String) {
    *ART_DIR.lock().unwrap_or_else(|e| e.into_inner()) = Some(art_dir);
    unsafe {
        let t = CreateThread(core::ptr::null_mut(), 0, hook_thread, core::ptr::null_mut(), 0, core::ptr::null_mut());
        if !t.is_null() {
            CloseHandle(t);
        }
    }
}

