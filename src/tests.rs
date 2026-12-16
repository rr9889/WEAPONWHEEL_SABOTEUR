//! Offline tests of the plugin logic against fake engine memory (same layouts as the engine: see docs/RE_NOTES.md).
use super::*;
use std::sync::atomic::AtomicI32;

static LOCK: Mutex<()> = Mutex::new(());
static TAKEOUTS: Mutex<Vec<i32>> = Mutex::new(Vec::new());
static HOLSTERS: AtomicI32 = AtomicI32::new(0);

unsafe extern "thiscall" fn fake_takeout(_inv: usize, slot: i32) {
    TAKEOUTS.lock().unwrap().push(slot);
}
unsafe extern "thiscall" fn fake_storage(item: usize) -> i32 {
    let o = r32(item + ITEM_SLOT_OVERRIDE) as i32;
    if o != -1 { o } else { 2 }
}
unsafe extern "thiscall" fn fake_holster(_h: usize, _a: u32, _b: u32, _c: u32) {
    HOLSTERS.fetch_add(1, SeqCst);
}
static BANKS: Mutex<Vec<String>> = Mutex::new(Vec::new());
unsafe extern "thiscall" fn fake_load_bank(_mgr: usize, name: *const u8, cb: usize, cookie: usize) -> u8 {
    assert_eq!((cb, cookie), (BANK_CB_DEFAULT, 0));
    BANKS.lock().unwrap().push(std::ffi::CStr::from_ptr(name as *const i8).to_string_lossy().into_owned());
    1
}

/// fake world: handle table (max idx + generation bytes), a human with an inventory at +0x1144, items of 0x300 bytes
struct World {
    hmax: Box<u32>,
    gen: Vec<u8>,
    gen_ptr: Box<u32>,
    human: Vec<u8>,
    arr: Vec<u8>,
    items: Vec<Vec<u8>>,
    player: Box<u32>,
    /// fake WSSoundBankManager (+0x10 = banks resident) and sound system (+0x11dc = initialised), behind their global cells
    mgr: Vec<u8>,
    sys: Vec<u8>,
    mgr_cell: Box<u32>,
    sys_cell: Box<u32>,
    bps: Vec<Vec<u8>>,
}

impl World {
    fn new(count: u16) -> Box<World> {
        let mut w = Box::new(World { hmax: Box::new(64), gen: vec![0u8; 65], gen_ptr: Box::new(0), human: vec![0u8; 0x1144 + 0x100],
            arr: vec![0u8; count as usize * 8], items: Vec::new(), player: Box::new(0),
            mgr: vec![0u8; 0x40], sys: vec![0u8; 0x1200], mgr_cell: Box::new(0), sys_cell: Box::new(0), bps: Vec::new() });
        w.mgr[0x10] = 20;
        w.sys[0x11DC] = 1;
        *w.mgr_cell = w.mgr.as_ptr() as usize as u32;
        *w.sys_cell = w.sys.as_ptr() as usize as u32;
        P_BANK_MGR.store(&*w.mgr_cell as *const u32 as usize, SeqCst);
        P_SOUND_SYS.store(&*w.sys_cell as *const u32 as usize, SeqCst);
        F_LOAD_BANK.store(fake_load_bank as *const () as usize, SeqCst);
        BANKS.lock().unwrap_or_else(|e| e.into_inner()).clear();
        BANK_NAME_CACHE.lock().unwrap_or_else(|e| e.into_inner()).clear();
        BANK_OFFSET.store(usize::MAX, SeqCst);
        KEEP_BANKS.store(true, SeqCst);
        L_EXTRA.store(2, SeqCst);
        MELEE.store(true, SeqCst);
        *w.gen_ptr = w.gen.as_ptr() as usize as u32;
        let inv = w.inv();
        unsafe {
            w32(inv + INV_ARRAY, w.arr.as_ptr() as usize as u32);
            core::ptr::write_unaligned((inv + INV_COUNT) as *mut u16, count);
            w32(inv + INV_SOLDIER, w.human.as_ptr() as usize as u32);
            w32(inv + INV_STRIKE, u32::MAX);
            w32(inv + INV_STATE, 0);
        }
        *w.player = w.human.as_ptr() as usize as u32;
        P_PLAYER.store(&*w.player as *const u32 as usize, SeqCst);
        P_HMAX.store(&*w.hmax as *const u32 as usize, SeqCst);
        P_HGEN.store(&*w.gen_ptr as *const u32 as usize, SeqCst);
        F_TAKEOUT.store(fake_takeout as *const () as usize, SeqCst);
        F_HOLSTER.store(fake_holster as *const () as usize, SeqCst);
        F_STORAGE.store(fake_storage as *const () as usize, SeqCst);
        RING.lock().unwrap_or_else(|e| e.into_inner()).clear();
        LAST_DRAWN.store(0, SeqCst);
        TAKEOUTS.lock().unwrap_or_else(|e| e.into_inner()).clear();
        HOLSTERS.store(0, SeqCst);
        *PENDING.lock().unwrap_or_else(|e| e.into_inner()) = None;
        *LOG_PATH.lock().unwrap() = Some(std::env::temp_dir().join("moreslots_test.log").to_string_lossy().into_owned());
        w
    }
    fn inv(&self) -> usize {
        self.human.as_ptr() as usize + HUMAN_INV
    }
    /// put a new valid item at `idx`; returns the item address
    fn put(&mut self, idx: usize, override_slot: i32) -> usize {
        let n = self.items.len() + 1;
        let mut it = vec![0u8; 0x300];
        it[0x200..0x204].copy_from_slice(&override_slot.to_le_bytes());
        let a = it.as_ptr() as usize;
        self.items.push(it);
        self.gen[n] = 0x40 + n as u8;
        let salted = (n as u32) | ((0x40 + n as u32) << 24);
        unsafe {
            w32(self.arr.as_ptr() as usize + idx * 8, salted);
            w32(self.arr.as_ptr() as usize + idx * 8 + 4, a as u32);
        }
        a
    }
}

fn ovr(item: usize) -> i32 {
    unsafe { r32(item + ITEM_SLOT_OVERRIDE) as i32 }
}

#[test]
fn count_adjust_gives_room_until_four_guns_including_the_one_in_hands() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut w = World::new(14);
    w.put(1, -1);
    w.put(2, -1);
    assert_eq!(unsafe { count_adjust(w.inv(), 2) }, 1, "2 guns: room");
    w.put(11, 11);
    assert_eq!(unsafe { count_adjust(w.inv(), 2) }, 1, "3 guns: room");
    w.put(0, -1); // a 4th gun drawn from slot 12 (its bank slot is empty while it is in hands)
    assert_eq!(unsafe { count_adjust(w.inv(), 3) }, 3, "4 guns incl. the drawn one: full, retail exchange");
}

#[test]
fn count_adjust_ignores_melee_and_other_humans() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut w = World::new(14);
    w.put(1, -1);
    w.put(2, -1);
    w.put(11, 11);
    w.put(0, 13); // melee item in hands is not a gun
    assert_eq!(unsafe { count_adjust(w.inv(), 2) }, 1);
    unsafe { w32(&*w.player as *const u32 as usize, 0x1000) };
    assert_eq!(unsafe { count_adjust(w.inv(), 2) }, 2, "AI inventory: untouched");
    drop(w);
    let w10 = World::new(10);
    assert_eq!(unsafe { count_adjust(w10.inv(), 2) }, 2, "unpatched-size inventory: untouched");
}

/// engine stand-in: TakeOut moves entry `slot` into hands
unsafe fn fake_take(w: &World, slot: usize) {
    let a = w.arr.as_ptr() as usize;
    w32(a, r32(a + slot * 8));
    w32(a + 4, r32(a + slot * 8 + 4));
    w32(a + slot * 8, 0);
    w32(a + slot * 8 + 4, 0);
}
/// engine stand-in: holster hands to slot 1/2 (first free) else a free bank slot
unsafe fn fake_stow(w: &World) {
    let a = w.arr.as_ptr() as usize;
    let to = [1usize, 2, 11, 12].into_iter().find(|&s| r32(a + s * 8 + 4) == 0).unwrap();
    w32(a + to * 8, r32(a));
    w32(a + to * 8 + 4, r32(a + 4));
    w32(a, 0);
    w32(a + 4, 0);
}

#[test]
fn next_gun_visits_all_four_guns_in_turn() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut w = World::new(14);
    let guns = [w.put(1, -1), w.put(2, -1), w.put(11, 11), w.put(12, 12)];
    let mut seen = Vec::new();
    for _ in 0..8 {
        let s = unsafe { next_gun_slot(w.inv()) }.unwrap();
        unsafe { draw_slot(w.inv(), s) };
        let took = *TAKEOUTS.lock().unwrap().last().unwrap();
        assert!(took == 1 || took == 2, "always drawn from slot 1/2, got {}", took);
        unsafe { fake_take(&w, took as usize) };
        let h = unsafe { entry_item(w.inv(), 0) }.unwrap();
        seen.push(guns.iter().position(|g| *g == h).unwrap());
        unsafe { fake_stow(&w) };
        assert_eq!(unsafe { guns_carried(w.inv()) }.len(), 4);
    }
    assert_eq!(seen, vec![0, 1, 2, 3, 0, 1, 2, 3]);
}

#[test]
fn draw_from_extra_slot_swaps_into_its_pair_and_sets_overrides() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut w = World::new(14);
    let a1 = w.put(1, -1);
    let b1 = w.put(11, 11);
    unsafe { w32(w.inv() + 0x60, 11) };
    unsafe { draw_slot(w.inv(), 11) };
    assert_eq!(*TAKEOUTS.lock().unwrap(), vec![1]);
    assert_eq!(unsafe { entry_item(w.inv(), 1) }, Some(b1));
    assert_eq!(unsafe { entry_item(w.inv(), 11) }, Some(a1));
    assert_eq!(ovr(b1), -1);
    assert_eq!(ovr(a1), 11);
    assert_eq!(unsafe { r32(w.inv() + 0x60) }, 1);
}

#[test]
fn draw_from_extra_slot_into_empty_pair() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut w = World::new(14);
    let g = w.put(12, 12);
    unsafe { draw_slot(w.inv(), 12) };
    assert_eq!(*TAKEOUTS.lock().unwrap(), vec![2]);
    assert_eq!(unsafe { entry_item(w.inv(), 12) }, None);
    assert_eq!(ovr(g), -1);
}

#[test]
fn tick_next_gun_unarmed_draws_immediately() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut w = World::new(14);
    w.put(1, -1);
    w.put(11, 11);
    unsafe { tick(w.inv(), true, false) };
    assert_eq!(*TAKEOUTS.lock().unwrap(), vec![1]);
    assert_eq!(HOLSTERS.load(SeqCst), 0);
}

#[test]
fn tick_next_gun_armed_holsters_then_draws_the_next() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut w = World::new(14);
    let held = w.put(0, -1); // drawn from slot 1
    unsafe { w32(w.inv() + 0x10, 1) };
    w.put(2, -1);
    unsafe { tick(w.inv(), true, false) };
    assert_eq!(HOLSTERS.load(SeqCst), 1);
    assert!(TAKEOUTS.lock().unwrap().is_empty());
    // engine finishes the stow: hands -> slot 1
    let a = w.arr.as_ptr() as usize;
    unsafe {
        w32(a + 8, r32(a));
        w32(a + 12, held as u32);
        w32(a, 0);
        w32(a + 4, 0);
    }
    unsafe { tick(w.inv(), false, false) };
    assert_eq!(*TAKEOUTS.lock().unwrap(), vec![2]);
}

#[test]
fn tick_next_gun_with_one_gun_does_nothing() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut w = World::new(14);
    w.put(0, -1);
    unsafe { tick(w.inv(), true, false) };
    assert_eq!(HOLSTERS.load(SeqCst), 0);
    assert!(PENDING.lock().unwrap().is_none());
}

#[test]
fn tick_pending_times_out_while_busy() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut w = World::new(14);
    w.put(0, -1);
    *PENDING.lock().unwrap() = Some((Want::Next, Instant::now() - Duration::from_secs(10)));
    unsafe { tick(w.inv(), false, false) };
    assert!(PENDING.lock().unwrap().is_none());
    assert!(TAKEOUTS.lock().unwrap().is_empty());
}

#[test]
fn tick_busy_inventory_state_defers() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut w = World::new(14);
    w.put(1, -1);
    w.put(2, -1);
    unsafe { w32(w.inv() + INV_STATE, 0x1234) };
    unsafe { tick(w.inv(), true, false) };
    assert!(PENDING.lock().unwrap().is_some());
}

#[test]
fn tick_melee_draw_and_put_away() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut w = World::new(14);
    MELEE.store(true, SeqCst);
    unsafe { tick(w.inv(), false, true) };
    assert!(TAKEOUTS.lock().unwrap().is_empty(), "empty melee slot: nothing");
    let knife = w.put(13, 13);
    unsafe { tick(w.inv(), false, true) };
    assert_eq!(*TAKEOUTS.lock().unwrap(), vec![13]);
    // knife now in hands: the key puts it away
    unsafe {
        let a = w.arr.as_ptr() as usize;
        w32(a, r32(a + 13 * 8));
        w32(a + 4, knife as u32);
        w32(a + 13 * 8, 0);
        w32(a + 13 * 8 + 4, 0);
    }
    unsafe { tick(w.inv(), false, true) };
    assert_eq!(HOLSTERS.load(SeqCst), 1);
    assert!(PENDING.lock().unwrap().is_none());
}

#[test]
fn tick_melee_while_gun_drawn_holsters_then_draws_melee() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut w = World::new(14);
    MELEE.store(true, SeqCst);
    w.put(0, -1);
    w.put(13, 13);
    unsafe { tick(w.inv(), false, true) };
    assert_eq!(HOLSTERS.load(SeqCst), 1);
    unsafe { w32(w.arr.as_ptr() as usize + 4, 0) };
    unsafe { tick(w.inv(), false, false) };
    assert_eq!(*TAKEOUTS.lock().unwrap(), vec![13]);
}

#[test]
fn player_check() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let w = World::new(14);
    assert!(unsafe { is_player_inv(w.inv()) });
    unsafe { w32(&*w.player as *const u32 as usize, 0x1000) };
    assert!(!unsafe { is_player_inv(w.inv()) });
}

#[test]
fn byte_patches_match_gate() {
    for lay in [Layout::DEFAULT, Layout::new(0, false), Layout::new(6, true)] {
    for (a, o, p, _) in lay.byte_patches() {
        assert_eq!(o.len(), p.len() * 2);
        assert!(GATE.iter().any(|(g, h)| *g <= a && a + o.len() / 2 <= g + h.len() / 2 && h[(a - g) * 2..].starts_with(o)),
            "patch {:#x} not covered by the gate", a);
    }
    }
    // the default layout reproduces the 0.1-0.7 patches byte for byte
    let want = ["6a0e", "83fd0e", "83fa0d", "83fe0e", "83ff0e"];
    for ((_, _, p, _), w) in Layout::DEFAULT.byte_patches().into_iter().zip(want) {
        assert_eq!(p, hex(w));
    }
}

#[test]
fn stub_layout() {
    for melee in [false, true] {
        let s = build_stub(0x10_0000, SITE_B, SITE_B_BANK, Layout::new(2, melee), PLAYER_GLOBAL);
        assert_eq!(s[0], 0xE8);
        let call = 0x10_0000 + 5 + i32::from_le_bytes([s[1], s[2], s[3], s[4]]) as isize as usize;
        assert_eq!(call, GET_STORAGE_SLOT);
        let n = s.len();
        let back = 0x10_0000 + n - 5 + i32::from_le_bytes([s[n - 9], s[n - 8], s[n - 7], s[n - 6]]) as isize as usize;
        assert_eq!(back, SITE_B + 7);
        let bank = 0x10_0000 + n + i32::from_le_bytes([s[n - 4], s[n - 3], s[n - 2], s[n - 1]]) as isize as usize;
        assert_eq!(bank, SITE_B_BANK);
    }
    assert_eq!(site_jump(SITE_A, SITE_A + 0x100)[..5], [0xE9, 0xFB, 0, 0, 0]);
}

/// give an item a blueprint whose name hash is `h` (item+0x178 -> bp, bp+0x1c = hash)
fn name_item(w: &mut World, item: usize, h: u32) {
    let mut bp = vec![0u8; 0x40];
    bp[0x1C..0x20].copy_from_slice(&h.to_le_bytes());
    unsafe { w32(item + ITEM_BP, bp.as_ptr() as usize as u32) };
    w.items.push(bp);
}

#[test]
fn readout_lists_every_gun_and_marks_the_one_in_hands() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut w = World::new(14);
    let luger = w.put(1, -1);
    name_item(&mut w, luger, 0xfd9a6de0); // WP_PS_Luger
    let held = w.put(0, -1);
    name_item(&mut w, held, 0x42a3b823); // BirdHuntWeapon
    let bank = w.put(11, 11);
    name_item(&mut w, bank, 0x12345678); // unknown hash -> hex
    let t = unsafe { readout(w.inv()) };
    assert_eq!(t, "Guns 3/4: BirdHuntWeapon (hand), Luger, 12345678   Melee: -   [5 = next gun]");
}

#[test]
fn changed_writes_the_message_file_once_per_change() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut w = World::new(14);
    let f = std::env::temp_dir().join("moreslots_msg_test.txt");
    let _ = std::fs::remove_file(&f);
    *MSG_PATH.lock().unwrap() = Some(f.to_string_lossy().into_owned());
    *LAST_SET.lock().unwrap() = None;
    HUD.store(true, SeqCst);
    let p = w.put(1, -1);
    name_item(&mut w, p, 0xfd9a6de0);
    unsafe { changed(w.inv()) };
    assert_eq!(std::fs::read_to_string(&f).unwrap(), "5|Guns 1/4: Luger   Melee: -   [5 = next gun]\n");
    std::fs::remove_file(&f).unwrap();
    unsafe { changed(w.inv()) };
    assert!(!f.exists(), "no change -> no write");
    // draw: the item moves 1 -> 0, the carried set is the same -> no message
    unsafe {
        let a = w.arr.as_ptr() as usize;
        w32(a, r32(a + 8)); w32(a + 4, r32(a + 12)); w32(a + 8, 0); w32(a + 12, 0);
        changed(w.inv());
    }
    assert!(!f.exists());
    let q = w.put(12, 12);
    name_item(&mut w, q, 0xfd9a6de0);
    unsafe { changed(w.inv()) };
    assert!(f.exists(), "new item -> message");
    *MSG_PATH.lock().unwrap() = None;
}

#[test]
fn card_appears_swaps_and_fades_on_time() {
    use crate::hud::card::*;
    let mut c = Card::default();
    assert_eq!(c.state(1000), (0.0, 1.0), "never pressed: hidden");
    c.press(10_000, Some("shr_weapon_mp40_AB"));
    assert_eq!(c.state(10_000).0, 0.0, "fade-in starts at 0");
    assert!(c.state(10_075).0 > 0.3 && c.state(10_075).0 < 0.7);
    assert_eq!(c.state(10_150), (1.0, 1.0), "fully in after 150 ms, no swap on first show");
    c.press(10_500, Some("shr_weapon_mp44_AB"));
    assert_eq!((c.prev, c.cur), (Some("shr_weapon_mp40_AB"), Some("shr_weapon_mp44_AB")));
    assert!(c.state(10_590).1 > 0.3 && c.state(10_590).1 < 0.7, "mid swap at 90 ms");
    assert_eq!(c.state(10_680).1, 1.0, "swap done after 180 ms");
    assert_eq!(c.state(12_500).0, 1.0, "held for 2 s after the last press");
    assert!(c.state(12_650).0 > 0.3 && c.state(12_650).0 < 0.7, "fading out");
    assert!(!c.visible_at(12_800), "gone 300 ms later");
    c.press(20_000, Some("shr_weapon_luger_AB"));
    assert_eq!(c.prev, None, "a fresh show does not slide from the old gun");
}

#[test]
fn card_layout_stays_in_the_top_right_and_keeps_icon_aspect() {
    use crate::hud::card::*;
    let sizes = |n: &str| match n {
        PAPER => Some((512.0, 256.0)),
        INK => Some((256.0, 64.0)),
        "shr_weapon_gewher_AB" => Some((128.0, 32.0)),
        "shr_weapon_waltherppk_AB" => Some((96.0, 96.0)),
        _ => None,
    };
    let mut c = Card::default();
    c.press(0, Some("shr_weapon_gewher_AB"));
    for (w, h) in [(1280.0, 720.0), (1920.0, 1080.0), (2560.0, 1600.0)] {
        let q = layout(&c, 1000, w, h, 0.98, 0.04, 0.12, &sizes);
        assert_eq!(q.iter().map(|x| x.0).collect::<Vec<_>>(), vec![PAPER, INK, "shr_weapon_gewher_AB"]);
        let paper = q[0].1;
        assert!(paper.x > w / 2.0 && paper.y < h / 4.0 && paper.x + paper.w <= w, "top-right at {}x{}", w, h);
        assert!((paper.w - 2.0 * paper.h).abs() < 1.5, "paper keeps 2:1");
        let ic = q[2].1;
        assert!((ic.w / ic.h - 4.0).abs() < 0.2, "icon keeps 4:1");
        assert!(ic.x >= paper.x && ic.x + ic.w <= paper.x + paper.w && ic.y >= paper.y && ic.y + ic.h <= paper.y + paper.h);
    }
    c.press(1000, Some("shr_weapon_waltherppk_AB"));
    let mid = layout(&c, 1090, 1920.0, 1080.0, 0.98, 0.04, 0.12, &sizes);
    assert_eq!(mid.len(), 4, "during the swap both icons are drawn");
    assert!(layout(&c, 1000 + 2000 + 300 + 1, 1920.0, 1080.0, 0.98, 0.04, 0.12, &sizes).is_empty());
}

#[test]
fn every_carryable_gun_template_has_a_hud_icon() {
    use crate::hud::card::icon_for;
    for (h, name) in crate::names::NAMES.iter() {
        let gun = ["MP40", "MP44", "Sten", "Thompson", "Luger", "Mauser", "WaltherPPK", "DierkerGun", "MAS Revolver", "Gewehr", "Hunting", "Karbine",
                   "LeeEnfield", "Panzer", "12Gauge", "FlameThrower", "Flamethrower", "TerrorSquad", "BirdHunt"].iter().any(|k| name.starts_with(k));
        if gun && !name.contains("CIN") {
            let icon = icon_for(*h);
            assert!(icon.is_some(), "{} ({:#010x}) has no icon", name, h);
            assert!(crate::hud::ICONS.contains(&icon.unwrap()), "{} maps to an icon that is not extracted", name);
        }
    }
}

#[test]
fn dds_parser_reads_dxt5_and_rejects_junk() {
    use crate::hud::parse_dds;
    let mut b = vec![0u8; 128 + 16 * 2];
    b[..4].copy_from_slice(b"DDS ");
    b[12..16].copy_from_slice(&4u32.to_le_bytes());
    b[16..20].copy_from_slice(&8u32.to_le_bytes());
    b[84..88].copy_from_slice(b"DXT5");
    let a = parse_dds(&b).unwrap();
    assert_eq!((a.w, a.h, a.blocks.len()), (8, 4, 32));
    assert!(parse_dds(&b[..100]).is_none());
    b[84..88].copy_from_slice(b"ARGB");
    assert!(parse_dds(&b).is_none());
}

#[test]
fn holster_with_a_free_slot_keeps_the_gun() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut w = World::new(14);
    w.put(0, -1); // Gewehr in hands
    w.put(1, -1);
    w.put(2, -1);
    w.put(11, 11);
    assert_eq!(unsafe { stow_count_adjust(w.inv(), 3) }, 2, "slot 12 free: holster, do not drop");
    w.put(12, 12);
    assert_eq!(unsafe { stow_count_adjust(w.inv(), 3) }, 3, "all four slots full: retail behaviour");
    assert_eq!(unsafe { stow_count_adjust(w.inv(), 2) }, 2);
}

#[test]
fn hud_shift_stub_matches_the_emulated_bytes() {
    // same bytes the unicorn check ran (tools/emu_hud.py): fld [esp+0xc]; fadd [esp+0x1c]; fadd [data]; ret; pad; float shift
    let s = crate::build_hud_shift_stub(0x10000, 8, 0x18, -518.0);
    let mut want = vec![0xD9, 0x44, 0x24, 0x0C, 0xDC, 0x44, 0x24, 0x1C, 0xD8, 0x05, 0x10, 0x00, 0x01, 0x00, 0xC3, 0xCC];
    want.extend_from_slice(&(-518.0f32).to_le_bytes());
    assert_eq!(s, want);
    let x = crate::build_hud_shift_stub(0x10000, 0xC, 0x28, 0.0);
    assert_eq!(&x[..8], &[0xD9, 0x44, 0x24, 0x10, 0xDC, 0x44, 0x24, 0x2C]);
}

// ---- 0.8: modular layout -------------------------------------------------------------------------------------------------------
#[test]
fn layout_math() {
    let d = Layout::DEFAULT;
    assert_eq!((d.total(), d.gun_slots(), d.melee_slot(), d.max_guns()), (14, vec![1, 2, 11, 12], 13, 4));
    let big = Layout::new(4, true);
    assert_eq!((big.total(), big.gun_slots(), big.melee_slot(), big.max_guns()), (16, vec![1, 2, 11, 12, 13, 14], 15, 6));
    assert!(big.is_gun_slot(14) && !big.is_gun_slot(15) && !big.is_gun_slot(10) && !big.is_gun_slot(3));
    let none = Layout::new(0, false);
    assert_eq!((none.total(), none.gun_slots(), none.max_guns()), (11, vec![1, 2], 2));
    assert_eq!(Layout::new(99, true).extra, MAX_EXTRA, "clamped");
    assert_eq!((pair_slot(11), pair_slot(12), pair_slot(13), pair_slot(16)), (1, 2, 1, 2));
}

#[test]
fn add_item_stub_routes_the_whole_extra_range() {
    // lea edx,[eax-11]; cmp edx,<last-11>; jbe BANK  after `call GetStorageSlot; mov ebp,eax`
    for (lay, last) in [(Layout::DEFAULT, 2u8), (Layout::new(4, true), 4), (Layout::new(4, false), 3), (Layout::new(0, true), 0)] {
        let s = build_stub(0x10_0000, SITE_B, SITE_B_BANK, lay, PLAYER_GLOBAL);
        assert_eq!(&s[7..13], &[0x8D, 0x50, 0xF5, 0x83, 0xFA, last], "{:?}", lay);
    }
    // nothing above 10 to route: no range check at all
    let s = build_stub(0x10_0000, SITE_B, SITE_B_BANK, Layout::new(0, false), PLAYER_GLOBAL);
    assert_eq!(s[7], 0xE9, "straight back to the retail path");
}

#[test]
fn drop_and_stow_stubs_check_every_extra_slot() {
    for extra in 0..=MAX_EXTRA {
        let lay = Layout::new(extra, true);
        for code in [build_drop_stub(0x10_0000, PLAYER_GLOBAL, lay), build_stow_stub(0x10_0000, PLAYER_GLOBAL, lay)] {
            for s in 11..11 + MAX_EXTRA {
                let mut pat = vec![0x83, 0xB8];
                pat.extend_from_slice(&((s * 8 + 4) as u32).to_le_bytes());
                pat.push(0);
                let found = code.windows(pat.len()).any(|w| w == pat.as_slice());
                assert_eq!(found, s < 11 + extra, "extra {} slot {}", extra, s);
            }
            // size check uses the layout total
            assert!(code.windows(5).any(|w| w[0] == 0x66 && w[1] == 0x83 && w[3] == 0x08 && w[4] == lay.total() as u8));
        }
    }
}

#[test]
fn six_guns_with_four_extra_slots() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut w = World::new(16);
    L_EXTRA.store(4, SeqCst);
    w.put(1, -1);
    w.put(2, -1);
    w.put(11, 11);
    w.put(12, 12);
    w.put(13, 13);
    assert_eq!(unsafe { count_adjust(w.inv(), 2) }, 1, "5 of 6: room");
    w.put(14, 14);
    assert_eq!(unsafe { count_adjust(w.inv(), 2) }, 2, "6 of 6: full");
    assert!(unsafe { readout(w.inv()) }.starts_with("Guns 6/6"));
    // a gun in slot 13 is drawn through slot 1
    unsafe { draw_slot(w.inv(), 13) };
    assert_eq!(*TAKEOUTS.lock().unwrap(), vec![1]);
    L_EXTRA.store(2, SeqCst);
}

#[test]
fn melee_off_frees_the_slot_for_magic_items() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let w = World::new(13);
    MELEE.store(false, SeqCst);
    assert_eq!(layout().total(), 13);
    unsafe { tick(w.inv(), false, true) };
    assert!(TAKEOUTS.lock().unwrap().is_empty(), "melee key ignored");
    MELEE.store(true, SeqCst);
}

// ---- 0.8: bank keeper ------------------------------------------------------------------------------------------------------------
/// give an item a blueprint that holds `bank` as a C string at `off` (and a name hash at +0x1c)
fn bank_item(w: &mut World, item: usize, off: usize, bank: &str) {
    let mut bp = vec![0u8; 0x1400];
    bp[0x1c..0x20].copy_from_slice(&0x1234u32.to_le_bytes());
    bp[off - 4..off].copy_from_slice(&0x40u32.to_le_bytes()); // fixed-string capacity, as the engine stores it
    bp[off..off + bank.len()].copy_from_slice(bank.as_bytes());
    unsafe { w32(item + ITEM_BP, bp.as_ptr() as usize as u32) };
    w.bps.push(bp);
}

#[test]
fn bank_string_parser() {
    let mut b = vec![0u8; 64];
    b[8..22].copy_from_slice(b"wp_mg_MP44.bnk");
    assert_eq!(bank_string_at(&b, 8).as_deref(), Some("wp_mg_MP44.bnk"));
    assert_eq!(bank_string_at(&b, 9), None);
    b[8..22].copy_from_slice(b"wp_mg_MP44.txt");
    assert_eq!(bank_string_at(&b, 8), None, "must end in .bnk");
    assert_eq!(bank_string_at(b"wp_x", 0), None, "no terminator");
}

#[test]
fn every_carried_gun_requests_its_bank_once_per_change() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut w = World::new(14);
    let a = w.put(1, -1);
    let b = w.put(11, 11);
    let c = w.put(12, 12);
    bank_item(&mut w, a, 0x448, "wp_mg_MP44.bnk");
    bank_item(&mut w, b, 0x448, "wp_ps_Luger.bnk");
    bank_item(&mut w, c, 0x448, "wp_mg_MP44.bnk"); // same bank: requested once
    *LAST_SET.lock().unwrap() = None;
    unsafe { changed(w.inv()) };
    assert_eq!(*BANKS.lock().unwrap(), vec!["wp_mg_MP44.bnk".to_string(), "wp_ps_Luger.bnk".to_string()]);
    assert_eq!(BANK_OFFSET.load(SeqCst), BANK_BACK + 0x448);
    unsafe { changed(w.inv()) };
    assert_eq!(BANKS.lock().unwrap().len(), 2, "no change, no new request");
    // drawing a gun from an extra slot requests its bank again (the engine may have dropped it since)
    unsafe { draw_slot(w.inv(), 11) };
    assert_eq!(BANKS.lock().unwrap().last().map(|s| s.as_str()), Some("wp_ps_Luger.bnk"));
}

#[test]
fn bank_keeper_backs_off() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut w = World::new(14);
    let a = w.put(11, 11);
    bank_item(&mut w, a, 0x200, "wp_rf_Karbine.bnk");
    w.mgr[0x10] = 59; // 59 + 6 headroom > 64
    unsafe { keep_bank(a, "test") };
    assert!(BANKS.lock().unwrap().is_empty(), "no request near the 64-bank cap");
    w.mgr[0x10] = 20;
    w.sys[0x11DC] = 0;
    unsafe { keep_bank(a, "test") };
    assert!(BANKS.lock().unwrap().is_empty(), "no request before sound is up");
    w.sys[0x11DC] = 1;
    KEEP_BANKS.store(false, SeqCst);
    unsafe { keep_bank(a, "test") };
    assert!(BANKS.lock().unwrap().is_empty(), "KeepGunBanks=0");
    KEEP_BANKS.store(true, SeqCst);
    unsafe { keep_bank(a, "test") };
    assert_eq!(BANKS.lock().unwrap().len(), 1);
}

#[test]
fn bank_string_before_the_blueprint_pointer_is_found_as_a_fallback() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut w = World::new(14);
    let a = w.put(11, 11);
    // the item points 0x494 bytes into the object; the string sits at object+0x3e8 (i.e. bp - 0xac), as in WSWeaponBlueprint::SetProperty
    let mut obj = vec![0u8; 0x2000];
    obj[0x3e8..0x3e8 + 17].copy_from_slice(b"wp_rf_Karbine.bnk");
    let bp = obj.as_ptr() as usize + 0x494;
    unsafe { w32(a + ITEM_BP, bp as u32) };
    w.bps.push(obj);
    assert_eq!(gun_bank_name(a).as_deref(), Some("wp_rf_Karbine.bnk"));
    assert_eq!(BANK_OFFSET.load(SeqCst), BANK_BACK - 0xac);
}


#[test]
fn wheel_holsters_then_targets_exact_eighth_gun(){
    let _g=LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut w=World::new(18);
    L_EXTRA.store(6,SeqCst);
    w.put(0,-1);
    w.put(2,-1);
    for i in 11..17{ w.put(i,i as i32); }
    let target=unsafe{entry_item(w.inv(),16)};
    unsafe{
        assert!(wheel::simulate(w.inv(),7,||fake_stow(&w)));
        assert_eq!(HOLSTERS.load(SeqCst),1);
        assert_eq!(TAKEOUTS.lock().unwrap().as_slice(),&[2]);
        assert_eq!(entry_item(w.inv(),2),target);
    }
}
#[test]
fn wheel_declines_replacement_after_holster(){
    let _g=LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut w=World::new(14);
    w.put(0,-1);w.put(11,11);
    unsafe{
        assert!(!wheel::simulate(w.inv(),1,||{fake_stow(&w);w.put(11,11);}));
        assert!(TAKEOUTS.lock().unwrap().is_empty());
    }
}
#[test]
fn wheel_draws_real_melee_without_changing_last_gun(){
    let _g=LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut w=World::new(14);
    let dagger=w.put(13,13);
    name_item(&mut w,dagger,0x162c25f6);
    unsafe{
        w32(w.inv()+0x10,2);
        assert!(!wheel::simulate(w.inv(),0,||fake_take(&w,13)));
        assert_eq!(entry_item(w.inv(),0),Some(dagger));
        assert_eq!(r32(w.inv()+0x10),2);
        assert_eq!(TAKEOUTS.lock().unwrap().as_slice(),&[13]);
    }
}

#[test]
fn sixteen_guns_and_dagger_keep_every_item_after_direct_draws(){
    let _g=LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut w=World::new(26);
    L_EXTRA.store(14,SeqCst);
    let slots=layout().gun_slots();
    let guns:Vec<_>=slots.into_iter().map(|s| w.put(s,if s>2{s as i32}else{-1})).collect();
    let dagger=w.put(25,25);
    for i in (0..16).rev(){
        unsafe{
            assert!(!wheel::simulate(w.inv(),i,||{
                let slot=*TAKEOUTS.lock().unwrap().last().unwrap();
                fake_take(&w,slot as usize);
            }));
            assert_eq!(entry_item(w.inv(),0),Some(guns[i]));
            fake_stow(&w);
            assert_eq!(entry_item(w.inv(),25),Some(dagger));
            assert_eq!(ring_order(w.inv()),guns);
        }
    }
}


#[test]
fn dagger_animation_owns_contact_and_redraw_only_for_the_same_hand() {
    let _g=LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut w=World::new(26);
    L_EXTRA.store(14,SeqCst);
    let dagger=w.put(0,25);
    name_item(&mut w,dagger,0x162c25f6);
    unsafe{
        w32(dagger,MELEE_VTABLE);
        w32(w.inv()+0x10,2);
        wheel::simulate_swings(w.inv(),25);
        assert_eq!(entry_item(w.inv(),0),Some(dagger));
        assert_eq!(r32(w.inv()+0x10),2);
        assert_eq!(TAKEOUTS.lock().unwrap().as_slice(),&[25]);
    }
}

#[test]
fn dagger_owns_only_the_two_mouse_buttons_and_attack_keys_while_drawn() {
    let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    extern "C" {
        fn dagger_input(enabled: i32) -> i32;
        fn on_state(dev: Handle, size: u32, data: Handle);
        fn on_events(dev: Handle, stride: u32, data: Handle, count: *mut u32, flags: u32);
    }
    unsafe extern "system" fn caps(d: Handle, out: *mut u32) -> i32 {
        *out.add(2) = *(d as *const u32).add(1);
        0
    }
    let table = [0usize, 0, 0, caps as *const () as usize];
    let mut device = [table.as_ptr() as usize, 0x12];
    let dev = device.as_mut_ptr() as Handle;
    unsafe {
        dagger_input(0);
        dagger_input(1);
        let mut mouse = [0u8; 20];
        mouse[12..15].fill(128);
        on_state(dev, 20, mouse.as_mut_ptr().cast());
        assert_eq!(&mouse[12..15], &[0, 0, 128]);
        assert_eq!(dagger_input(1), 4);
        let mut events = [13u32, 128, 14, 128, 12, 0];
        let mut n = 3;
        on_events(dev, 8, events.as_mut_ptr().cast(), &mut n, 0);
        assert_eq!(n, 1);
        assert_eq!(events[0], 14);
        assert_eq!(dagger_input(1), 0);
        device[1] = 0x13;
        let mut kb = [0u8; 256];
        for i in [18, 33, 34] { kb[i] = 128; }
        on_state(device.as_mut_ptr() as Handle, 256, kb.as_mut_ptr().cast());
        assert_eq!((kb[18], kb[33]), (0, 0));
        assert_eq!(dagger_input(1), 3);
        dagger_input(0);
        kb[18] = 128;
        on_state(device.as_mut_ptr() as Handle, 256, kb.as_mut_ptr().cast());
        assert_eq!(kb[18], 128);
    }
}
