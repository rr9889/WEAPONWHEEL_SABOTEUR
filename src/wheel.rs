//! Only Update may resolve inventory handles. Present sees a frozen menu and the selection.
use super::*;
use hud::overlay::{Coop, Gfx};
use std::f32::consts::TAU;
#[path = "dagger.rs"]
mod dagger;
pub(crate) use dagger::step_velocity;
const DAGGER: u32 = 0x162c25f6;
fn game_file(relative: &str) -> std::path::PathBuf {
    std::path::PathBuf::from(module_dir())
        .join("..")
        .join(relative)
}
fn request_file() -> std::path::PathBuf {
    game_file("SABSE/wheel_dagger.req")
}
static RESTORE: AtomicBool = AtomicBool::new(false);
fn clear_request() {
    let _ = std::fs::remove_file(request_file());
}
static PAGE_SIZE: AtomicUsize = AtomicUsize::new(12);
static KEY: AtomicI32 = AtomicI32::new(81);
static HOLD: AtomicU64 = AtomicU64::new(160);
static ONLY: AtomicBool = AtomicBool::new(true);
static RANGE: AtomicI32 = AtomicI32::new(90);
static LAST_FRAME: AtomicU64 = AtomicU64::new(0);
static INPUT_OK: AtomicBool = AtomicBool::new(false);
extern "C" {
    fn wheel_release();
    fn wheel_release_font();
    fn wheel_mouse(active: i32, delta: *mut i32);
    fn wheel_mode(only: i32, q: i32);
    fn wheel_tap();
    fn paint_wheel(
        dev: Handle,
        w: u32,
        h: u32,
        entries: *const Entry,
        n: i32,
        sel: i32,
        age: f32,
        page: i32,
        pages: i32,
    ) -> i32;
}
pub fn configure(ini: &str) {
    clear_request();
    dagger::configure_step(ini);
    let _ = std::fs::remove_file(game_file("SABSE/wheel_attack.req"));
    let _ = std::fs::remove_file(game_file("SABSE/wheel_aim.req"));
    RESTORE.store(
        ini_int(ini, "WheelDagger", 1) != 0
            && game_file("SABSE/mods/weaponwheel/main.lua").is_file(),
        SeqCst,
    );
    log(&format!("wheel: restore dagger {}", RESTORE.load(SeqCst)));
    PAGE_SIZE.store(
        ini_int(ini, "WheelPageSize", 12).clamp(6, 26) as usize,
        SeqCst,
    );
    KEY.store(ini_int(ini, "WheelKey", 81).clamp(0, 255), SeqCst);
    HOLD.store(
        ini_int(ini, "WheelHoldMs", 160).clamp(0, 600) as u64,
        SeqCst,
    );
    ONLY.store(ini_int(ini, "WheelOnly", 1) != 0, SeqCst);
    RANGE.store(ini_int(ini, "WheelRadius", 90).clamp(30, 500), SeqCst);
    log(&format!(
        "wheel: key {} only {} radius {}",
        KEY.load(SeqCst),
        ONLY.load(SeqCst),
        RANGE.load(SeqCst)
    ));
}
pub fn enabled() -> bool {
    KEY.load(SeqCst) != 0
}
#[path = "input.rs"]
pub(crate) mod input;
// A focus transition can occur entirely between two inventory updates.
// Only Update drops requests. Other threads invalidate the old gesture and
// release DirectInput immediately without touching any game-owned pointers.
static GENERATION: AtomicUsize = AtomicUsize::new(0);
static SUSPENDED: AtomicBool = AtomicBool::new(true);
pub(crate) fn interrupt() {
    if !enabled() || SUSPENDED.swap(true, SeqCst) { return; }
    GENERATION.fetch_add(1, SeqCst);
    LATCH.store(0, SeqCst);
    unsafe { wheel_release(); }
}

pub(crate) fn invalidate_frame() {
    LAST_FRAME.store(0, SeqCst);
    interrupt();
}

pub(crate) unsafe fn release_font() {
    wheel_release_font();
}

fn current_frame(now: u64) -> bool {
    let last = LAST_FRAME.load(SeqCst);
    last != 0 && now.saturating_sub(last) < 300
}

pub fn exclusive() -> bool {
    ONLY.load(SeqCst)
        && INPUT_OK.load(SeqCst)
        && enabled()
        && !SUSPENDED.load(SeqCst)
        && current_frame(hud::now_ms())
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Gun,
    Bag,
    Melee,
    Fists,
}
#[derive(Clone, Debug)]
pub struct Choice {
    kind: Kind,
    item: usize,
    id: u32,
    hash: u32,
    name: String,
    held: bool,
    ammo: String,
}
fn label(hash: u32, kind: Kind) -> String {
    match hash {
        _ if kind == Kind::Fists => "FISTS",
        0x5d951305 => "STICK GRENADE",
        0x18a88794 => "DYNAMITE",
        0x162c25f6 => "DAGGER",
        0xc6278677 => "SILENCED PPK",
        0xf076d653 => "WALTHER PPK",
        0x1055fb93 => "PUMP SHOTGUN",
        0x1676aa66 => "SAWED-OFF",
        0x6d2f93c6 => "DOUBLE BARREL",
        0xd866d6ea => "LEE-ENFIELD",
        _ => {
            return names::NAMES
                .iter()
                .find(|(h, _)| *h == hash)
                .map(|(_, s)| s.to_ascii_uppercase())
                .unwrap_or_else(|| format!("ITEM {hash:08X}"))
        }
    }
    .into()
}
impl Choice {
    fn category(&self) -> &'static str {
        match self.kind {
            Kind::Fists | Kind::Melee => "MELEE",
            Kind::Bag => match self.hash {
                0x5d951305 => "THROWABLE",
                0xb6934881 | 0x66140b49 => "DETONATOR",
                _ => "EXPLOSIVE",
            },
            Kind::Gun => match self.hash {
                0xd48c7d34 | 0x7a29ca6f | 0x92a3a270 | 0xfd9a6de0 | 0x4876e5ca | 0x13253c90
                | 0x9c8f2739 | 0xf076d653 | 0xc6278677 => "PISTOL",
                0xd0459a41 | 0xfb775a00 | 0x94e35125 | 0xc2b982f9 | 0x00cefdef | 0x6d022344
                | 0x53733e81 | 0xd866d6ea | 0xf6ce6319 => "RIFLE",
                0xde485604 | 0x2f6ebc22 | 0xfde51d80 | 0x46ec280c => "LAUNCHER",
                0x6d2f93c6 | 0x1676aa66 | 0x1055fb93 | 0x3a72720b => "SHOTGUN",
                0x9ed865ed | 0xe0488686 | 0xa4fdf312 | 0x47b6aa4c | 0xbf5f6c6a | 0x3fa22967 => {
                    "SUBMACHINE GUN"
                }
                _ => "FIREARM",
            },
        }
    }
    unsafe fn matches(&self, inv: usize, s: usize) -> bool {
        entry_item(inv, s) == Some(self.item)
            && entry_addr(inv, s).is_some_and(|a| r32(a) == self.id)
    }
    unsafe fn locate(&self, inv: usize) -> Option<usize> {
        let lay = layout();
        match self.kind {
            Kind::Gun => lay.gun_slots().into_iter().find(|&s| self.matches(inv, s)),
            Kind::Bag => BAG_SLOTS.into_iter().find(|&s| self.matches(inv, s)),
            Kind::Melee if lay.melee && self.matches(inv, lay.melee_slot()) => {
                Some(lay.melee_slot())
            }
            _ => None,
        }
    }
}

// Retail HUD (0x783fd6) reads the weapon's +0x240 interface. Its loaded count
// is +0x24 and vtable[2] queries the owner's reserve. Only accept the verified
// retail implementation and a live player owner. No guess for other classes.
unsafe fn ammo(inv: usize, it: usize) -> String {
    let Some(w) = weapon_of(it) else {
        return String::new();
    };
    if rd_u32(w + 0x240) != Some(0xfd687c)
        || rd_u32(0xfd6884) != Some(0x6b7060)
        || rd_u32(w + 0x1f4) != Some((inv - HUMAN_INV) as u32)
    {
        return String::new();
    }
    let Some(bp) = rd_u32(w + 0x280).filter(|&v| v != 0) else {
        return String::new();
    };
    if rd_u32(bp as usize + 0x100).unwrap_or(0) == 0 {
        return String::new();
    }
    let loaded = rd_u32(w + 0x264).unwrap_or(u32::MAX);
    if loaded > 9999 {
        return String::new();
    }
    let reserve: unsafe extern "thiscall" fn(usize) -> u32 = core::mem::transmute(0x6b7060usize);
    let count = reserve(w + 0x240);
    if count > 9999 {
        return String::new();
    }
    format!("{loaded} / {count}")
}
unsafe fn choices(inv: usize) -> Vec<Choice> {
    let lay = layout();
    let hand = entry_item(inv, 0);
    let mut out = Vec::<Choice>::new();
    let mut add = |s: usize, kind: Kind| {
        let Some(it) = entry_item(inv, s) else { return };
        let hash = item_hash(it).unwrap_or(0);
        if out.iter().any(|c| {
            c.item == it || (kind == Kind::Bag && c.kind == kind && hash != 0 && hash == c.hash)
        }) {
            return;
        }
        out.push(Choice {
            kind,
            item: it,
            id: r32(entry_addr(inv, s).unwrap()),
            hash,
            name: label(hash, kind),
            held: s == 0,
            ammo: if kind == Kind::Gun {
                ammo(inv, it)
            } else {
                String::new()
            },
        });
    };
    for it in ring_order(inv) {
        if let Some(s) = std::iter::once(0)
            .chain(lay.gun_slots())
            .find(|&s| entry_item(inv, s) == Some(it))
        {
            add(s, Kind::Gun);
        }
    }
    let melee_held =
        lay.melee && hand.is_some_and(|it| r32(it + ITEM_SLOT_OVERRIDE) == lay.melee_slot() as u32);
    if !melee_held && hand.is_some_and(|it| !is_gun(it) && weapon_of(it).is_some()) {
        add(0, Kind::Bag);
    }
    for s in BAG_SLOTS {
        if entry_item(inv, s).is_some_and(|it| weapon_of(it).is_some()) {
            add(s, Kind::Bag);
        }
    }
    if lay.melee {
        add(if melee_held { 0 } else { lay.melee_slot() }, Kind::Melee);
    }
    if lay.melee && RESTORE.load(SeqCst) && !out.iter().any(|c| c.kind == Kind::Melee) {
        out.push(Choice {
            kind: Kind::Melee,
            item: 0,
            id: 0,
            hash: DAGGER,
            held: false,
            name: label(DAGGER, Kind::Melee),
            ammo: String::new(),
        });
    }
    // Bag order must not rotate whenever a selection moves to hands.
    out.sort_by_key(|c| match c.kind {
        Kind::Gun => 0,
        Kind::Melee | Kind::Fists => u64::MAX,
        Kind::Bag => match c.hash {
            0x5d951305 => 1,
            0x2099d58f => 2,
            0x18a88794 => 3,
            0xb6934881 => 4,
            h => 5 + h as u64,
        },
    });
    for c in &mut out {
        if c.kind == Kind::Bag {
            let n = std::iter::once(0)
                .chain(BAG_SLOTS)
                .filter_map(|s| entry_item(inv, s))
                .filter(|&it| it == c.item || (c.hash != 0 && item_hash(it) == Some(c.hash)))
                .count();
            c.ammo = n.to_string();
        }
    }
    out.push(Choice {
        kind: Kind::Fists,
        item: 0,
        id: 0,
        hash: 0,
        name: "FISTS".into(),
        held: hand.is_none(),
        ammo: String::new(),
    });
    out
}

#[derive(Default)]
struct Pointer {
    x: f32,
    y: f32,
    sel: Option<usize>,
    arrows: u8,
}
impl Pointer {
    fn aim(&mut self, n: usize, delta: [i32; 3], keys: u8) {
        let edge = keys & !self.arrows;
        self.arrows = keys;
        let step = if edge & 1 != 0 || delta[2] < 0 {
            1
        } else if edge & 2 != 0 || delta[2] > 0 {
            -1
        } else {
            0
        };
        if step != 0 {
            let i = self
                .sel
                .map(|i| (i as i32 + step).rem_euclid(n as i32) as usize)
                .unwrap_or(if step == 1 { 0 } else { n - 1 });
            let a = TAU * i as f32 / n as f32;
            self.x = a.sin();
            self.y = -a.cos();
            self.sel = Some(i);
        } else if delta[0] != 0 || delta[1] != 0 {
            let r = RANGE.load(SeqCst) as f32;
            self.x += delta[0] as f32 / r;
            self.y += delta[1] as f32 / r;
            let mag = self.x.hypot(self.y);
            if mag > 1.0 {
                self.x /= mag;
                self.y /= mag;
            }
            self.sel = (mag > 0.2).then(|| {
                ((self.x.atan2(-self.y) / TAU * n as f32).round() as i32).rem_euclid(n as i32)
                    as usize
            });
        }
    }
}

// Balance the pages so adding a 13th item never creates a page of one.
// Boundaries are frozen from press through release, even during pickups.
#[derive(Clone, Copy)]
struct Pages {
    current: usize,
    count: usize,
    len: usize,
}
impl Pages {
    fn new(len: usize, held: usize, limit: usize) -> Self {
        let count = len.div_ceil(limit);
        Self {
            current: held * count / len,
            count,
            len,
        }
    }
    fn visible(&self) -> std::ops::Range<usize> {
        let start = |i: usize| (i * self.len).div_ceil(self.count);
        start(self.current)..start(self.current + 1)
    }
    fn turn(&mut self, dir: i32) {
        self.current = (self.current as i32 + dir).rem_euclid(self.count as i32) as usize;
    }
}
struct Menu {
    pages: Pages,
    page_keys: u8,
    scrolled: Option<u64>,
    items: Vec<Choice>,
    pointer: Pointer,
    start: u64,
    drawn: u64,
}
struct Request {
    target: Choice,
    start: u64,
    requested: bool,
    last_stow: Option<u64>,
    issued: bool,
}
impl Drop for Request {
    fn drop(&mut self) {
        if self.requested {
            clear_request();
        }
    }
}
impl Request {
    // Re-resolve by salted handle after stow. A different item in the same slot is never substituted.
    unsafe fn advance(&mut self, inv: usize, now: u64) -> bool {
        if self.target.kind == Kind::Melee && self.target.item == 0 {
            if now.saturating_sub(self.start) > 3500 {
                log("wheel: dagger unavailable");
                return false;
            }
            let slot = layout().melee_slot();
            if let Some(it) = entry_item(inv, slot) {
                if item_hash(it) != Some(DAGGER) {
                    return false;
                }
                self.target.item = it;
                self.target.id = r32(entry_addr(inv, slot).unwrap());
                log("wheel: dagger acquired");
                clear_request();
            } else if entry_item(inv, 0).and_then(item_hash) == Some(DAGGER) {
                log("wheel: confirmed DAGGER in hands");
                return false;
            } else {
                if !self.requested && is_idle(inv) {
                    let token = format!("{}-{}\n", GetCurrentProcessId(), now);
                    if std::fs::write(request_file(), token).is_err() {
                        log("wheel: request write failed");
                        return false;
                    }
                    self.requested = true;
                    log("wheel: requested dagger");
                }
                return true;
            }
        }
        let c = &self.target;
        let empty = entry_item(inv, 0).is_none();
        if (c.kind == Kind::Fists && empty) || c.matches(inv, 0) {
            log(&format!("wheel: confirmed {}", c.name));
            return false;
        }
        if now.saturating_sub(self.start) > 4000 {
            log(&format!(
                "wheel: equip timed out, idle {} held {:?} issued {}",
                is_idle(inv),
                entry_item(inv, 0).map(item_name),
                self.issued
            ));
            return false;
        }
        // Match the retail cycle path. RDX can stay in an active inventory state until holstered.
        // Wait for idle only before TakeOut, never before requesting a stow.
        if self.issued || (empty && !is_idle(inv)) {
            return true;
        }
        let slot = c.locate(inv);
        if slot.is_none() && c.kind != Kind::Fists {
            log("wheel: stale selection discarded");
            return false;
        }
        if !empty {
            if self.last_stow.is_none_or(|at| now.saturating_sub(at) > 600) {
                self.last_stow = Some(now);
                log("wheel: holster");
                holster(inv);
            }
            return true;
        }
        let Some(s) = slot else { return false };
        log(&format!("wheel: draw {} from {}", c.name, s));
        self.issued = true;
        if c.kind == Kind::Gun {
            draw_slot(inv, s);
        } else {
            let last = r32(inv + 0x10);
            take_out(inv, s);
            w32(inv + 0x10, last);
            LAST_DRAWN.store(c.item, SeqCst);
        }
        true
    }
}
#[derive(Default)]
struct State {
    generation: usize,
    attack: u8,
    swing: Option<dagger::Swing>,
    alternate: bool,
    focus: dagger::Focus,
    inv: usize,
    down: bool,
    pressed: Option<u64>,
    menu: Option<Menu>,
    req: Option<Request>,
}
impl State {
    // A held key at resume must be released before a new selection can start.
    fn poll_hold(&mut self, down: bool, generation: usize, cancel: bool) -> Option<bool> {
        let press = down && !self.down;
        self.down = down;
        let interrupted = self.generation != generation;
        self.generation = generation;
        if cancel || interrupted {
            if self.pressed.is_some() || self.menu.is_some() || self.req.is_some() {
                log("wheel: cancelled interrupted selection");
            }
            self.pressed = None;
            self.menu = None;
            self.req = None;
            None
        } else {
            Some(press)
        }
    }
}
static STATE: std::sync::LazyLock<Mutex<State>> =
    std::sync::LazyLock::new(|| Mutex::new(State::default()));
pub unsafe fn update(inv: usize) -> bool {
    if !enabled() {
        return false;
    }
    let now = hud::now_ms();
    let mut st = STATE.lock().unwrap_or_else(|e| e.into_inner());
    let key = |v| GetAsyncKeyState(v) < 0;
    let down = key(KEY.load(SeqCst));
    let held = (key(69) as u8) | (((key(1) || key(70)) as u8) << 1);
    let edge = held & !st.attack;
    st.attack = held;
    let active = foreground_is_ours() && current_frame(now)
        && now.saturating_sub(hud::LAST_UPDATE.load(SeqCst)) <= 300
        && !key(0x5b) && !key(0x5c); // Windows key, including Win+G
    if !active { interrupt(); }
    let generation = GENERATION.load(SeqCst);
    let cancel = !active || st.inv != inv || key(27) || key(9);
    let gesture = st.poll_hold(down, generation, cancel);
    if active && SUSPENDED.swap(false, SeqCst) {
        log("wheel: ready after focus or device change");
    }
    let on_q = KEY.load(SeqCst) == 81 && INPUT_OK.load(SeqCst);
    wheel_mode((active && exclusive()) as i32, (active && on_q) as i32);
    let mut delta = [0; 3];
    let valid = gesture.is_some() && !down && st.menu.is_none() && st.req.is_none();
    dagger::tick(&mut st, inv, now, valid && !key(67) && !key(54), edge);
    let Some(press) = gesture else {
        st.inv = inv;
        wheel_mouse(0, delta.as_mut_ptr());
        return false;
    };
    if press {
        st.req = None;
    }
    if let Some(req) = &mut st.req {
        if !req.advance(inv, now) {
            st.req = None;
        }
        return true;
    }
    if press && PENDING.lock().unwrap().is_none() {
        st.pressed = Some(now);
    }
    if !down {
        if let Some(at) = st.pressed.take() {
            if on_q && now.saturating_sub(at) < HOLD.load(SeqCst) {
                wheel_tap();
            }
        }
    }
    if st
        .pressed
        .is_some_and(|at| now.saturating_sub(at) >= HOLD.load(SeqCst))
    {
        st.pressed = None;
        let items = choices(inv);
        log(&format!(
            "wheel: open {:?}",
            items.iter().map(|c| (&c.name, &c.ammo)).collect::<Vec<_>>()
        ));
        let held = items.iter().position(|c| c.held).unwrap_or(0);
        let pages = Pages::new(items.len(), held, PAGE_SIZE.load(SeqCst));
        st.menu = Some(Menu {
            pages,
            page_keys: 0,
            scrolled: None,
            items,
            pointer: Pointer::default(),
            start: now,
            drawn: 0,
        });
    }
    if st.menu.is_none() {
        return false;
    }
    wheel_mouse(down as i32, delta.as_mut_ptr());
    if down {
        let m = st.menu.as_mut().unwrap();
        let keys = (key(39) || key(40)) as u8 | (((key(37) || key(38)) as u8) << 1);
        if m.pages.count > 1 {
            let pg = key(34) as u8 | ((key(33) as u8) << 1);
            let edge = pg & !m.page_keys;
            m.page_keys = pg;
            let scroll = if m.scrolled.is_none_or(|t| now.saturating_sub(t) > 130) {
                -delta[2].signum()
            } else {
                0
            };
            delta[2] = 0;
            let dir = match edge {
                1 => 1,
                2 => -1,
                _ => scroll,
            };
            if dir != 0 {
                m.pages.turn(dir);
                m.scrolled = Some(now);
                m.pointer = Pointer::default();
                m.drawn = 0;
                log(&format!(
                    "wheel: page {}/{}",
                    m.pages.current + 1,
                    m.pages.count
                ));
            }
        }
        m.pointer.aim(m.pages.visible().len(), delta, keys);
    } else if let Some(m) = st.menu.take() {
        if let Some(i) = m
            .pointer
            .sel
            .filter(|_| m.drawn != 0 && now.saturating_sub(m.drawn) < 300)
        {
            let target = m.items[m.pages.visible().start + i].clone();
            log(&format!("wheel: selected {}", target.name));
            let mut req = Request {
                target,
                start: now,
                issued: false,
                requested: false,
                last_stow: None,
            };
            if req.advance(inv, now) {
                st.req = Some(req);
            }
        } else {
            log("wheel: cancelled");
        }
    }
    true
}

#[repr(C)]
struct Entry {
    icon: usize,
    aspect: f32,
    uv: [f32; 4],
    held: i32,
    name: [u8; 48],
    category: [u8; 24],
    ammo: [u8; 24],
}
fn bytes<const N: usize>(s: &str) -> [u8; N] {
    let mut b = [0; N];
    let n = s.len().min(N - 1);
    b[..n].copy_from_slice(&s.as_bytes()[..n]);
    b
}
pub unsafe fn present(dev: Handle) -> bool {
    if !enabled() {
        return false;
    }
    let now = hud::now_ms();
    let prev = LAST_FRAME.swap(now, SeqCst);
    if prev != 0 && now.saturating_sub(prev) >= 300 { interrupt(); }
    if !foreground_is_ours() || now.saturating_sub(hud::LAST_UPDATE.load(SeqCst)) > 300 {
        interrupt();
        return false;
    }
    if SUSPENDED.load(SeqCst) {
        return false;
    }
    let mut state = match STATE.try_lock() {
        Ok(g) => g,
        Err(std::sync::TryLockError::Poisoned(e)) => e.into_inner(),
        Err(std::sync::TryLockError::WouldBlock) => return false,
    };
    if state.generation != GENERATION.load(SeqCst) { return false; }
    let Some(m) = state.menu.as_mut() else {
        state.focus.draw(dev, now);
        return false;
    };
    if render(
        dev,
        &m.items[m.pages.visible()],
        m.pointer.sel,
        now.saturating_sub(m.start) as f32,
        m.pages,
    ) {
        if m.drawn == 0 {
            log("wheel: rendered");
        }
        m.drawn = now;
    } else {
        // Never accept a release against a selection the player cannot see.
        m.drawn = 0;
        interrupt();
        log("wheel: render interrupted, retry on next hold");
    }
    true
}
unsafe fn render(
    dev: Handle,
    items: &[Choice],
    sel: Option<usize>,
    age: f32,
    pages: Pages,
) -> bool {
    let Some((w, h)) = hud::d3d9::backbuffer_size(dev) else {
        return false;
    };
    let Some(guard) = hud::textures(dev) else {
        return false;
    };
    let Some(tex) = guard.as_ref() else {
        return false;
    };
    let entries: Vec<_> = items
        .iter()
        .map(|c| {
            let (icon, width, height) = hud::card::icon_for(c.hash)
                .and_then(|name| tex.map.get(name))
                .copied()
                .unwrap_or((0, 1., 1.));
            let uv = hud::card::icon_for(c.hash)
                .and_then(|n| tex.uv.get(n))
                .copied()
                .unwrap_or([0., 0., 1., 1.]);
            Entry {
                icon,
                uv,
                aspect: (width * (uv[2] - uv[0])) / (height * (uv[3] - uv[1])),
                held: c.held as i32,
                name: bytes(&c.name),
                category: bytes(c.category()),
                ammo: bytes(&c.ammo),
            }
        })
        .collect();
    let mut gfx = hud::d3d9::D3d9::new(dev, w, h);
    if gfx.test_coop() != Coop::Ok || gfx.begin().is_err() {
        return false;
    }
    let ok = paint_wheel(
        dev,
        w,
        h,
        entries.as_ptr(),
        entries.len() as i32,
        sel.map_or(-1, |i| i as i32),
        age,
        pages.current as i32 + 1,
        pages.count as i32,
    );
    gfx.end();
    ok != 0
}
pub unsafe fn preview(dev: Handle, n: usize, sel: Option<usize>) -> bool {
    let mut items = vec![];
    let hashes = [
        0x6d022344, 0xc6278677, 0x9ed865ed, 0x1055fb93, 0x5d951305, 0x2099d58f, 0x162c25f6,
        0xf6ce6319, 0x4876e5ca, 0xde485604, 0xbf5f6c6a, 0x18a88794, 0xb6934881, 0x66140b49,
        0xf0ffe638, 0xd96851c3, 0x2f6ebc22,
    ];
    for i in 0..n {
        let (hash, kind) = if i + 1 == n {
            (0, Kind::Fists)
        } else {
            (
                hashes[i],
                match i {
                    4 | 5 | 11..=16 => Kind::Bag,
                    6 => Kind::Melee,
                    _ => Kind::Gun,
                },
            )
        };
        items.push(Choice {
            kind,
            item: 0,
            id: 0,
            hash,
            name: label(hash, kind),
            held: i == 0,
            ammo: match kind {
                Kind::Gun => "8 / 32",
                Kind::Bag => "2",
                _ => "",
            }
            .into(),
        });
    }
    let pages = Pages::new(n, sel.unwrap_or(0), 12);
    render(
        dev,
        &items[pages.visible()],
        sel.map(|i| i - pages.visible().start),
        200.,
        pages,
    )
}

// 49ace5 is inside WSInventory's admission check. A -1 storage slot would
// fail at 49ad4a before either MoreSlots AddItem branch is reached.
// Leave the object untouched here. The existing AddItem stub sets +0x200.
pub unsafe extern "fastcall" fn admission(item: usize, inv: usize) -> i32 {
    let slot = storage_slot(item);
    let lay = layout();
    if slot != -1
        || !lay.melee
        || !RESTORE.load(SeqCst)
        || !is_player_inv(inv)
        || item_hash(item) != Some(DAGGER)
    {
        return slot;
    }
    if r32(item) != MELEE_VTABLE
        || entry_item(inv, lay.melee_slot()).is_some()
        || entry_item(inv, 0)
            .is_some_and(|it| r32(it + ITEM_SLOT_OVERRIDE) == lay.melee_slot() as u32)
    {
        log(&format!(
            "wheel: dagger slot unavailable, class {:#x}",
            r32(item)
        ));
        return slot;
    }
    log("wheel: admitting dagger into melee slot");
    lay.melee_slot() as i32
}

#[cfg(test)]
pub(crate) unsafe fn simulate(inv: usize, index: usize, mut step: impl FnMut()) -> bool {
    let mut req = Request {
        target: choices(inv)[index].clone(),
        start: 0,
        requested: false,
        last_stow: None,
        issued: false,
    };
    assert!(req.advance(inv, 0));
    step();
    req.advance(inv, 16)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn focus_switch_between_ticks_cancels_and_rearms() {
        let mut st = State::default();
        for generation in 1..=100 {
            assert_eq!(st.poll_hold(true, generation - 1, false), Some(true));
            st.pressed = Some(123);
            // Even if both game threads stopped, the monitor can observe the switch.
            assert_eq!(st.poll_hold(true, generation, false), None);
            assert!(st.pressed.is_none());
            assert_eq!(st.poll_hold(true, generation, false), Some(false));
            assert_eq!(st.poll_hold(false, generation, false), Some(false));
        }
    }

    #[test]
    fn focus_loss_with_a_visible_selection_discards_release() {
        let mut st = State::default();
        st.down = true;
        st.menu = Some(Menu {
            pages: Pages::new(1,0,12), page_keys:0, scrolled:None, items:vec![],
            pointer: Pointer { sel:Some(0), ..Pointer::default() },
            start:1, drawn:2,
        });
        assert_eq!(st.poll_hold(false, 0, true), None);
        assert!(st.menu.is_none());
        assert_eq!(st.poll_hold(true, 0, false), Some(true));
    }

    #[test]
    fn every_slot_has_one_page() {
        for count in 1..=26 {
            for limit in 6..=26 {
                let mut pages = Pages::new(count, 0, limit);
                let mut seen = vec![];
                for _ in 0..pages.count {
                    let range = pages.visible();
                    assert!(range.len() <= limit);
                    for index in range {
                        assert_eq!(Pages::new(count, index, limit).current, pages.current);
                        seen.push(index);
                    }
                    pages.turn(1);
                }
                assert_eq!(seen, (0..count).collect::<Vec<_>>());
                assert_eq!(pages.current, 0);
                pages.turn(-1);
                assert_eq!(pages.current, pages.count - 1);
            }
        }
    }
    #[test]
    fn all_sectors_clockwise_from_north() {
        for n in 1..=18 {
            for i in 0..n {
                let a = TAU * i as f32 / n as f32;
                let mut p = Pointer::default();
                p.aim(n, [(a.sin() * 500.) as i32, (-a.cos() * 500.) as i32, 0], 0);
                assert_eq!(p.sel, Some(i));
            }
        }
    }
    #[test]
    fn cancel_center_and_wrap() {
        let mut p = Pointer::default();
        p.aim(8, [0, -10, 0], 0);
        assert_eq!(p.sel, None);
        p.aim(8, [0, 0, 0], 2);
        assert_eq!(p.sel, Some(7));
        p.aim(8, [0, 0, 0], 2);
        assert_eq!(p.sel, Some(7));
        p.aim(8, [0, 0, -120], 0);
        assert_eq!(p.sel, Some(0));
        p.aim(8, [0, 90, 0], 0);
        assert_eq!(p.sel, None);
    }
    extern "C" {
        fn filter_keys(data: *mut u8, len: u32);
        fn filter_events(data: *mut u8, stride: u32, n: u32) -> u32;
    }
    #[test]
    fn number_row_and_toggle_in_directinput() {
        unsafe {
            let mut keys = [128u8; 256];
            filter_keys(keys.as_mut_ptr(), 256);
            for (i, &k) in keys.iter().enumerate() {
                assert_eq!(k, if (2..=6).contains(&i) { 0 } else { 128 });
            }
            let mut events = [
                [1u32, 20],
                [2, 21],
                [3, 22],
                [4, 23],
                [5, 24],
                [6, 25],
                [7, 26],
                [16, 27],
                [34, 28],
            ];
            let data = events.as_mut_ptr().cast();
            wheel_mode(0, 0);
            assert_eq!(filter_events(data, 8, 9), 9);
            wheel_mode(1, 1);
            assert_eq!(filter_events(data, 8, 9), 3);
            assert_eq!(&events[..3], &[[1, 20], [7, 26], [16, 28]]);
            wheel_mode(0, 0);
        }
    }
}

// WSMeleeWeapon inherits WSItem's blueprint bit test. Restore equip eligibility
// only for Sean's own DLC dagger, identified independently of slot overrides.
pub unsafe extern "thiscall" fn can_equip(item: usize) -> u8 {
    let original: unsafe extern "thiscall" fn(usize) -> u8 = core::mem::transmute(0x69c760usize);
    if original(item) != 0 {
        return 1;
    }
    let player = r32(P_PLAYER.load(SeqCst));
    (player != 0
        && RESTORE.load(SeqCst)
        && MELEE.load(SeqCst)
        && r32(item + 0x1f4) == player
        && item_hash(item) == Some(DAGGER)) as u8
}
pub unsafe fn prepare_melee(inv: usize) {
    if !RESTORE.load(SeqCst) || !layout().melee {
        return;
    }
    let s = layout().melee_slot();
    for pos in [s, 0] {
        if let Some(item) = entry_item(inv, pos) {
            if r32(item) == MELEE_VTABLE
                && r32(item + ITEM_SLOT_OVERRIDE) != s as u32
                && item_hash(item) == Some(DAGGER)
            {
                w32(item + ITEM_SLOT_OVERRIDE, s as u32);
            }
        }
    }
}

// Only this caller assumes every held item has a firearm interface.
// Use its native empty-hand branch without changing the real inventory.
pub unsafe extern "thiscall" fn camera_item(inv: usize) -> usize {
    let original: unsafe extern "thiscall" fn(usize) -> usize =
        core::mem::transmute(0x4997f0usize);
    let item = original(inv);
    if item != 0 && r32(item) == MELEE_VTABLE { 0 } else { item }
}

#[cfg(test)]
pub(crate) unsafe fn simulate_swings(inv: usize, slot: usize) {
    let prev=RESTORE.swap(true,SeqCst);
    let mut state=State::default();
    let path=game_file("SABSE/wheel_attack.req");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let check=|s:&str| assert_eq!(std::fs::read_to_string(&path).unwrap(),s);
    let human=inv-HUMAN_INV;
    let mut actor=[0u32;8];
    let mut anim=[0u32;64];
    let ap=actor.as_mut_ptr() as usize;
    let rp=anim.as_mut_ptr() as usize;
    w32(human+0x1238,ap as u32);
    w32(ap+0x18,rp as u32);
    let hand=entry_addr(inv,0).unwrap();
    let bag=entry_addr(inv,slot).unwrap();
    let swap=|| core::ptr::swap_nonoverlapping(hand as *mut u8,bag as *mut u8,8);
    for (i,kind,hash,contact) in [(1,'A',0xc03b7153,210),(2,'B',0x27f832f9,360),(3,'E',0x6c97e7b2,340)] {
        let t=i*3000;
        dagger::tick(&mut state,inv,t,true,if kind=='E'{1}else{2});
        let start=format!("{t}-{kind}-S");
        check(&start);
        w32(human+0x123c,2);
        w32(rp+0x18,hash);
        w32(rp+0x84,0x11220101);
        if i==1 {swap();}
        dagger::tick(&mut state,inv,t+50,true,0);
        assert_eq!(r32(rp+0x84),0x11220000);
        if i==1 {swap();}
        dagger::tick(&mut state,inv,t+49+contact,true,0);
        check(&start);
        dagger::tick(&mut state,inv,t+50+contact,true,0);
        check(&format!("{t}-{kind}-H"));
        w32(human+0x123c,0);
        dagger::tick(&mut state,inv,t+1300,true,0);
        assert!(!path.exists());
    }
    dagger::tick(&mut state,inv,13000,true,2);
    w32(human+0x123c,2);
    w32(rp+0x18,0xdeadbeef);
    dagger::tick(&mut state,inv,13410,true,0);
    assert!(!path.exists(),"unrelated animation");
    dagger::tick(&mut state,inv,13500,false,0);
    RESTORE.store(prev,SeqCst);
}
