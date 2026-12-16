// Copied from the user's own STEALTHREWORKED_ZSABOTEUR/hitman_mirror/hud_proj (hud_overlay, drew in game 2026-12-05); edits marked MoreSlots.
//! Raw IDirect3DDevice9 vtable implementation of `Gfx` (32-bit Windows only). The vtable indices follow the public d3d9 interface order and are
//! exercised against a REAL device by hud_overlay's `hud_preview` tool (renders to an offscreen target and reads pixels back); the game's own device
//! is not touched offline. Design: NO resource survives a frame. Every frame creates a D3DSBT_ALL state block (which captures the current device state at
//! creation), draws, restores the render target, applies the block and releases it, so a `Reset` by the host can never be blocked by us and
//! the host's state (shaders, textures, streams, viewport, blend) is exactly what it was.
use super::overlay::{Coop, Gfx};
use core::ffi::c_void;
const TEST_COOP: usize = 3; const GET_BACK_BUFFER: usize = 18; const SET_RENDER_TARGET: usize = 37; const GET_RENDER_TARGET: usize = 38;
const BEGIN_SCENE: usize = 41; const END_SCENE: usize = 42; const SET_VIEWPORT: usize = 47; const SET_RENDER_STATE: usize = 57; const CREATE_STATE_BLOCK: usize = 59; const SET_TEXTURE: usize = 65;
const SET_TEXTURE_STAGE_STATE: usize = 67; const DRAW_PRIMITIVE_UP: usize = 83; const SET_FVF: usize = 89; const SET_VERTEX_SHADER: usize = 92; const SET_PIXEL_SHADER: usize = 107;
const COM_RELEASE: usize = 2; const SB_APPLY: usize = 5;
const D3DERR_DEVICELOST: i32 = 0x88760868u32 as i32; const D3DERR_DEVICENOTRESET: i32 = 0x88760869u32 as i32;
const FVF_XYZRHW_DIFFUSE: u32 = 0x004 | 0x040; const D3DPT_TRIANGLELIST: u32 = 4; const D3DPT_TRIANGLESTRIP: u32 = 5; const D3DSBT_ALL: u32 = 1;
#[repr(C)] #[derive(Clone, Copy)] struct V { x: f32, y: f32, z: f32, rhw: f32, c: u32 }
// MoreSlots: textured vertices + texture creation
#[repr(C)] #[derive(Clone, Copy)] struct VT { x: f32, y: f32, z: f32, rhw: f32, c: u32, u: f32, v: f32 }
const FVF_XYZRHW_DIFFUSE_TEX1: u32 = 0x004 | 0x040 | 0x100; const CREATE_TEXTURE: usize = 23; const SET_SAMPLER_STATE: usize = 69;
const TEX_LOCK_RECT: usize = 19; const TEX_UNLOCK_RECT: usize = 20;
#[repr(C)] struct LockedRect { pitch: i32, bits: *mut u8 }
/// Create a D3DPOOL_MANAGED texture (survives device Reset; owned by the caller) from DXT1/DXT5 block data of mip 0.
pub unsafe fn create_dxt_texture(dev: *mut c_void, w: u32, h: u32, fourcc: u32, blocks: &[u8]) -> Option<usize> {
    let bpb = if fourcc == 0x3154_5844 { 8 } else { 16 };
    let (bw, bh) = (w.div_ceil(4) as usize, h.div_ceil(4) as usize);
    if blocks.len() < bw * bh * bpb { return None }
    let ct: extern "system" fn(*mut c_void, u32, u32, u32, u32, u32, u32, *mut *mut c_void, *mut c_void) -> i32 = core::mem::transmute(slot(dev, CREATE_TEXTURE));
    let mut t = core::ptr::null_mut();
    if ct(dev, w, h, 1, 0, fourcc, 1, &mut t, core::ptr::null_mut()) < 0 || t.is_null() { return None }
    let lock: extern "system" fn(*mut c_void, u32, *mut LockedRect, *const c_void, u32) -> i32 = core::mem::transmute(slot(t, TEX_LOCK_RECT));
    let unlock: extern "system" fn(*mut c_void, u32) -> i32 = core::mem::transmute(slot(t, TEX_UNLOCK_RECT));
    let mut lr = LockedRect { pitch: 0, bits: core::ptr::null_mut() };
    if lock(t, 0, &mut lr, core::ptr::null(), 0) < 0 || lr.bits.is_null() { release(t); return None }
    for row in 0..bh { core::ptr::copy_nonoverlapping(blocks.as_ptr().add(row * bw * bpb), lr.bits.offset(row as isize * lr.pitch as isize), bw * bpb); }
    unlock(t, 0);
    Some(t as usize)
}
pub unsafe fn release_texture(t: usize) { release(t as *mut c_void) }
#[repr(C)] struct Viewport { x: u32, y: u32, w: u32, h: u32, min_z: f32, max_z: f32 }
pub struct D3d9 { dev: *mut c_void, sb: *mut c_void, cur_rt: *mut c_void, bb: *mut c_void, own_scene: bool, pub w: u32, pub h: u32 }
// The raw device pointers are only dereferenced on the host's render thread (the Present chain); the Mutex around the owner serialises access.
unsafe impl Send for D3d9 {}
unsafe fn slot(obj: *mut c_void, i: usize) -> usize { *(*(obj as *const *const usize)).add(i) }
unsafe fn release(o: *mut c_void) { if !o.is_null() { let f: extern "system" fn(*mut c_void) -> u32 = core::mem::transmute(slot(o, COM_RELEASE)); f(o); } }
impl D3d9 {
    /// # Safety: `dev` must be the live IDirect3DDevice9* handed to the host's chain point on the render thread.
    pub unsafe fn new(dev: *mut c_void, w: u32, h: u32) -> Self { D3d9 { dev, sb: core::ptr::null_mut(), cur_rt: core::ptr::null_mut(), bb: core::ptr::null_mut(), own_scene: false, w, h } }
    pub fn set_device(&mut self, dev: *mut c_void, w: u32, h: u32) { self.dev = dev; self.w = w; self.h = h; }
    unsafe fn rs(&self, s: u32, v: u32) { let f: extern "system" fn(*mut c_void, u32, u32) -> i32 = core::mem::transmute(slot(self.dev, SET_RENDER_STATE)); f(self.dev, s, v); }
    unsafe fn tss(&self, stage: u32, t: u32, v: u32) { let f: extern "system" fn(*mut c_void, u32, u32, u32) -> i32 = core::mem::transmute(slot(self.dev, SET_TEXTURE_STAGE_STATE)); f(self.dev, stage, t, v); }
}
impl Gfx for D3d9 {
    fn test_coop(&mut self) -> Coop { unsafe {
        let f: extern "system" fn(*mut c_void) -> i32 = core::mem::transmute(slot(self.dev, TEST_COOP));
        match f(self.dev) { 0 => Coop::Ok, D3DERR_DEVICELOST => Coop::Lost, D3DERR_DEVICENOTRESET => Coop::NotReset, _ => Coop::Lost } } }
    fn create_resources(&mut self) -> Result<(), ()> { Ok(()) }
    fn release_resources(&mut self) { unsafe { release(self.sb); release(self.cur_rt); release(self.bb);
        self.sb = core::ptr::null_mut(); self.cur_rt = core::ptr::null_mut(); self.bb = core::ptr::null_mut(); } }
    fn begin(&mut self) -> Result<(), ()> { unsafe {
        // Present is called after the host's last EndScene, and drawing needs a scene. If the host is somehow still inside one, BeginScene
        // fails with INVALIDCALL and we simply draw inside it (and then must not call EndScene).
        let bs: extern "system" fn(*mut c_void) -> i32 = core::mem::transmute(slot(self.dev, BEGIN_SCENE)); self.own_scene = bs(self.dev) >= 0;
        let csb: extern "system" fn(*mut c_void, u32, *mut *mut c_void) -> i32 = core::mem::transmute(slot(self.dev, CREATE_STATE_BLOCK));
        let mut sb = core::ptr::null_mut(); if csb(self.dev, D3DSBT_ALL, &mut sb) < 0 || sb.is_null() { self.end(); return Err(()) } self.sb = sb;
        // draw into the swap chain's back buffer, whatever the host last bound; the original target is restored in `end`
        let gbb: extern "system" fn(*mut c_void, u32, u32, u32, *mut *mut c_void) -> i32 = core::mem::transmute(slot(self.dev, GET_BACK_BUFFER));
        let grt: extern "system" fn(*mut c_void, u32, *mut *mut c_void) -> i32 = core::mem::transmute(slot(self.dev, GET_RENDER_TARGET));
        let srt: extern "system" fn(*mut c_void, u32, *mut c_void) -> i32 = core::mem::transmute(slot(self.dev, SET_RENDER_TARGET));
        let (mut bb, mut cur) = (core::ptr::null_mut(), core::ptr::null_mut());
        if gbb(self.dev, 0, 0, 0, &mut bb) < 0 || bb.is_null() { self.end(); return Err(()) } self.bb = bb;
        if grt(self.dev, 0, &mut cur) < 0 { self.end(); return Err(()) } self.cur_rt = cur;
        if cur != bb && srt(self.dev, 0, bb) < 0 { self.end(); return Err(()) }
        let vp = Viewport { x: 0, y: 0, w: self.w, h: self.h, min_z: 0.0, max_z: 1.0 };
        let svp: extern "system" fn(*mut c_void, *const Viewport) -> i32 = core::mem::transmute(slot(self.dev, SET_VIEWPORT)); svp(self.dev, &vp);
        // 7 ZENABLE 0, 8 FILLMODE solid, 14 ZWRITE 0, 15 ALPHATEST 0, 19/20 SRCALPHA/INVSRCALPHA, 22 CULL none, 27 ALPHABLEND 1, 28 FOG 0, 52 STENCIL 0,
        // 137 LIGHTING 0, 152 CLIPPLANES 0, 168 COLORWRITE all, 171 BLENDOP add, 174 SCISSOR 0, 185 TWOSIDEDSTENCIL 0, 194 SRGBWRITE 0, 206 SEPARATEALPHABLEND 0
        for (s, v) in [(7u32, 0u32), (8, 3), (14, 0), (15, 0), (19, 5), (20, 6), (22, 1), (27, 1), (28, 0), (52, 0), (137, 0), (152, 0), (168, 15), (171, 1), (174, 0), (185, 0), (194, 0), (206, 0)] { self.rs(s, v); }
        // stage 0: take colour and alpha from the vertex diffuse (SELECTARG1 / ARG1 = DIFFUSE); stage 1 off. 1 COLOROP 2 COLORARG1 4 ALPHAOP 5 ALPHAARG1
        for (t, v) in [(1u32, 2u32), (2, 0), (4, 2), (5, 0)] { self.tss(0, t, v); } self.tss(1, 1, 1); self.tss(1, 4, 1);
        let tx: extern "system" fn(*mut c_void, u32, *mut c_void) -> i32 = core::mem::transmute(slot(self.dev, SET_TEXTURE)); tx(self.dev, 0, core::ptr::null_mut());
        let vs: extern "system" fn(*mut c_void, *mut c_void) -> i32 = core::mem::transmute(slot(self.dev, SET_VERTEX_SHADER)); vs(self.dev, core::ptr::null_mut());
        let ps: extern "system" fn(*mut c_void, *mut c_void) -> i32 = core::mem::transmute(slot(self.dev, SET_PIXEL_SHADER)); ps(self.dev, core::ptr::null_mut());
        let fvf: extern "system" fn(*mut c_void, u32) -> i32 = core::mem::transmute(slot(self.dev, SET_FVF));
        if fvf(self.dev, FVF_XYZRHW_DIFFUSE) < 0 { self.end(); return Err(()) } Ok(()) } }
    fn draw_quad(&mut self, x: f32, y: f32, w: f32, h: f32, argb: u32) -> Result<(), ()> { unsafe {
        let v = [V { x, y, z: 0.0, rhw: 1.0, c: argb }, V { x: x + w, y, z: 0.0, rhw: 1.0, c: argb },
                 V { x, y: y + h, z: 0.0, rhw: 1.0, c: argb }, V { x: x + w, y: y + h, z: 0.0, rhw: 1.0, c: argb }];
        let f: extern "system" fn(*mut c_void, u32, u32, *const c_void, u32) -> i32 = core::mem::transmute(slot(self.dev, DRAW_PRIMITIVE_UP));
        if f(self.dev, D3DPT_TRIANGLESTRIP, 2, v.as_ptr() as *const c_void, core::mem::size_of::<V>() as u32) < 0 { Err(()) } else { Ok(()) } } }
    fn draw_tex(&mut self, tex: usize, q: &crate::hud::overlay::Quad) -> Result<(), ()> { unsafe {
        let fvf: extern "system" fn(*mut c_void, u32) -> i32 = core::mem::transmute(slot(self.dev, SET_FVF));
        let tx: extern "system" fn(*mut c_void, u32, *mut c_void) -> i32 = core::mem::transmute(slot(self.dev, SET_TEXTURE));
        let ss: extern "system" fn(*mut c_void, u32, u32, u32) -> i32 = core::mem::transmute(slot(self.dev, SET_SAMPLER_STATE));
        fvf(self.dev, FVF_XYZRHW_DIFFUSE_TEX1); tx(self.dev, 0, tex as *mut c_void);
        // ADDRESSU/V clamp, MAG/MIN linear, MIP none; stage 0 colour+alpha = texture * diffuse (MODULATE)
        // sampler: 1/2 ADDRESSU/V clamp, 5/6 MAG/MIN linear, 7 MIP none, 8 LOD bias 0, 9 MAXMIPLEVEL 0, 11 SRGBTEXTURE 0
        for (s, v) in [(1u32, 3u32), (2, 3), (5, 2), (6, 2), (7, 0), (8, 0), (9, 0), (11, 0)] { ss(self.dev, 0, s, v); }
        // stage 0 colour/alpha = texture * diffuse; 11 TEXCOORDINDEX 0 (the game may leave camera-space generation), 24 TEXTURETRANSFORMFLAGS off
        for (t, v) in [(1u32, 4u32), (2, 2), (3, 0), (4, 4), (5, 2), (6, 0), (11, 0), (24, 0)] { self.tss(0, t, v); }
        self.tss(1, 1, 1); self.tss(1, 4, 1);
        let (x, y) = (q.x - 0.5, q.y - 0.5);
        let v = [VT { x, y, z: 0.0, rhw: 1.0, c: q.argb, u: 0.0, v: 0.0 }, VT { x: x + q.w, y, z: 0.0, rhw: 1.0, c: q.argb, u: 1.0, v: 0.0 },
                 VT { x, y: y + q.h, z: 0.0, rhw: 1.0, c: q.argb, u: 0.0, v: 1.0 }, VT { x: x + q.w, y: y + q.h, z: 0.0, rhw: 1.0, c: q.argb, u: 1.0, v: 1.0 }];
        let f: extern "system" fn(*mut c_void, u32, u32, *const c_void, u32) -> i32 = core::mem::transmute(slot(self.dev, DRAW_PRIMITIVE_UP));
        let r = f(self.dev, D3DPT_TRIANGLESTRIP, 2, v.as_ptr() as *const c_void, core::mem::size_of::<VT>() as u32);
        // back to untextured for any later plain quads
        tx(self.dev, 0, core::ptr::null_mut()); fvf(self.dev, FVF_XYZRHW_DIFFUSE);
        for (t, v) in [(1u32, 2u32), (2, 0), (4, 2), (5, 0)] { self.tss(0, t, v); }
        if r < 0 { Err(()) } else { Ok(()) } } }
    fn draw_tri(&mut self, p: [[f32; 2]; 3], argb: u32) -> Result<(), ()> { unsafe {
        let v = [V { x: p[0][0], y: p[0][1], z: 0.0, rhw: 1.0, c: argb }, V { x: p[1][0], y: p[1][1], z: 0.0, rhw: 1.0, c: argb }, V { x: p[2][0], y: p[2][1], z: 0.0, rhw: 1.0, c: argb }];
        let f: extern "system" fn(*mut c_void, u32, u32, *const c_void, u32) -> i32 = core::mem::transmute(slot(self.dev, DRAW_PRIMITIVE_UP));
        if f(self.dev, D3DPT_TRIANGLELIST, 1, v.as_ptr() as *const c_void, core::mem::size_of::<V>() as u32) < 0 { Err(()) } else { Ok(()) } } }
    fn end(&mut self) { unsafe {
        if !self.cur_rt.is_null() && !self.bb.is_null() && self.cur_rt != self.bb {
            let srt: extern "system" fn(*mut c_void, u32, *mut c_void) -> i32 = core::mem::transmute(slot(self.dev, SET_RENDER_TARGET)); srt(self.dev, 0, self.cur_rt); }
        if !self.sb.is_null() { let f: extern "system" fn(*mut c_void) -> i32 = core::mem::transmute(slot(self.sb, SB_APPLY)); f(self.sb); }
        if self.own_scene { let es: extern "system" fn(*mut c_void) -> i32 = core::mem::transmute(slot(self.dev, END_SCENE)); es(self.dev); self.own_scene = false; }
        self.release_resources(); } }
}

/// MoreSlots: back-buffer size via GetBackBuffer + IDirect3DSurface9::GetDesc (Width/Height at +24/+28 of D3DSURFACE_DESC)
pub unsafe fn backbuffer_size(dev: *mut c_void) -> Option<(u32, u32)> {
    let gbb: extern "system" fn(*mut c_void, u32, u32, u32, *mut *mut c_void) -> i32 = core::mem::transmute(slot(dev, GET_BACK_BUFFER));
    let mut bb = core::ptr::null_mut();
    if gbb(dev, 0, 0, 0, &mut bb) < 0 || bb.is_null() { return None }
    let mut desc = [0u32; 8];
    let gd: extern "system" fn(*mut c_void, *mut u32) -> i32 = core::mem::transmute(slot(bb, 12));
    let ok = gd(bb, desc.as_mut_ptr()) >= 0;
    release(bb);
    if ok && desc[6] > 0 && desc[7] > 0 { Some((desc[6], desc[7])) } else { None }
}
