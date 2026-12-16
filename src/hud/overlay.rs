// Copied from the user's own STEALTHREWORKED_ZSABOTEUR/hitman_mirror/hud_proj (hud_overlay, drew in game 2026-12-05); edits marked MoreSlots.
//! Device lifecycle for the D3D9 overlay, written against a trait so the lost/reset/cleanup logic is testable offline with a mock.
//! Design rules (compatibility with SkipIntro's presenter and other rendering mods): the overlay never owns the device, never calls
//! Reset/Present itself, creates no resource that survives a reset (everything default-pool is released in `on_lost`), saves and restores
//! the full device state around its own draws through a state block, and on ANY error disables itself for a cool-down instead of retrying.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Coop { Ok, Lost, NotReset }
pub trait Gfx {
    fn test_coop(&mut self) -> Coop;
    /// Create the state block and any other default-pool resource. Err = could not.
    fn create_resources(&mut self) -> Result<(), ()>;
    fn release_resources(&mut self);
    /// Capture device state, set overlay state. Err => nothing was changed (or `end` must still be callable).
    fn begin(&mut self) -> Result<(), ()>;
    fn draw_quad(&mut self, x: f32, y: f32, w: f32, h: f32, argb: u32) -> Result<(), ()>;
    fn draw_tri(&mut self, _p: [[f32; 2]; 3], _argb: u32) -> Result<(), ()> { Ok(()) }
    /// MoreSlots: textured quad (texture handle `tex`, colour/alpha `argb` modulates the texture)
    fn draw_tex(&mut self, _tex: usize, _q: &Quad) -> Result<(), ()> { Ok(()) }
    /// Restore the captured state. Always called after a successful `begin`.
    fn end(&mut self);
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State { Uninit, Ready, Lost, Cooldown(u32), Closed }
pub const COOLDOWN_FRAMES: u32 = 300;
pub struct Overlay { pub state: State, pub failures: u32 }
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quad { pub x: f32, pub y: f32, pub w: f32, pub h: f32, pub argb: u32 }
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Prim { Quad(Quad), Tri([[f32; 2]; 3], u32), Tex(usize, Quad) }
impl Overlay {
    pub fn new() -> Self { Overlay { state: State::Uninit, failures: 0 } }
    /// Called once per presented frame from the host's chain point. Returns the number of quads drawn.
    pub fn frame<G: Gfx>(&mut self, g: &mut G, quads: &[Quad]) -> usize {
        let p: Vec<Prim> = quads.iter().map(|q| Prim::Quad(*q)).collect(); self.frame_prims(g, &p)
    }
    pub fn frame_prims<G: Gfx>(&mut self, g: &mut G, quads: &[Prim]) -> usize {
        match self.state {
            State::Closed => return 0,
            State::Cooldown(n) => { self.state = if n <= 1 { State::Uninit } else { State::Cooldown(n - 1) }; return 0; }
            _ => {}
        }
        match g.test_coop() {
            Coop::Ok => {}
            Coop::Lost | Coop::NotReset => {
                if self.state == State::Ready { g.release_resources(); }
                self.state = State::Lost; return 0;
            }
        }
        if matches!(self.state, State::Uninit | State::Lost) {
            if g.create_resources().is_err() { g.release_resources(); return self.fail(); }
            self.state = State::Ready;
        }
        if quads.is_empty() { return 0; }
        if g.begin().is_err() { return self.fail_release(g); }
        let mut n = 0; let mut ok = true;
        for q in quads { let r = match q { Prim::Quad(q) => g.draw_quad(q.x, q.y, q.w, q.h, q.argb), Prim::Tri(p, c) => g.draw_tri(*p, *c), Prim::Tex(t, q) => g.draw_tex(*t, q) }; if r.is_ok() { n += 1 } else { ok = false; break } }
        g.end();
        if !ok { self.fail_release(g); }
        n
    }
    fn fail(&mut self) -> usize { self.failures += 1; self.state = State::Cooldown(COOLDOWN_FRAMES); 0 }
    fn fail_release<G: Gfx>(&mut self, g: &mut G) -> usize { g.release_resources(); self.fail() }
    /// Idempotent. Releases everything exactly once and stays closed.
    pub fn shutdown<G: Gfx>(&mut self, g: &mut G) { if self.state != State::Closed { g.release_resources(); self.state = State::Closed; } }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[derive(Default)]
    struct Mock { coop: Option<Coop>, fail_create: bool, fail_begin: bool, fail_draw_at: Option<u32>,
        live: i32, creates: u32, releases: u32, begins: u32, ends: u32, draws: u32 }
    impl Gfx for Mock {
        fn test_coop(&mut self) -> Coop { self.coop.unwrap_or(Coop::Ok) }
        fn create_resources(&mut self) -> Result<(), ()> { if self.fail_create { return Err(()) } self.live += 1; self.creates += 1; Ok(()) }
        fn release_resources(&mut self) { if self.live > 0 { self.live -= 1; } self.releases += 1; }
        fn begin(&mut self) -> Result<(), ()> { if self.fail_begin { return Err(()) } self.begins += 1; Ok(()) }
        fn draw_quad(&mut self, _: f32, _: f32, _: f32, _: f32, _: u32) -> Result<(), ()> {
            self.draws += 1; if self.fail_draw_at == Some(self.draws) { Err(()) } else { Ok(()) } }
        fn end(&mut self) { self.ends += 1; }
    }
    fn q(n: usize) -> Vec<Quad> { (0..n).map(|i| Quad { x: i as f32, y: 0.0, w: 1.0, h: 1.0, argb: 0xffffffff }).collect() }
    #[test] fn draws_and_balances_begin_end() {
        let (mut o, mut g) = (Overlay::new(), Mock::default());
        assert_eq!(o.frame(&mut g, &q(3)), 3); assert_eq!((g.begins, g.ends, g.live), (1, 1, 1));
    }
    #[test] fn nothing_is_drawn_or_created_while_lost_and_resources_are_released_once() {
        let (mut o, mut g) = (Overlay::new(), Mock::default());
        o.frame(&mut g, &q(1)); g.coop = Some(Coop::Lost);
        for _ in 0..50 { assert_eq!(o.frame(&mut g, &q(2)), 0); }
        assert_eq!((g.live, g.releases, g.draws), (0, 1, 1), "default-pool resources must be gone before the host calls Reset");
        g.coop = Some(Coop::NotReset); o.frame(&mut g, &q(1)); assert_eq!(g.releases, 1);
    }
    #[test] fn recovers_after_reset_with_fresh_resources() {
        let (mut o, mut g) = (Overlay::new(), Mock::default());
        o.frame(&mut g, &q(1)); g.coop = Some(Coop::Lost); o.frame(&mut g, &q(1)); g.coop = None;
        assert_eq!(o.frame(&mut g, &q(2)), 2); assert_eq!((g.creates, g.live), (2, 1));
    }
    #[test] fn a_thousand_lost_reset_cycles_do_not_leak() {
        let (mut o, mut g) = (Overlay::new(), Mock::default());
        for i in 0..1000 { g.coop = if i % 2 == 0 { Some(Coop::Lost) } else { None }; o.frame(&mut g, &q(1)); if i % 7 == 0 { g.coop = Some(Coop::NotReset); o.frame(&mut g, &q(1)); } }
        g.coop = None; o.frame(&mut g, &q(1)); o.shutdown(&mut g);
        assert_eq!(g.live, 0, "creates {} releases {}", g.creates, g.releases);
    }
    #[test] fn create_failure_cools_down_instead_of_retrying_every_frame() {
        let (mut o, mut g) = (Overlay::new(), Mock { fail_create: true, ..Default::default() });
        for _ in 0..(COOLDOWN_FRAMES + 5) { o.frame(&mut g, &q(1)); }
        assert!(g.releases <= 3 && o.failures <= 2, "failures {} releases {}", o.failures, g.releases);
    }
    #[test] fn mid_draw_error_still_restores_state_and_releases() {
        let (mut o, mut g) = (Overlay::new(), Mock { fail_draw_at: Some(2), ..Default::default() });
        assert_eq!(o.frame(&mut g, &q(4)), 1); assert_eq!(g.ends, g.begins); assert_eq!(g.live, 0); assert!(matches!(o.state, State::Cooldown(_)));
    }
    #[test] fn begin_failure_does_not_call_end() {
        let (mut o, mut g) = (Overlay::new(), Mock { fail_begin: true, ..Default::default() });
        o.frame(&mut g, &q(1)); assert_eq!((g.begins, g.ends, g.live), (0, 0, 0));
    }
    #[test] fn shutdown_is_idempotent_and_final() {
        let (mut o, mut g) = (Overlay::new(), Mock::default());
        o.frame(&mut g, &q(1)); o.shutdown(&mut g); o.shutdown(&mut g);
        assert_eq!((g.releases, g.live), (1, 0)); assert_eq!(o.frame(&mut g, &q(1)), 0); assert_eq!(g.draws, 1);
    }
    #[test] fn no_quads_means_no_state_change_cost() {
        let (mut o, mut g) = (Overlay::new(), Mock::default());
        o.frame(&mut g, &[]); assert_eq!((g.begins, g.ends), (0, 0));
    }
}
