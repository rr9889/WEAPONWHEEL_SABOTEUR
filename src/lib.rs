//! MoreSlots.asi v0.8 - extra firearm slots (ExtraGunSlots, default 2) and a melee slot for Sean (The Saboteur, GOG PC).
//!
//! Retail model (docs/RE_NOTES.md, clean exe 628cdbb6, live exe 7c722494 - every byte below is identical in both):
//!   WSInventory (human+0x1144) holds a PblArray at +4 of 8-byte entries {salted id, item*}, sized 10 by the ctor 0x16117f0.
//!   index 0 = in hands, 1/2 = the two interchangeable guns, 3 = float (grenades), 4..9 = explosives bag, >=10 = a dynamic list of
//!   "Magic" items (papers, keys) appended at the end and removed with RemoveAt.
//!
//! What this plugin changes (all in memory, after an identity gate; nothing on disk):
//!   * the array is created with 14 entries: 10 stays unused, 11/12 = second loadout ("bank"), 13 = melee, Magic items from 14 on;
//!   * take-out finish 0x49c820 clears (instead of RemoveAt) indices < 14, the save clamp keeps indices <= 13, DropAll's fixed-slot loop
//!     and the "has items" loop 0x499e20 cover 0..13;
//!   * AddItem 0x49d8c0: items whose storage slot (item+0x200 override) is 11..13 are stored at that index (needed so a save that holds
//!     bank guns loads them back); a player's WSMeleeWeapon pickup (storage slot -1) goes to 13 when Melee=1;
//!   * WSInventory::Update (vtable 0xf8df2c[0]) is wrapped: for the player only, the hotkeys (v0.3: NextGunKey cycles all guns) and MeleeKey
//!     draws / puts away the melee item. Both use the engine's own holster (0x4f29b0) and TakeOutItem (0x4a7cd0).
//! v0.2 (after the first in-game run: "I still exchange weapons", "I ought to see more UI weapon slots"):
//!   * gun count 0x498f80 (the "both gun slots full -> exchange" input of AddItem, CanPickup and the pickup prompt) reports 1 instead of
//!     >= 2 for the player while a bank slot (11/12) is free: the engine then holsters/keeps the old gun instead of dropping it;
//!   * stow 0x49bbcf: a gun that finds slots 1/2 full goes to a free bank slot (retail: it was simply removed from the hands);
//!   * AddItem non-equip drop 0x49dd28 of slot 1/2: goes to a free bank slot instead;
//! v0.3 (after run 2: 4 guns WERE carried, but the extra pair was hidden behind a swap key and the readout hid the gun in hands):
//!   * key 5 = next gun: cycles through every carried gun (slots 1, 2, 11, 12), holstering first when armed;
//!   * the gun-count stub asks Rust (`count_adjust`): room exists only while the guns carried INCLUDING the one in hands are < 4,
//!     so a drawn bank gun can never leave its slot to a 5th gun;
//!   * readout "Guns 3/4: MP40 (hand), Luger, Karbine   Melee: -   [5 = next gun]" on every pickup/drop/cycle; lost guns are logged.
//!   * a text readout of all slots through sab_asi's proven sab_msg.txt channel (game's own HUD prompt widget) when they change.
#![allow(clippy::missing_safety_doc)]

use std::ffi::c_void;
use std::io::Write;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, AtomicU64, AtomicUsize, Ordering::SeqCst};
use std::sync::Mutex;
use std::time::{Duration, Instant};

type Handle = *mut c_void;

#[link(name = "kernel32")]
extern "system" {
    fn GetCurrentProcess() -> Handle;
    fn GetCurrentProcessId() -> u32;
    fn ReadProcessMemory(h: Handle, base: *const c_void, buf: *mut c_void, n: usize, got: *mut usize) -> i32;
    fn VirtualProtect(addr: *mut c_void, size: usize, new: u32, old: *mut u32) -> i32;
    fn VirtualAlloc(addr: *mut c_void, size: usize, kind: u32, prot: u32) -> *mut c_void;
    fn FlushInstructionCache(h: Handle, base: *const c_void, n: usize) -> i32;
    fn GetModuleFileNameA(m: Handle, buf: *mut u8, n: u32) -> u32;
    fn GetPrivateProfileIntA(sec: *const u8, key: *const u8, def: i32, file: *const u8) -> i32;
    fn GetLocalTime(st: *mut [u16; 8]);
}
#[link(name = "user32")]
extern "system" {
    fn GetAsyncKeyState(vk: i32) -> i16;
    fn GetForegroundWindow() -> Handle;
    fn IsIconic(w: Handle) -> i32;
    fn GetWindowThreadProcessId(w: Handle, pid: *mut u32) -> u32;
}

pub const VERSION: &str = "0.9.6-wheel";

mod chain;
pub mod asm;
pub mod names;
pub mod hud;
pub mod wheel;
use asm::{Asm, JB, JE, JL, JNE, T};

// ---- engine facts (tools/verify_sites.py re-derives every window from the exe file) --------------------------------------------
pub const GET_STORAGE_SLOT: usize = 0x0069_C7C0; // thiscall ecx=item -> item+0x200 != -1 ? that : blueprint+0x3c
pub const SITE_A: usize = 0x0049_DB45; // AddItem equip path:     call GetStorageSlot; mov ebp,eax; (cmp ebp,2 @+7)
pub const SITE_A_BANK: usize = 0x0049_DCCB; // -> non-equip path (re-reads the slot at SITE_B)
pub const SITE_B: usize = 0x0049_DCD2; // AddItem non-equip path: call GetStorageSlot; mov ebp,eax; (cmp ebp,2 @+7)
pub const SITE_B_BANK: usize = 0x0049_DD23; // push 0; push ebp; call drop(ebp); store item at [array+ebp*8]
pub const UPDATE_VT: usize = 0x00F8_DF2C; // WSInventory vtable entry 0
pub const UPDATE_FN: usize = 0x0049_DF10; // WSInventory::Update (thiscall, 1 arg, ret 4)
pub const TAKEOUT_FN: usize = 0x004A_7CD0; // WSInventory::TakeOutItem (thiscall ecx=inv, slot; ret 4)
pub const HOLSTER_FN: usize = 0x004F_29B0; // human holster (thiscall ecx=human, a,b,c; ret 0xc) - Inventory.HolsterWeapons passes 0,0,0
pub const PLAYER_GLOBAL: usize = 0x0124_0328;
pub const HANDLE_MAX: usize = 0x0132_1E98; // salted id validation: idx <= [HANDLE_MAX] && gen == byte[[HANDLE_GEN]+idx]
pub const HANDLE_GEN: usize = 0x0132_1E9C;
pub const MELEE_VTABLE: u32 = 0x00FD_1C0C; // WSMeleeWeapon primary vtable (ctor store 0x1635501)
pub const GUN_COUNT_FN: usize = 0x0049_8F80; // fastcall ecx=inv -> guns in hands/1/2
/// every `call 0x498f80` in the exe (xref scan): CanPickup, has-guns, AddItem, 3x 0x573ef0/0x5743ea, prompt, 0x5bc97d, stow
pub const COUNT_SITES: [usize; 8] = [0x0049_AE85, 0x0049_A425, 0x0049_DB57, 0x0057_4295, 0x0057_4339, 0x0057_4415, 0x005B_1185, 0x005B_C97D];
/// stow (holster) 0x49bbcf: count (hands + slots 1, 2) >= 3 -> drop the item in hands (0x49bcca: cmp eax,3; jl stow; else 0x49b710(0,0)).
/// Gets its own rule (`stow_count_adjust`): v0.5 run showed a 4th gun dropped on holster.
pub const STOW_COUNT_SITE: usize = 0x0049_BCC5;
pub const DROP_FN: usize = 0x0049_B710; // drop slot (thiscall ecx=inv, slot, flag; ret 8)
pub const DROP_SITE: usize = 0x0049_DD28; // AddItem non-equip: both gun slots full -> call drop(ebp)
pub const STOW_SITE: usize = 0x0049_BD1E; // stow: no free/own gun slot -> mov ebp,[esp+0x10]; jmp 0x49bdcf (item leaves the hands, stored nowhere)
pub const STOW_FAIL: usize = 0x0049_BDCF;
pub const STOW_STORE: usize = 0x0049_BD3C; // v0.4: ebp = inv; store item at [array+esi*8] WITHOUT [inv+0x10] = esi (the game only expects 1/2 there)
pub const ITEM_BP: usize = 0x178; // item -> blueprint; blueprint+0x1c = pandemic_hash(template name)

pub const INV_ARRAY: usize = 0x04;
pub const INV_COUNT: usize = 0x08;
pub const INV_STRIKE: usize = 0x30; // pending strike, -1 = none
pub const INV_STATE: usize = 0x34; // WSInventoryState* (stow/takeout in progress), 0 = idle
pub const INV_SOLDIER: usize = 0x1C;
pub const HUMAN_INV: usize = 0x1144;
pub const ITEM_SLOT_OVERRIDE: usize = 0x200;

// ---- slot layout (0.8: modular, from MoreSlots.ini) -----------------------------------------------------------------------------
/// Retail indices 0..=10 stay as they are (10 is kept free so the Magic VALUE 10 never names an index).
/// Extra gun slots follow at 11.., then the optional melee slot, then the dynamic Magic list.
/// Default (ExtraGunSlots=2, Melee=1) = the 0.1-0.7 layout: guns 11, 12, melee 13, 14 entries.
pub const FIRST_EXTRA: usize = 11;
pub const MAX_EXTRA: usize = 14;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layout {
    pub extra: usize,
    pub melee: bool,
}
impl Layout {
    pub const DEFAULT: Layout = Layout { extra: 2, melee: true };
    pub fn new(extra: usize, melee: bool) -> Layout {
        Layout { extra: extra.min(MAX_EXTRA), melee }
    }
    /// entries in the fixed part of the array (indices >= this are the Magic list)
    pub fn total(&self) -> usize {
        FIRST_EXTRA + self.extra + self.melee as usize
    }
    pub fn extra_slots(&self) -> core::ops::Range<usize> {
        FIRST_EXTRA..FIRST_EXTRA + self.extra
    }
    /// gun slots in pickup-search order: the two retail ones, then the extras
    pub fn gun_slots(&self) -> Vec<usize> {
        let mut v = vec![1, 2];
        v.extend(self.extra_slots());
        v
    }
    pub fn max_guns(&self) -> usize {
        2 + self.extra
    }
    /// usize::MAX when there is no melee slot
    pub fn melee_slot(&self) -> usize {
        if self.melee { FIRST_EXTRA + self.extra } else { usize::MAX }
    }
    pub fn is_gun_slot(&self, s: i32) -> bool {
        s == 1 || s == 2 || (s >= FIRST_EXTRA as i32 && (s as usize) < FIRST_EXTRA + self.extra)
    }
    /// (address, original bytes, patched bytes, what) - the index-boundary byte patches for this layout
    pub fn byte_patches(&self) -> Vec<(usize, &'static str, Vec<u8>, String)> {
        let t = self.total() as u8;
        vec![
            (0x0161_1818, "6a0a", vec![0x6a, t], format!("WSInventory ctor: resize(10) -> resize({})", t)),
            (0x0049_C8E8, "83fd0a", vec![0x83, 0xfd, t], format!("take-out finish: clear indices < {} instead of RemoveAt", t)),
            (0x0049_A6CA, "83fa0a", vec![0x83, 0xfa, t - 1], format!("save: keep indices <= {} (higher = Magic -> 10)", t - 1)),
            (0x0049_BB1B, "83fe0a", vec![0x83, 0xfe, t], format!("DropAll fixed-slot loop 0..{}", t - 1)),
            (0x0049_9E77, "83ff0a", vec![0x83, 0xff, t], format!("has-items loop 0..{}", t - 1)),
        ]
    }
}
static L_EXTRA: AtomicUsize = AtomicUsize::new(2);
/// the active layout (set once from the ini before anything is patched)
pub fn layout() -> Layout {
    Layout::new(L_EXTRA.load(SeqCst), MELEE.load(SeqCst))
}

// ---- weapon sound banks (0.8: the silent-gun fix) ------------------------------------------------------------------------------
/// WSSoundBankManager singleton; every engine LoadBankAsync caller loads ecx from here (e.g. the Lua LoadSoundBank binding 0x744ac0).
pub const BANK_MGR: usize = 0x0143_EEB4;
/// thiscall(mgr, const char* name, callback, cookie) -> bool queued. Refuses silently when [mgr+0x10] (banks resident) > 63.
pub const LOAD_BANK_ASYNC: usize = 0x0091_4B30;
/// the default completion callback the engine passes (0x913d20)
pub const BANK_CB_DEFAULT: usize = 0x0091_3D20;
/// sound system; +0x11dc = initialised (LoadBankAsync returns at once while it is 0)
pub const SOUND_SYS: usize = 0x0144_2928;
pub static KEEP_BANKS: AtomicBool = AtomicBool::new(true);

/// identity gate: every byte the plugin relies on, checked in memory before the first write
pub const GATE: [(usize, &str); 36] = [
    (0x53c15f,"8b4e14536a0168ac29500181c150090000e81b680400"),
    (0x582990,"83ec10538b5c241855568bf1578bcbe8bc"),
    (0x5b2d1a,"e8d16aeeff85c00f84b5000000"),
    (0xfd1c98,"60c76900"),
    (0x69c760,"8b817801000085c0750332c0c38a40742401c3"),
    (0x4f29f8,"807c2410007469807c241800"),
    (0x49ace3,"8bcfe8d61a20008bf083fe0a"),
    (0x6b7060,"56578bf98d77b08bce"),
    (0xfd6884,"60706b00"),
    // 0.8 bank keeper: LoadBankAsync prologue, and an engine caller showing the convention (mov ecx = mgr global, push 0, push cb, push name)
    (0x0091_4B30, "81ec7c030000535556"),
    (0x0074_4AC0, "8b0db4ee43016a0068203d910055e8"),
    (0x0161_180C, "4e04c7062cdff80033ff6a016a0a89742414893966897906"),
    (0x0049_C8E2, "57e8c8270000"), // push edi; call 0x49f0b0 before the boundary compare
    (0x0049_C8E8, "83fd0a7d148b0b8d04e9"),
    (0x0049_A6CA, "83fa0a"),
    (0x0049_A6DE, "7e05ba0a000000"),
    (0x0049_BB1B, "83fe0a7ca7"),
    (0x0049_9E77, "83ff0a7cb4"),
    (0x0049_DB43, "8bcee876ec1f008be883fd020f87a9000000"),
    (0x0049_DCCB, "8bcec644242401e8e9ea1f008be883fd027775"),
    (0x0049_DD23, "6a00558bcfe8e3d9ffff8b5704568d0cea"),
    (0x004A_7CD0, "83ec0c56578b7c241883fffe8bf1"),
    (0x004F_29B0, "53568bd9578dbb44110000"),
    // v0.2: the nine gun-count calls, the stow fall-through
    (0x0049_AE85, "e8f6e0ffff"),
    (0x0049_A425, "e856ebffff"),
    (0x0049_DB57, "e824b4ffff"),
    (0x0057_4295, "e8e64cf2ff"),
    (0x0057_4339, "e8424cf2ff"),
    (0x0057_4415, "e8664bf2ff"),
    (0x005B_1185, "e8f67deeff"),
    (0x005B_C97D, "e8fec5edff"),
    (0x0049_BCC5, "e8b6d2ffff"),
    (0x0049_BD16, "83c60183fe027ed78b6c2410e9a8000000"),
    (0x0049_BD31, "8b5424108972108beaeb048b6c2410"),
    // HUD layout (FUN_009bd690, runs once when the HUD movie is created): Inventory._x = fld [esp+0xc], fadd [esp+0x28] and
    // Inventory._y = fld [esp+8], fadd [esp+0x18] (offset + value read from the movie), each followed by SetVariable
    (0x009B_DB6E, "d944240cdc442428"),
    (0x009B_DB97, "d9442408dc442418"),
];

/// native weapon/ammo HUD move: the `_root.Inventory` clip (HUD movie Dynamic0 #42, stage 1280x720, anchor 1099.75,619)
pub const HUD_X_SITE: usize = 0x009B_DB6E;
pub const HUD_Y_SITE: usize = 0x009B_DB97;
pub static HUD_SHIFT_X: AtomicI32 = AtomicI32::new(0);
pub static HUD_SHIFT_Y: AtomicI32 = AtomicI32::new(-518);
/// stub for a layout site: st0 = offset + movie value (as the original) + our shift (stage px); call pushes 4 bytes, hence +4.
pub fn build_hud_shift_stub(base: usize, off_disp: u8, val_disp: u8, shift: f32) -> Vec<u8> {
    let data = base + 16;
    let mut v = vec![0xD9, 0x44, 0x24, off_disp + 4, 0xDC, 0x44, 0x24, val_disp + 4, 0xD8, 0x05];
    v.extend_from_slice(&(data as u32).to_le_bytes());
    v.push(0xC3);
    v.resize(16, 0xCC);
    v.extend_from_slice(&shift.to_le_bytes());
    v
}

// ---- config / runtime state ----------------------------------------------------------------------------------------------------
pub static NEXT_KEY: AtomicU32 = AtomicU32::new(0x35); // '5' = next gun
pub static MELEE_KEY: AtomicU32 = AtomicU32::new(0x36); // '6'
pub static DUMP_KEY: AtomicU32 = AtomicU32::new(0x37); // '7' = write MoreSlots_dump.txt (sound investigation, observe-only)
pub static MELEE: AtomicBool = AtomicBool::new(true);
pub static AUTO_DRAW: AtomicBool = AtomicBool::new(true);
pub static HUD: AtomicBool = AtomicBool::new(true);
pub static LOG_ON: AtomicBool = AtomicBool::new(true);
pub static LOG_PATH: Mutex<Option<String>> = Mutex::new(None);
pub static ORIG_UPDATE: AtomicUsize = AtomicUsize::new(UPDATE_FN);
/// engine globals and functions behind cells so tests can point them at fakes
pub static P_PLAYER: AtomicUsize = AtomicUsize::new(PLAYER_GLOBAL);
pub static P_HMAX: AtomicUsize = AtomicUsize::new(HANDLE_MAX);
pub static P_HGEN: AtomicUsize = AtomicUsize::new(HANDLE_GEN);
pub static F_TAKEOUT: AtomicUsize = AtomicUsize::new(TAKEOUT_FN);
pub static F_HOLSTER: AtomicUsize = AtomicUsize::new(HOLSTER_FN);
static MODULE: AtomicUsize = AtomicUsize::new(0);

pub fn hex(s: &str) -> Vec<u8> {
    (0..s.len() / 2).map(|i| u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).unwrap()).collect()
}

pub fn rd(addr: usize, out: &mut [u8]) -> bool {
    let mut got = 0usize;
    unsafe { ReadProcessMemory(GetCurrentProcess(), addr as *const _, out.as_mut_ptr() as *mut _, out.len(), &mut got) != 0 && got == out.len() }
}
pub fn rd_u32(addr: usize) -> Option<u32> {
    let mut b = [0u8; 4];
    rd(addr, &mut b).then(|| u32::from_le_bytes(b))
}
unsafe fn r32(a: usize) -> u32 {
    core::ptr::read_unaligned(a as *const u32)
}
unsafe fn w32(a: usize, v: u32) {
    core::ptr::write_unaligned(a as *mut u32, v)
}

pub fn patch(addr: usize, data: &[u8]) -> bool {
    unsafe {
        let mut old = 0u32;
        if VirtualProtect(addr as *mut _, data.len(), 0x40, &mut old) == 0 {
            return false;
        }
        core::ptr::copy_nonoverlapping(data.as_ptr(), addr as *mut u8, data.len());
        let mut tmp = 0u32;
        VirtualProtect(addr as *mut _, data.len(), old, &mut tmp);
        FlushInstructionCache(GetCurrentProcess(), addr as *const _, data.len());
    }
    let mut back = vec![0u8; data.len()];
    rd(addr, &mut back) && back == data
}

pub fn rel32(from_next: usize, target: usize) -> [u8; 4] {
    ((target as i64 - from_next as i64) as i32).to_le_bytes()
}

fn module_dir() -> String {
    let mut b = [0u8; 512];
    let n = unsafe { GetModuleFileNameA(MODULE.load(SeqCst) as Handle, b.as_mut_ptr(), 512) } as usize;
    String::from_utf8_lossy(&b[..n.min(512)]).rsplit_once('\\').map(|x| x.0.to_string()).unwrap_or_default()
}

static LOG_LINES: AtomicU32 = AtomicU32::new(0);
pub fn log(msg: &str) {
    if !LOG_ON.load(SeqCst) || LOG_LINES.fetch_add(1, SeqCst) > 5_000 {
        return;
    }
    let path = LOG_PATH.lock().ok().and_then(|g| g.clone()).unwrap_or_else(|| format!("{}\\MoreSlots.log", module_dir()));
    let mut st = [0u16; 8];
    unsafe { GetLocalTime(&mut st) };
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(f, "{:02}:{:02}:{:02}.{:03}  {}", st[4], st[5], st[6], st[7], msg);
    }
}

// ---- AddItem stubs -------------------------------------------------------------------------------------------------------------
/// Machine code that replaces `call GetStorageSlot; mov ebp,eax` (7 bytes) at `site` (esi = item, edi = inventory there):
///   call GetStorageSlot; mov ebp,eax
///   if 11 <= eax <= 13            -> jmp bank_target
///   if melee && eax == -1 && [esi] == WSMeleeWeapon vtable && [edi+0x1c] == player
///                                 -> ebp = 13; item+0x200 = 13; jmp bank_target
///   else                          -> jmp site+7 (the original `cmp ebp,2`)
/// edx is clobbered: it is dead after the original call (caller-saved, not read before being written on either path).
pub fn build_stub(stub_addr: usize, site: usize, bank_target: usize, lay: Layout, player_global: usize) -> Vec<u8> {
    let melee = lay.melee;
    let melee_slot = lay.melee_slot() as u8;
    let mut c: Vec<u8> = Vec::new();
    let here = |c: &Vec<u8>| stub_addr + c.len();
    c.push(0xE8);
    let r = rel32(here(&c) + 4, GET_STORAGE_SLOT);
    c.extend_from_slice(&r);
    c.extend_from_slice(&[0x8B, 0xE8]); // mov ebp,eax
    let mut jbe_at = None;
    if lay.total() > FIRST_EXTRA {
        c.extend_from_slice(&[0x8D, 0x50, 0xF5]); // lea edx,[eax-11]
        c.extend_from_slice(&[0x83, 0xFA, (lay.total() - FIRST_EXTRA - 1) as u8]); // cmp edx,last-11
        c.extend_from_slice(&[0x0F, 0x86]); // jbe BANK (rel32, fixed below)
        jbe_at = Some(c.len());
        c.extend_from_slice(&[0; 4]);
    }
    let mut to_back: Vec<usize> = Vec::new(); // rel32 positions that jump to BACK
    if melee {
        c.extend_from_slice(&[0x83, 0xF8, 0xFF]); // cmp eax,-1
        c.extend_from_slice(&[0x0F, 0x85]);
        to_back.push(c.len());
        c.extend_from_slice(&[0; 4]);
        c.extend_from_slice(&[0x81, 0x3E]); // cmp dword [esi], MELEE_VTABLE
        c.extend_from_slice(&MELEE_VTABLE.to_le_bytes());
        c.extend_from_slice(&[0x0F, 0x85]);
        to_back.push(c.len());
        c.extend_from_slice(&[0; 4]);
        c.extend_from_slice(&[0x8B, 0x57, 0x1C]); // mov edx,[edi+0x1c]
        c.extend_from_slice(&[0x3B, 0x15]); // cmp edx,[player_global]
        c.extend_from_slice(&(player_global as u32).to_le_bytes());
        c.extend_from_slice(&[0x0F, 0x85]);
        to_back.push(c.len());
        c.extend_from_slice(&[0; 4]);
        c.extend_from_slice(&[0xBD, melee_slot, 0, 0, 0]); // mov ebp,melee slot
        c.extend_from_slice(&[0xC7, 0x86, 0x00, 0x02, 0x00, 0x00, melee_slot, 0, 0, 0]); // mov [esi+0x200],melee slot
        c.push(0xE9); // jmp BANK
        let p = c.len();
        c.extend_from_slice(&[0; 4]);
        let bank_at = c.len() + 5; // BANK label follows BACK's 5-byte jmp
        let r = rel32(stub_addr + p + 4, stub_addr + bank_at);
        c[p..p + 4].copy_from_slice(&r);
    }
    let back = c.len();
    for p in to_back {
        let r = rel32(stub_addr + p + 4, stub_addr + back);
        c[p..p + 4].copy_from_slice(&r);
    }
    c.push(0xE9); // BACK: jmp site+7
    let r = rel32(here(&c) + 4, site + 7);
    c.extend_from_slice(&r);
    let bank = c.len();
    if let Some(jbe_at) = jbe_at {
        let r = rel32(stub_addr + jbe_at + 4, stub_addr + bank);
        c[jbe_at..jbe_at + 4].copy_from_slice(&r);
    }
    c.push(0xE9); // BANK: jmp bank_target
    let r = rel32(here(&c) + 4, bank_target);
    c.extend_from_slice(&r);
    c
}

/// the 7 bytes written at a site: jmp stub; nop; nop
pub fn site_jump(site: usize, stub: usize) -> [u8; 7] {
    let r = rel32(site + 5, stub);
    [0xE9, r[0], r[1], r[2], r[3], 0x90, 0x90]
}

/// label name for "extra slot s is free" (labels are &'static str; one per extra slot index, at most MAX_EXTRA)
fn slot_label(s: usize) -> &'static str {
    const L: [&str; 32] = ["s0", "s1", "s2", "s3", "s4", "s5", "s6", "s7", "s8", "s9", "s10", "s11", "s12", "s13", "s14", "s15", "s16",
        "s17", "s18", "s19", "s20", "s21", "s22", "s23", "s24", "s25", "s26", "s27", "s28", "s29", "s30", "s31"];
    L[s]
}

/// common prefix: is the inventory in ecx (`inv_ecx`) or ebp the player's, with the full layout, and is an extra gun slot free?
/// Falls to `no` otherwise. Uses eax (saved by the caller stub) as scratch. On success it jumps to `slot_label(s)` for the first
/// free extra slot s; the caller defines one label per slot of `lay.extra_slots()`.
fn bank_free(a: &mut Asm, inv_ecx: bool, player_global: usize, lay: Layout, no: &'static str) {
    let total = lay.total() as u8;
    a.raw(&[0xA1]).imm(player_global as u32); // mov eax,[player]
    a.raw(&[0x85, 0xC0]).jcc(JE, T::L(no)); // test eax,eax
    a.raw(&[0x05]).imm(HUMAN_INV as u32); // add eax,0x1144
    a.raw(if inv_ecx { &[0x3B, 0xC1] } else { &[0x3B, 0xC5] }).jcc(JNE, T::L(no)); // cmp eax,ecx|ebp
    let size_cmp = if inv_ecx { [0x66, 0x83, 0x79, 0x08, total] } else { [0x66, 0x83, 0x7D, 0x08, total] };
    a.raw(&size_cmp).jcc(JB, T::L(no)); // cmp word [inv+8],total
    a.raw(if inv_ecx { &[0x8B, 0x41, 0x04] } else { &[0x8B, 0x45, 0x04] }); // mov eax,[inv+4]
    for s in lay.extra_slots() {
        a.raw(&[0x83, 0xB8]).imm((s * 8 + 4) as u32).raw(&[0x00]).jcc(JE, T::L(slot_label(s))); // cmp dword [eax+s*8+4],0
    }
    a.jmp(T::L(no));
}

/// call target for the nine `call 0x498f80` sites: eax = adjust(inv, real count) (fastcall: ecx = inv, edx = real).
/// Registers after: ecx = inventory, edx = what the original left there, eax = adjusted count.
pub fn build_count_stub(base: usize, adjust: usize) -> Vec<u8> {
    let mut a = Asm::new(base);
    a.raw(&[0x51]).call(T::A(GUN_COUNT_FN)).raw(&[0x59]); // push ecx; call count; pop ecx
    a.raw(&[0x83, 0xF8, 0x02]).jcc(JL, T::L("done")); // cmp eax,2; jl done (fewer than 2: nothing to adjust)
    a.raw(&[0x51, 0x52]); // push ecx; push edx
    a.raw(&[0x8B, 0xD0]); // mov edx,eax
    a.call(T::A(adjust));
    a.raw(&[0x5A, 0x59]); // pop edx; pop ecx
    a.label("done").raw(&[0xC3]);
    a.finish()
}

/// a carried item is a gun when its storage slot (engine GetStorageSlot) is 1, 2, 11 or 12
pub static F_STORAGE: AtomicUsize = AtomicUsize::new(GET_STORAGE_SLOT);
pub unsafe fn storage_slot(item: usize) -> i32 {
    let f: unsafe extern "thiscall" fn(usize) -> i32 = core::mem::transmute(F_STORAGE.load(SeqCst));
    f(item)
}
pub unsafe fn is_gun(item: usize) -> bool {
    layout().is_gun_slot(storage_slot(item))
}
/// guns carried: in hands + every gun slot of the layout
pub unsafe fn guns_carried(inv: usize) -> Vec<usize> {
    let mut v: Vec<usize> = layout().gun_slots().iter().filter_map(|&i| entry_item(inv, i)).collect();
    if let Some(h) = entry_item(inv, 0) {
        if is_gun(h) {
            v.insert(0, h);
        }
    }
    v
}

/// holster site: the player keeps the gun when any gun slot is free; the stow overflow stub then stores it in the free one
pub unsafe extern "fastcall" fn stow_count_adjust(inv: usize, real: i32) -> i32 {
    let r = std::panic::catch_unwind(|| {
        let lay = layout();
        if real >= 3 && lay.extra > 0 && is_player_inv(inv) && entry_addr(inv, lay.total() - 1).is_some()
            && lay.gun_slots().iter().any(|&s| entry_item(inv, s).is_none()) {
            2
        } else {
            real
        }
    });
    r.unwrap_or(real)
}

/// player only: the game asks "are both gun slots full?" (count >= 2). Answer 1 (= room) while fewer than 4 guns are carried.
pub unsafe extern "fastcall" fn count_adjust(inv: usize, real: i32) -> i32 {
    let r = std::panic::catch_unwind(|| {
        let lay = layout();
        if real >= 2 && lay.extra > 0 && is_player_inv(inv) && entry_addr(inv, lay.total() - 1).is_some() && guns_carried(inv).len() < lay.max_guns() {
            1
        } else {
            real
        }
    });
    r.unwrap_or(real)
}

/// call target for AddItem's drop at 0x49dd28 (stack: ret, slot, flag; ecx = edi = inventory, esi = new item, ebp = slot):
/// slot 1/2 of the player with a free bank slot -> ebp = bank slot, item+0x200 = bank slot, no drop (ret 8); else tail-jump to drop.
pub fn build_drop_stub(base: usize, player_global: usize, lay: Layout) -> Vec<u8> {
    let mut a = Asm::new(base);
    a.raw(&[0x83, 0xFD, 0x01]).jcc(JE, T::L("chk")); // cmp ebp,1
    a.raw(&[0x83, 0xFD, 0x02]).jcc(JNE, T::L("orig")); // cmp ebp,2
    a.label("chk").raw(&[0x50]); // push eax
    bank_free(&mut a, true, player_global, lay, "no");
    a.label("no").raw(&[0x58]); // pop eax
    a.label("orig").jmp(T::A(DROP_FN));
    for s in lay.extra_slots() {
        a.label(slot_label(s)).raw(&[0xBD]).imm(s as u32).jmp(T::L("set")); // mov ebp,s
    }
    a.label("set").raw(&[0x89, 0xAE, 0x00, 0x02, 0x00, 0x00]); // mov [esi+0x200],ebp
    a.raw(&[0x58, 0xC2, 0x08, 0x00]); // pop eax; ret 8
    a.finish()
}

/// jumped to from 0x49bd1e (stow found slots 1/2 taken): ebx = &inv->array, edi = item, [esp+0x10] = inventory.
/// Player + free extra slot -> esi = that slot, item+0x200 = esi, continue at 0x49bd3c (store); else the original code.
pub fn build_stow_stub(base: usize, player_global: usize, lay: Layout) -> Vec<u8> {
    let mut a = Asm::new(base);
    a.raw(&[0x8B, 0x6C, 0x24, 0x10]); // mov ebp,[esp+0x10] (the replaced instruction)
    a.raw(&[0x50]); // push eax
    bank_free(&mut a, false, player_global, lay, "no");
    a.label("no").raw(&[0x58]).jmp(T::A(STOW_FAIL));
    for s in lay.extra_slots() {
        a.label(slot_label(s)).raw(&[0xBE]).imm(s as u32).jmp(T::L("set")); // mov esi,s
    }
    a.label("set").raw(&[0x89, 0xB7, 0x00, 0x02, 0x00, 0x00]); // mov [edi+0x200],esi
    a.raw(&[0x58]).jmp(T::A(STOW_STORE));
    a.finish()
}

/// rewrite the rel32 of a `call` at `site`
pub fn call_to(site: usize, target: usize) -> [u8; 5] {
    let r = rel32(site + 5, target);
    [0xE8, r[0], r[1], r[2], r[3]]
}

// ---- inventory helpers (all on the game thread) ---------------------------------------------------------------------------------
pub unsafe fn entry_addr(inv: usize, idx: usize) -> Option<usize> {
    let arr = r32(inv + INV_ARRAY) as usize;
    let count = core::ptr::read_unaligned((inv + INV_COUNT) as *const u16) as usize;
    (arr != 0 && idx < count).then(|| arr + idx * 8)
}

/// item pointer of a valid entry (same validation the engine uses everywhere: salted id against the handle table)
pub unsafe fn entry_item(inv: usize, idx: usize) -> Option<usize> {
    let e = entry_addr(inv, idx)?;
    let item = r32(e + 4) as usize;
    if item == 0 {
        return None;
    }
    let salted = r32(e);
    let i = (salted & 0xFF_FFFF) as usize;
    if i > r32(P_HMAX.load(SeqCst)) as usize {
        return None;
    }
    let gen = *((r32(P_HGEN.load(SeqCst)) as usize + i) as *const u8);
    (gen == (salted >> 24) as u8).then_some(item)
}

pub unsafe fn is_player_inv(inv: usize) -> bool {
    let player = r32(P_PLAYER.load(SeqCst)) as usize;
    player != 0 && r32(inv + INV_SOLDIER) as usize == player && inv == player + HUMAN_INV
}

pub unsafe fn is_idle(inv: usize) -> bool {
    r32(inv + INV_STATE) == 0 && r32(inv + INV_STRIKE) == u32::MAX
}

// ---- slot readout (sab_asi's sab_msg.txt channel: "seconds|text", first line, <= 120 chars, shown by the game's HUD prompt widget)
pub fn item_name(item: usize) -> String {
    let h = rd_u32(item + ITEM_BP).and_then(|bp| rd_u32(bp as usize + 0x1C));
    match h {
        Some(h) => names::NAMES.iter().find(|(k, _)| *k == h).map(|(_, n)| n.to_string()).unwrap_or_else(|| format!("{:08x}", h)),
        None => "?".into(),
    }
}

fn short(item: usize) -> String {
    let mut n = item_name(item);
    n.truncate(14);
    n
}

/// "Guns 3/4: MP40 (hand), Luger, Karbine   Melee: -   [5 = next gun]"
pub unsafe fn readout(inv: usize) -> String {
    let hands = entry_item(inv, 0);
    let guns = guns_carried(inv);
    let mut parts: Vec<String> = Vec::new();
    for g in &guns {
        parts.push(if Some(*g) == hands { format!("{} (hand)", short(*g)) } else { short(*g) });
    }
    let lay = layout();
    let ms = lay.melee_slot();
    let melee = match (if lay.melee { entry_item(inv, ms) } else { None }, hands) {
        (Some(m), _) => short(m),
        (None, Some(h)) if lay.melee && r32(h + ITEM_SLOT_OVERRIDE) == ms as u32 => format!("{} (hand)", short(h)),
        _ => "-".into(),
    };
    let list = if parts.is_empty() { "-".to_string() } else { parts.join(", ") };
    let mut t = format!("Guns {}/{}: {}   Melee: {}   [5 = next gun]", guns.len(), lay.max_guns(), list, melee);
    t.truncate(118);
    t
}

pub fn show(text: &str, secs: u32) {
    if !HUD.load(SeqCst) {
        return;
    }
    let mut b = [0u8; 512];
    let n = unsafe { GetModuleFileNameA(core::ptr::null_mut(), b.as_mut_ptr(), 512) } as usize;
    let exe = String::from_utf8_lossy(&b[..n.min(512)]).to_string();
    let path = MSG_PATH.lock().ok().and_then(|g| g.clone())
        .unwrap_or_else(|| format!("{}\\sab_msg.txt", exe.rsplit_once('\\').map(|x| x.0).unwrap_or(".")));
    let _ = std::fs::write(path, format!("{}|{}\n", secs, text.replace(['<', '>'], "")));
}
pub static MSG_PATH: Mutex<Option<String>> = Mutex::new(None);

/// the set of carried items (positions ignored: draw/holster does not count as a change)
pub unsafe fn carried(inv: usize) -> Vec<usize> {
    let lay = layout();
    let mut idx = vec![0];
    idx.extend(lay.gun_slots());
    if lay.melee {
        idx.push(lay.melee_slot());
    }
    let mut v: Vec<usize> = idx.iter().filter_map(|&i| entry_item(inv, i)).collect();
    v.sort_unstable();
    v
}
pub static LAST_SET: Mutex<Option<(usize, Vec<usize>)>> = Mutex::new(None);

unsafe fn take_out(inv: usize, slot: usize) {
    let f: unsafe extern "thiscall" fn(usize, i32) = core::mem::transmute(F_TAKEOUT.load(SeqCst));
    f(inv, slot as i32);
}
unsafe fn holster(inv: usize) {
    let f: unsafe extern "thiscall" fn(usize, u32, u32, u32) = core::mem::transmute(F_HOLSTER.load(SeqCst));
    // The first flag also allows a held sabotage item to be put away.
    let sabotage=entry_item(inv,0).is_some_and(|it|r32(it)==0xfd7134);
    f(r32(inv + INV_SOLDIER) as usize, sabotage as u32, 0, 0);
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Want {
    Next,
    Melee,
}

/// cycle order of the carried guns, by item (slots change as guns are swapped into 1/2 for drawing)
pub static RING: Mutex<Vec<usize>> = Mutex::new(Vec::new());
pub static LAST_DRAWN: AtomicUsize = AtomicUsize::new(0);

/// the slot (1, 2, 11 or 12) holding the next gun in the cycle after the one in hands (or the last one drawn)
/// the carried guns in their stable order (first picked up first); the slot bar shows them in this order
pub unsafe fn ring_order(inv: usize) -> Vec<usize> {
    let carried = guns_carried(inv);
    let mut ring = RING.lock().unwrap_or_else(|e| e.into_inner());
    ring.retain(|g| carried.contains(g));
    for g in &carried {
        if !ring.contains(g) {
            ring.push(*g);
        }
    }
    ring.clone()
}

pub unsafe fn next_gun_slot(inv: usize) -> Option<usize> {
    let ring = ring_order(inv);
    let cur = entry_item(inv, 0).filter(|h| is_gun(*h)).unwrap_or(LAST_DRAWN.load(SeqCst));
    let start = ring.iter().position(|g| *g == cur).map(|p| p + 1).unwrap_or(0);
    let n = ring.len();
    for k in 0..n {
        let g = ring[(start + k) % n];
        if let Some(s) = layout().gun_slots().into_iter().find(|&s| entry_item(inv, s) == Some(g)) {
            return Some(s);
        }
    }
    None
}

/// draw the gun in slot `s` with empty hands. A gun in an extra slot is first swapped into slot 1 or 2 (the gun there goes to the
/// extra slot), so every draw and holster runs exactly like the retail game: from and back to slots 1/2.
/// 0.8: its sound bank is requested first (see `keep_bank`).
pub unsafe fn draw_slot(inv: usize, s: usize) {
    let Some(it) = entry_item(inv, s) else { return };
    keep_bank(it, "draw");
    let mut from = s;
    if layout().extra_slots().contains(&s) {
        let k = pair_slot(s);
        let (es, ek) = match (entry_addr(inv, s), entry_addr(inv, k)) {
            (Some(a), Some(b)) => (a, b),
            _ => return,
        };
        if entry_item(inv, k).is_none() {
            w32(ek, 0);
            w32(ek + 4, 0);
        }
        let (k0, k1) = (r32(ek), r32(ek + 4));
        w32(ek, r32(es));
        w32(ek + 4, r32(es + 4));
        w32(es, k0);
        w32(es + 4, k1);
        w32(it + ITEM_SLOT_OVERRIDE, u32::MAX);
        if let Some(o) = entry_item(inv, s) {
            w32(o + ITEM_SLOT_OVERRIDE, s as u32);
        }
        // keep the inventory's pending-slot record (+0x60) pointing at the same item
        let rec = r32(inv + 0x60) as usize;
        if rec == s {
            w32(inv + 0x60, k as u32);
        } else if rec == k {
            w32(inv + 0x60, s as u32);
        }
        from = k;
    }
    log(&format!("next gun: {} (slot {}{})", item_name(it), from, if from != s { format!(", moved from {}", s) } else { String::new() }));
    LAST_DRAWN.store(it, SeqCst);
    take_out(inv, from);
}
/// the retail slot an extra slot swaps with when its gun is drawn: 11 -> 1, 12 -> 2, 13 -> 1, ... (both retail slots take any gun)
pub fn pair_slot(s: usize) -> usize {
    1 + (s - FIRST_EXTRA) % 2
}

// ---- 0.8 bank keeper ------------------------------------------------------------------------------------------------------------
/// Run-3..0.7 symptom: picked-up guns are silent. Measured: a silent gun's Fire/RELOAD events reach Wwise and get playing id 0
/// because its bank is not resident (REPLACEANIMATION GUNSOUND_PAPER F9), and on a save load the engine requests `wp_*.bnk` banks
/// only for the guns it holds in retail slots 1/2 (trace 2026-12-10 21:42). The bank name is a template string property
/// (hash 0xbc58aa53, e.g. "wp_mg_MP44.bnk") kept in the weapon blueprint. So: request that bank ourselves, through the engine's own
/// manager and default callback (exactly what the Lua LoadSoundBank binding 0x7449b0 does), for every gun Sean carries.
pub static BANK_NAME_CACHE: Mutex<Vec<(usize, Option<String>)>> = Mutex::new(Vec::new());
pub static BANK_OFFSET: AtomicUsize = AtomicUsize::new(usize::MAX);
const BANK_SCAN: usize = 0x1400;
pub const BANK_BACK: usize = 0x400;

/// a "wp_....bnk" C string inside `buf` starting at `at`
pub fn bank_string_at(buf: &[u8], at: usize) -> Option<String> {
    let rest = buf.get(at..)?;
    if !rest.starts_with(b"wp_") && !rest.starts_with(b"WP_") {
        return None;
    }
    let end = rest.iter().take(80).position(|&b| b == 0)?;
    let s = std::str::from_utf8(&rest[..end]).ok()?;
    (s.len() > 7 && s.to_ascii_lowercase().ends_with(".bnk") && s.bytes().all(|b| b.is_ascii_graphic())).then(|| s.to_string())
}

/// the player bank of a gun, read from its blueprint (cached per blueprint; the offset found first is tried first afterwards)
pub fn gun_bank_name(item: usize) -> Option<String> {
    let bp = rd_u32(item + ITEM_BP)? as usize;
    if bp == 0 {
        return None;
    }
    {
        let c = BANK_NAME_CACHE.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((_, n)) = c.iter().find(|(b, _)| *b == bp) {
            return n.clone();
        }
    }
    // window [bp - BANK_BACK, bp + BANK_SCAN): the string is a WSWeaponBlueprint member and the item may point at a base subobject.
    // Offsets below are window offsets (BANK_BACK = bp itself).
    let start = bp.saturating_sub(BANK_BACK);
    let back = bp - start;
    let len = back + BANK_SCAN;
    let mut buf = vec![0u8; len];
    // read in 0x100 chunks; an unreadable chunk stays zero, so one unmapped page does not hide the rest
    for c in (0..len).step_by(0x100) {
        let n = 0x100.min(len - c);
        if !rd(start + c, &mut buf[c..c + n]) {
            buf[c..c + n].fill(0);
        }
    }
    let at_start = |o: usize| o == 0 || buf[o - 1] == 0 || o % 4 == 0; // a string start: after a NUL or on a dword boundary
    let known = BANK_OFFSET.load(SeqCst);
    let mut found = if known != usize::MAX && known < len { bank_string_at(&buf, known).map(|n| (known, n)) } else { None };
    if found.is_none() {
        // forward from bp first (own object); backwards only as a fallback (the bytes before bp may be a neighbour's)
        found = (back..len.saturating_sub(8)).chain((0..back).rev()).find_map(|o| {
            if !at_start(o) { return None; }
            bank_string_at(&buf, o).map(|n| (o, n))
        });
        if let Some((o, n)) = &found {
            if BANK_OFFSET.swap(*o, SeqCst) != *o {
                log(&format!("bank: blueprint {:#x} holds {} at {:+#x}", bp, n, *o as isize - back as isize));
            }
        }
    }
    let name = found.map(|(_, n)| n);
    BANK_NAME_CACHE.lock().unwrap_or_else(|e| e.into_inner()).push((bp, name.clone()));
    name
}

pub static F_LOAD_BANK: AtomicUsize = AtomicUsize::new(LOAD_BANK_ASYNC);
pub static P_BANK_MGR: AtomicUsize = AtomicUsize::new(BANK_MGR);
pub static P_SOUND_SYS: AtomicUsize = AtomicUsize::new(SOUND_SYS);
/// keep at least this many of the manager's 64 bank slots free for the game
const BANK_HEADROOM: u32 = 6;

/// request the gun's player bank (no-op when the bank keeper is off, the gun has none, or sound is not up)
pub unsafe fn keep_bank(item: usize, why: &str) {
    if !KEEP_BANKS.load(SeqCst) {
        return;
    }
    let Some(name) = gun_bank_name(item) else {
        return;
    };
    let mgr = rd_u32(P_BANK_MGR.load(SeqCst)).unwrap_or(0) as usize;
    let sys = rd_u32(P_SOUND_SYS.load(SeqCst)).unwrap_or(0) as usize;
    let mut up = [0u8; 1];
    if mgr == 0 || sys == 0 || !rd(sys + 0x11DC, &mut up) || up[0] == 0 {
        log(&format!("bank: {} for {} not requested (sound system not ready)", name, item_name(item)));
        return;
    }
    let resident = rd_u32(mgr + 0x10).unwrap_or(64);
    if resident + BANK_HEADROOM > 64 {
        log(&format!("bank: {} for {} not requested ({} of 64 banks resident)", name, item_name(item), resident));
        return;
    }
    let c = std::ffi::CString::new(name.clone()).unwrap_or_default();
    let f: unsafe extern "thiscall" fn(usize, *const u8, usize, usize) -> u8 = core::mem::transmute(F_LOAD_BANK.load(SeqCst));
    let r = f(mgr, c.as_ptr() as *const u8, BANK_CB_DEFAULT, 0);
    log(&format!("bank: {} for {} ({}) -> {} ({} resident before)", name, item_name(item), why, if r != 0 { "queued/loaded" } else { "refused" }, resident));
}

/// once per carried-set change: every gun Sean carries keeps its bank
pub unsafe fn keep_banks(inv: usize) {
    let mut seen: Vec<String> = Vec::new();
    for g in guns_carried(inv) {
        if let Some(n) = gun_bank_name(g) {
            if !seen.contains(&n) {
                seen.push(n);
                keep_bank(g, "carried");
            }
        }
    }
}

/// key 5 also stops at explosives (bag slots 4..9, one stop per type) and the throwable in slot 3
pub static CYCLE_EXPLOSIVES: AtomicBool = AtomicBool::new(true);
pub const BAG_SLOTS: core::ops::RangeInclusive<usize> = 3..=9;

/// the next item key 5 takes out: (slot, item, is a gun). Order: the 4 guns (pickup order), then explosives/throwables by slot.
/// Empty slots are skipped. "Current" = the item in hands (explosives match by type, the bag holds several of one kind),
/// else the last item key 5 took out.
pub unsafe fn next_stop(inv: usize) -> Option<(usize, usize, bool)> {
    let mut stops: Vec<(usize, usize, bool, Option<u32>)> = Vec::new();
    for g in ring_order(inv) {
        if let Some(s) = layout().gun_slots().into_iter().find(|&s| entry_item(inv, s) == Some(g)) {
            stops.push((s, g, true, None));
        } else if entry_item(inv, 0) == Some(g) {
            stops.push((0, g, true, None)); // the gun in hands: a position in the ring, never taken out again
        }
    }
    if CYCLE_EXPLOSIVES.load(SeqCst) {
        let mut seen: Vec<u32> = Vec::new();
        for s in BAG_SLOTS {
            let Some(it) = entry_item(inv, s) else { continue };
            if weapon_of(it).is_none() {
                continue; // scope, flashlight, papers: not something Sean holds
            }
            let h = item_hash(it);
            if let Some(h) = h {
                if seen.contains(&h) {
                    continue;
                }
                seen.push(h);
            }
            stops.push((s, it, false, h));
        }
    }
    let hands = entry_item(inv, 0);
    let cur = hands.unwrap_or(LAST_DRAWN.load(SeqCst));
    let cur_hash = if cur != 0 { item_hash(cur) } else { None };
    let pos = stops.iter().position(|(_, it, gun, h)| *it == cur || (!*gun && h.is_some() && *h == cur_hash));
    let n = stops.len();
    let start = pos.map(|p| p + 1).unwrap_or(0);
    // slot 0 = the gun already in hands: a ring position only
    (0..n).map(|k| stops[(start + k) % n]).find(|(s, _, _, _)| *s != 0).map(|(s, it, gun, _)| (s, it, gun))
}

pub static PENDING: Mutex<Option<(Want, Instant)>> = Mutex::new(None);
const PENDING_TIMEOUT: Duration = Duration::from_secs(4);

/// one player Update tick with the two key edges already decoded
pub unsafe fn tick(inv: usize, swap_edge: bool, melee_edge: bool) {
    let hands = entry_item(inv, 0);
    let idle = is_idle(inv);
    let mut pending = PENDING.lock().unwrap();
    if let Some((want, since)) = *pending {
        if hands.is_none() && idle {
            *pending = None;
            run(inv, want);
        } else if since.elapsed() > PENDING_TIMEOUT {
            *pending = None;
            log(&format!("{:?}: hands not empty after {:?}, cancelled", want, PENDING_TIMEOUT));
        }
        return;
    }
    let want = if swap_edge {
        let Some((_, it, _)) = next_stop(inv) else {
            log("next: nothing else to take out");
            show(&readout(inv), 4);
            return;
        };
        if let Some(h) = hands {
            LAST_DRAWN.store(h, SeqCst); // the item being put away counts as current: the next one comes after it
        }
        if hud::ENABLED.load(SeqCst) {
            hud::select(item_hash(it));
        }
        Want::Next
    } else if melee_edge && MELEE.load(SeqCst) {
        if let Some(h) = hands {
            if r32(h + ITEM_SLOT_OVERRIDE) == layout().melee_slot() as u32 {
                log("melee: putting the melee item away");
                holster(inv);
                return;
            }
        }
        if entry_item(inv, layout().melee_slot()).is_none() {
            log(&format!("melee: slot {} is empty", layout().melee_slot()));
            return;
        }
        Want::Melee
    } else {
        return;
    };
    if hands.is_none() && idle {
        run(inv, want);
    } else {
        log(&format!("{:?}: holstering first", want));
        holster(inv);
        *pending = Some((want, Instant::now()));
    }
}

unsafe fn run(inv: usize, want: Want) {
    match want {
        Want::Next => {
            if let Some((s, it, gun)) = next_stop(inv) {
                if gun {
                    draw_slot(inv, s);
                } else {
                    log(&format!("next: {} (slot {})", item_name(it), s));
                    LAST_DRAWN.store(it, SeqCst);
                    let last = r32(inv + 0x10);
                    take_out(inv, s);
                    if s < 4 {
                        w32(inv + 0x10, last); // TakeOut writes slots < 4 to the last-gun record; keep it pointing at a gun
                    }
                }
                show(&readout(inv), 4);
            }
        }
        Want::Melee => {
            log(&format!("melee: take out slot {}", layout().melee_slot()));
            let last = r32(inv + 0x10);
            take_out(inv, layout().melee_slot());
            w32(inv + 0x10, last); // TakeOut wrote 13; the game only expects 1/2 there
        }
    }
}

/// blueprint name hash of an item (blueprint+0x1c = pandemic_hash(template name))
pub fn item_hash(item: usize) -> Option<u32> {
    rd_u32(item + ITEM_BP).and_then(|bp| rd_u32(bp as usize + 0x1C))
}

/// the card hides when the player inventory stops updating (menus, pause, loading)
pub fn publish() {
    hud::LAST_UPDATE.store(hud::now_ms(), SeqCst);
}

/// show the readout when the carried set changes (pickup, bank stash, drop), or for a new inventory (load)
pub unsafe fn changed(inv: usize) {
    let now = carried(inv);
    let mut last = LAST_SET.lock().unwrap();
    let differs = match &*last {
        Some((i, v)) => *i != inv || *v != now,
        None => true,
    };
    if differs {
        if let Some((i, before)) = &*last {
            if *i == inv {
                for gone in before.iter().filter(|x| !now.contains(x)) {
                    log(&format!("left the inventory: {:#x} ({})", gone, item_name(*gone)));
                }
            }
        }
        *last = Some((inv, now));
        drop(last);
        keep_banks(inv);
        let t = readout(inv);
        log(&format!("slots: {}", t));
        show(&t, 5);
    }
}

// ---- Update wrapper -------------------------------------------------------------------------------------------------------------
static KEYS_DOWN: AtomicU32 = AtomicU32::new(0);
/// telemetry: key-5 down edges seen by GetAsyncKeyState, those ignored because the game window was not in front, player Updates
pub static T_KEY_RAW: AtomicU64 = AtomicU64::new(0);
pub static T_KEY_BLOCKED: AtomicU64 = AtomicU64::new(0);
pub static T_UPDATES: AtomicU64 = AtomicU64::new(0);
static RAW_DOWN: AtomicBool = AtomicBool::new(false);

fn foreground_is_ours() -> bool {
    unsafe {
        let w = GetForegroundWindow();
        let mut pid = 0u32;
        !w.is_null() && IsIconic(w) == 0 && GetWindowThreadProcessId(w, &mut pid) != 0 && pid == GetCurrentProcessId()
    }
}

/// key edges latched by the per-frame poll (Present hook), consumed by the next player Update; bit 0 = next gun, 1 = melee, 2 = dump
static LATCH: AtomicU32 = AtomicU32::new(0);
static LATCH_AT: AtomicU64 = AtomicU64::new(0);
pub static T_KEY_FRAME: AtomicU64 = AtomicU64::new(0);
pub static T_KEY_UPDATE: AtomicU64 = AtomicU64::new(0);
/// called every frame from the Present hook: catches presses shorter than the gap between player Updates
pub fn poll_keys_frame() {
    let (s, m, d) = key_edges();
    let bits = s as u32 | (m as u32) << 1 | (d as u32) << 2;
    if bits != 0 {
        if s {
            T_KEY_FRAME.fetch_add(1, SeqCst);
        }
        LATCH.fetch_or(bits, SeqCst);
        LATCH_AT.store(hud::now_ms(), SeqCst);
    }
}
/// the player Update's key edges: the latched per-frame ones when the frame poll is running, else a direct poll
fn update_edges() -> (bool, bool, bool) {
    let frame_poll = hud::present_active();
    let bits = if frame_poll {
        let b = LATCH.swap(0, SeqCst);
        if b != 0 && hud::now_ms().saturating_sub(LATCH_AT.load(SeqCst)) > 1500 { 0 } else { b } // stale (pressed in a menu): dropped
    } else {
        let (s, m, d) = key_edges();
        s as u32 | (m as u32) << 1 | (d as u32) << 2
    };
    if bits & 1 != 0 {
        T_KEY_UPDATE.fetch_add(1, SeqCst);
    }
    (bits & 1 != 0, bits & 2 != 0, bits & 4 != 0)
}

fn key_edges() -> (bool, bool, bool) {
    let fg = foreground_is_ours();
    let down = |vk: u32| fg && unsafe { GetAsyncKeyState(vk as i32) } as u16 & 0x8000 != 0;
    let next = NEXT_KEY.load(SeqCst);
    let raw = |vk: u32| unsafe { GetAsyncKeyState(vk as i32) } as u16 & 0x8000 != 0;
    let raw5 = raw(next) || (next == 0x35 && raw(0x65));
    if raw5 && !RAW_DOWN.swap(true, SeqCst) {
        T_KEY_RAW.fetch_add(1, SeqCst);
        if !fg {
            T_KEY_BLOCKED.fetch_add(1, SeqCst);
        }
    } else if !raw5 {
        RAW_DOWN.store(false, SeqCst);
    }
    let next_down = down(next) || (next == 0x35 && down(0x65)); // '5' on the top row or the numpad
    let now = (next_down as u32) | ((down(MELEE_KEY.load(SeqCst)) as u32) << 1) | ((down(DUMP_KEY.load(SeqCst)) as u32) << 2);
    let before = KEYS_DOWN.swap(now, SeqCst);
    let edge = now & !before;
    (edge & 1 != 0, edge & 2 != 0, edge & 4 != 0)
}

/// the weapon component of an item: (**(item+8 subobject vtable) + 0x198)(subobject), as the engine calls it (e.g. 0x49bd6b)
pub unsafe fn weapon_of(item: usize) -> Option<usize> {
    let a = rd_u32(item + 8)? as usize;
    let off = rd_u32(a + 4)? as usize;
    let sub = item.wrapping_add(off).wrapping_add(8);
    let vt = rd_u32(sub)? as usize;
    let f = rd_u32(vt + 0x198)? as usize;
    if f < 0x0040_1000 || f > 0x0160_0000 {
        return None;
    }
    let g: unsafe extern "thiscall" fn(usize) -> usize = core::mem::transmute(f);
    let w = g(sub);
    if w == 0 { None } else { Some(w) }
}

fn hexdump(base: usize, n: usize) -> String {
    let mut b = vec![0u8; n];
    if !rd(base, &mut b) {
        return format!("    (unreadable {:#x})
", base);
    }
    let mut t = String::new();
    for (i, c) in b.chunks(16).enumerate() {
        t += &format!("    +{:03x}:", i * 16);
        for w in c.chunks(4) {
            t += &format!(" {:08x}", u32::from_le_bytes([w[0], w[1], w[2], w[3]]));
        }
        t += "
";
    }
    t
}

static DUMPS: AtomicU32 = AtomicU32::new(0);
/// observe-only: every carried gun's item and weapon object, for comparing a gun that makes sound with a silent one
pub unsafe fn dump_guns(inv: usize) {
    let n = DUMPS.fetch_add(1, SeqCst) + 1;
    let hands = entry_item(inv, 0);
    let mut t = format!("==== dump {} inv {:#x} last-slot {} pending-rec {}
", n, inv, r32(inv + 0x10) as i32, r32(inv + 0x60) as i32);
    for (i, g) in ring_order(inv).into_iter().enumerate() {
        let slot = (0..layout().total()).find(|&s| entry_item(inv, s) == Some(g)).map(|s| s as i32).unwrap_or(-1);
        let w = weapon_of(g);
        t += &format!("-- gun #{} {} item {:#x} slot {} hand {} override {} storage {} weapon {:?}
", i + 1, item_name(g), g, slot,
            Some(g) == hands, r32(g + ITEM_SLOT_OVERRIDE) as i32, storage_slot(g), w.map(|x| format!("{:#x}", x)));
        t += "  item:
";
        t += &hexdump(g, 0x300);
        if let Some(w) = w {
            if w != g {
                t += "  weapon:
";
                t += &hexdump(w, 0x400);
            }
        }
    }
    let path = format!("{}\\MoreSlots_dump.txt", module_dir());
    use std::io::Write;
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = f.write_all(t.as_bytes());
    }
    log(&format!("dump {} written (MoreSlots_dump.txt)", n));
}

pub unsafe extern "thiscall" fn update_hook(inv: usize, arg: u32) {
    let orig: unsafe extern "thiscall" fn(usize, u32) = core::mem::transmute(ORIG_UPDATE.load(SeqCst));
    orig(inv, arg);
    if !is_player_inv(inv) {
        return;
    }
    T_UPDATES.fetch_add(1, SeqCst);
    let (s, m, dk) = update_edges();
    let r = std::panic::catch_unwind(|| {
        if dk {
            dump_guns(inv);
        }
        wheel::prepare_melee(inv);
        if !wheel::update(inv) { tick(inv, s && !wheel::exclusive(), m); }
        changed(inv);
        publish();
    });
    if r.is_err() {
        log("panic in tick (ignored)");
    }
}

// ---- install --------------------------------------------------------------------------------------------------------------------
fn ini_int(ini: &str, key: &str, def: i32) -> i32 {
    let f = format!("{}\0", ini);
    let k = format!("{}\0", key);
    unsafe { GetPrivateProfileIntA(b"MoreSlots\0".as_ptr(), k.as_ptr(), def, f.as_ptr()) }
}

pub fn gate() -> Result<(), String> {
    for (a, h) in GATE {
        let want = hex(h);
        let mut got = vec![0u8; want.len()];
        if !rd(a, &mut got) || got != want {
            return Err(format!("{:#x}: expected {} found {}", a, h, got.iter().map(|b| format!("{:02x}", b)).collect::<String>()));
        }
    }
    match rd_u32(UPDATE_VT) {
        Some(v) if v as usize == UPDATE_FN => Ok(()),
        v => Err(format!("vtable {:#x} = {:x?}, expected {:#x} (another mod hooked it?)", UPDATE_VT, v, UPDATE_FN)),
    }
}

fn install() -> Result<(), String> {
    gate()?;
    let mem = unsafe { VirtualAlloc(core::ptr::null_mut(), 0x1000, 0x3000, 0x40) } as usize;
    if mem == 0 {
        return Err("VirtualAlloc failed".into());
    }
    let lay = layout();
    let (sa, sb) = (mem, mem + 0x100);
    let a = build_stub(sa, SITE_A, SITE_A_BANK, lay, PLAYER_GLOBAL);
    let b = build_stub(sb, SITE_B, SITE_B_BANK, lay, PLAYER_GLOBAL);
    unsafe {
        core::ptr::copy_nonoverlapping(a.as_ptr(), sa as *mut u8, a.len());
        core::ptr::copy_nonoverlapping(b.as_ptr(), sb as *mut u8, b.len());
        FlushInstructionCache(GetCurrentProcess(), mem as *const _, 0x200);
    }
    for (addr, _o, p, what) in lay.byte_patches() {
        if !patch(addr, &p) {
            return Err(format!("write failed at {:#x} ({})", addr, what));
        }
    }
    if !patch(SITE_A, &site_jump(SITE_A, sa)) || !patch(SITE_B, &site_jump(SITE_B, sb)) {
        return Err("AddItem site write failed".into());
    }
    let (sc, sd, ss, sk) = (mem + 0x200, mem + 0x300, mem + 0x500, mem + 0x700);
    let c = build_count_stub(sc, count_adjust as *const () as usize);
    let k = build_count_stub(sk, stow_count_adjust as *const () as usize);
    let d = build_drop_stub(sd, PLAYER_GLOBAL, lay);
    let st = build_stow_stub(ss, PLAYER_GLOBAL, lay);
    unsafe {
        if d.len()>0x200 || st.len()>0x200 || c.len()>0x100 || k.len()>0x100 {return Err("slot stub exceeds allocation".into());}
        for (at, code) in [(sc, &c), (sd, &d), (ss, &st), (sk, &k)] {
            core::ptr::copy_nonoverlapping(code.as_ptr(), at as *mut u8, code.len());
        }
        FlushInstructionCache(GetCurrentProcess(), mem as *const _, 0x1000);
    }
    if lay.melee {
        if !patch(0x53c170,&call_to(0x53c170,wheel::step_velocity as *const () as usize)){return Err("dagger step failed".into());}
        if !patch(0x5b2d1a,&call_to(0x5b2d1a,wheel::camera_item as *const () as usize)){return Err("melee camera guard failed".into());}
        if !patch(0xfd1c98,&(wheel::can_equip as *const () as u32).to_le_bytes()){return Err("melee draw failed".into());}
        // ECX = item, EBP = inventory. Supply inventory as the second fastcall argument.
        let bridge=mem+0x800;
        let mut thunk=vec![0x8b,0xd5,0xe9];
        thunk.extend_from_slice(&rel32(bridge+7,wheel::admission as *const () as usize));
        unsafe{
            core::ptr::copy_nonoverlapping(thunk.as_ptr(),bridge as *mut u8,thunk.len());
            FlushInstructionCache(GetCurrentProcess(),bridge as *const _,thunk.len());
        }
        if !patch(0x49ace5,&call_to(0x49ace5,bridge)){return Err("dagger admission failed".into());}
    }
    for site in COUNT_SITES {
        if !patch(site, &call_to(site, sc)) {
            return Err(format!("gun-count call {:#x} write failed", site));
        }
    }
    if !patch(STOW_COUNT_SITE, &call_to(STOW_COUNT_SITE, sk)) {
        return Err("stow gun-count call write failed".into());
    }
    if !patch(DROP_SITE, &call_to(DROP_SITE, sd)) {
        return Err("drop call write failed".into());
    }
    let r = rel32(STOW_SITE + 5, ss);
    if !patch(STOW_SITE, &[0xE9, r[0], r[1], r[2], r[3], 0x90, 0x90, 0x90, 0x90]) {
        return Err("stow site write failed".into());
    }
    // native HUD move (patched only when a shift is set)
    for (site, off, val, shift, at) in [(HUD_Y_SITE, 8u8, 0x18u8, HUD_SHIFT_Y.load(SeqCst), mem + 0x600), (HUD_X_SITE, 0xC, 0x28, HUD_SHIFT_X.load(SeqCst), mem + 0x640)] {
        if shift == 0 {
            continue;
        }
        let code = build_hud_shift_stub(at, off, val, shift as f32);
        unsafe {
            core::ptr::copy_nonoverlapping(code.as_ptr(), at as *mut u8, code.len());
            FlushInstructionCache(GetCurrentProcess(), at as *const _, code.len());
        }
        let c = call_to(site, at);
        if !patch(site, &[c[0], c[1], c[2], c[3], c[4], 0x90, 0x90, 0x90]) {
            return Err("HUD layout site write failed".into());
        }
    }
    if !patch(UPDATE_VT, &(update_hook as *const () as usize as u32).to_le_bytes()) {
        return Err("vtable write failed".into());
    }
    Ok(())
}

fn init() {
    let ini = format!("{}\\MoreSlots.ini", module_dir());
    LOG_ON.store(ini_int(&ini, "Log", 1) != 0, SeqCst);
    wheel::configure(&ini);
    let old = ini_int(&ini, "SwapKey", 0x35);
    NEXT_KEY.store(ini_int(&ini, "NextGunKey", old) as u32, SeqCst);
    MELEE_KEY.store(ini_int(&ini, "MeleeKey", 0x36) as u32, SeqCst);
    DUMP_KEY.store(ini_int(&ini, "DumpKey", 0x37) as u32, SeqCst);
    MELEE.store(ini_int(&ini, "Melee", 1) != 0, SeqCst);
    AUTO_DRAW.store(ini_int(&ini, "AutoDraw", 1) != 0, SeqCst);
    HUD.store(ini_int(&ini, "TextLine", 0) != 0, SeqCst); // v0.5: the one-line text readout is off by default (the slot bar replaces it)
    hud::ENABLED.store(ini_int(&ini, "WeaponCard", 0) != 0, SeqCst); // 0.7: off; the native HUD shows the item in hand
    hud::CARD_RIGHT.store(ini_int(&ini, "CardRight", 980).clamp(200, 1000) as u64, SeqCst);
    hud::CARD_TOP.store(ini_int(&ini, "CardTop", 40).clamp(0, 800) as u64, SeqCst);
    hud::CARD_HEIGHT.store(ini_int(&ini, "CardHeight", 120).clamp(40, 400) as u64, SeqCst);
    hud::TEST.store(ini_int(&ini, "CardTest", 0) != 0, SeqCst);
    HUD_SHIFT_X.store(ini_int(&ini, "HudShiftX", 0).clamp(-1280, 1280), SeqCst);
    HUD_SHIFT_Y.store(ini_int(&ini, "HudShiftY", -518).clamp(-720, 720), SeqCst);
    CYCLE_EXPLOSIVES.store(ini_int(&ini, "CycleExplosives", 1) != 0, SeqCst);
    L_EXTRA.store(ini_int(&ini, "ExtraGunSlots", 2).clamp(0, MAX_EXTRA as i32) as usize, SeqCst);
    KEEP_BANKS.store(ini_int(&ini, "KeepGunBanks", 1) != 0, SeqCst);
    if ini_int(&ini, "Enabled", 1) == 0 {
        log(&format!("MoreSlots {} disabled by ini (Enabled=0), nothing patched", VERSION));
        return;
    }
    log(&format!("MoreSlots {} NextGunKey={:#x} MeleeKey={:#x} Melee={} AutoDraw={} TextLine={} WeaponCard={} right={} top={} height={} CardTest={} HudShift=({},{}) CycleExplosives={} ExtraGunSlots={} KeepGunBanks={}", VERSION, NEXT_KEY.load(SeqCst),
        MELEE_KEY.load(SeqCst), MELEE.load(SeqCst) as u8, AUTO_DRAW.load(SeqCst) as u8, HUD.load(SeqCst) as u8,
        hud::ENABLED.load(SeqCst) as u8, hud::CARD_RIGHT.load(SeqCst), hud::CARD_TOP.load(SeqCst), hud::CARD_HEIGHT.load(SeqCst), hud::TEST.load(SeqCst) as u8,
        HUD_SHIFT_X.load(SeqCst), HUD_SHIFT_Y.load(SeqCst), CYCLE_EXPLOSIVES.load(SeqCst) as u8, L_EXTRA.load(SeqCst), KEEP_BANKS.load(SeqCst) as u8));
    match install() {
        Ok(()) => {
            let l = layout();
            log(&format!("identity ok; patched: {} inventory entries (guns: 1, 2{}; melee: {}), take-out/save/drop bounds, AddItem extra+melee routing, Update hook, pickup-to-extra (count x9, drop, stow); bank keeper {}",
                l.total(), l.extra_slots().map(|s| format!(", {}", s)).collect::<String>(), if l.melee { l.melee_slot().to_string() } else { "off".into() }, if KEEP_BANKS.load(SeqCst) { "on" } else { "off" }));
            if wheel::enabled() || hud::ENABLED.load(SeqCst) || hud::TEST.load(SeqCst) {
                hud::start(format!("{}\\MoreSlots", module_dir()));
            }
        }
        Err(e) => log(&format!("NOT patched: {}", e)),
    }
}

#[no_mangle]
pub extern "system" fn DllMain(h: Handle, reason: u32, _r: *mut c_void) -> i32 {
    if reason == 1 {
        MODULE.store(h as usize, SeqCst);
        // synchronous: the ctor patch must be in place before the first WSInventory is built
        init();
    }
    1
}

#[cfg(test)]
mod tests;



