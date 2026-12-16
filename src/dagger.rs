//! Observe the GOG WSAnimateSubstate before sending a hit to SABSE.
//! Player offsets follow BODYDRAG_ZSABOTEUR/AGENT_MOVE_NOTES.md.
use super::*;
extern "C" {
    fn dagger_input(active: i32) -> i32;
}
const ACTION: &str = "SABSE/wheel_attack.req";
const GROUND: u32 = 0;
const ANIMATE: u32 = 2;
const MELEE: u32 = 9;

pub(super) struct Swing {
    kind: char,
    start: u64,
    seen: Option<u64>,
    id: u32,
    item: usize,
    hit: bool,
    confirmed: bool,
    redrawn: bool,
    step: Option<Step>,
}
impl Drop for Swing {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(game_file(ACTION));
    }
}
impl Swing {
    fn send(&self, phase: char) -> bool {
        std::fs::write(
            game_file(ACTION),
            format!("{}-{}-{}", self.start, self.kind, phase),
        )
        .is_ok()
    }
    unsafe fn same(&self, inv: usize, slot: usize) -> bool {
        entry_item(inv, slot) == Some(self.item)
            && entry_addr(inv, slot).is_some_and(|a| r32(a) == self.id)
    }
    unsafe fn advance(&mut self, inv: usize, now: u64, state: u32) -> bool {
        let age = now.saturating_sub(self.start);
        let held = self.same(inv, 0);
        let slot = layout().melee_slot();
        if age > 2100 || (!held && (entry_item(inv, 0).is_some() || !self.same(inv, slot))) {
            return false;
        }
        // Sequence IDs from the installed pack and contact delay in ms.
        let (expected, contact) = match self.kind {
            'A' => (0xc03b7153, 210),
            'B' => (0x27f832f9, 360),
            _ => (0x6c97e7b2, 340),
        };
        let req = (state == ANIMATE)
            .then(|| animation(inv - HUMAN_INV, expected))
            .flatten();
        let playing = req.is_some();
        if self.seen.is_none() && held && self.kind != 'E' {
            if let Some(request) = req {
                self.step = Step::start(inv - HUMAN_INV, request, self.kind, now);
            }
        }
        if !held || !playing {
            self.step = None;
        }
        if let Some(req) = req {
            // Only the matching player request. No changes to shared animation assets.
            // 0x5399e3 checks horizontal and vertical translation every frame.
            for off in [0x7d, 0x84, 0x85] {
                if rd_u32(req + off).is_some_and(|v| v & 255 == 1) {
                    core::ptr::write((req + off) as *mut u8, 0);
                }
            }
        }
        if playing {
            let began = *self.seen.get_or_insert_with(|| {
                log(&format!(
                    "wheel: dagger playing {expected:08x}, held={held}"
                ));
                now
            });
            if !self.hit && held && now.saturating_sub(began) >= contact {
                self.hit = self.send('H');
                if self.hit {
                    log("wheel: dagger contact frame");
                }
            }
        } else if self.seen.is_some() {
            if held {
                log("wheel: dagger finished in hand");
                return false;
            }
        } else if age > 400 {
            log(&format!(
                "wheel: dagger sequence unconfirmed, state={state} held={held}"
            ));
            return false;
        }
        // Only reclaim the original item if its own animation cleared the hand.
        if !held
            && !self.redrawn
            && self.seen.is_some()
            && is_idle(inv)
            && (playing || matches!(state, GROUND | MELEE))
        {
            let last = r32(inv + 0x10);
            take_out(inv, slot);
            w32(inv + 0x10, last);
            self.redrawn = true;
            log("wheel: recovering dagger from animation stow");
        }
        playing || matches!(state, GROUND | MELEE | ANIMATE)
    }
}
fn animation(human: usize, expected: u32) -> Option<usize> {
    let state = rd_u32(human + 0x1238).filter(|p| *p != 0)? as usize;
    let request = rd_u32(state + 0x18).filter(|p| *p != 0)? as usize;
    (rd_u32(request + 0x18)? == expected).then_some(request)
}

pub(super) unsafe fn tick(st: &mut State, inv: usize, now: u64, valid: bool, edge: u8) {
    if !valid || !RESTORE.load(SeqCst) || !layout().melee {
        st.focus.update(false, now);
        dagger_input(0);
        st.swing = None;
        return;
    }
    let item =
        entry_item(inv, 0).filter(|it| r32(*it) == MELEE_VTABLE && item_hash(*it) == Some(DAGGER));
    if item.is_none() && st.swing.is_none() {
        st.focus.update(false, now);
        dagger_input(0);
        return;
    }
    let state = r32(inv - HUMAN_INV + 0x123c);
    let armed = item.is_some() && matches!(state, GROUND | MELEE | ANIMATE);
    st.focus.update(armed && GetAsyncKeyState(2) < 0, now);
    let buttons = edge | dagger_input(armed as i32) as u8;
    if let Some(swing) = &mut st.swing {
        if swing.hit && !swing.confirmed {
            if let Ok(msg) = std::fs::read_to_string(game_file(ACTION)) {
                if msg == format!("{}-{}-D", swing.start, swing.kind) {
                    swing.confirmed = true;
                    st.focus.impact = Some(now);
                    log("wheel: dagger damage confirmed");
                }
            }
        }
        if swing.advance(inv, now, state) {
            return;
        }
        st.swing = None;
    }
    if buttons == 0 || !matches!(state, GROUND | MELEE) {
        return;
    }
    let Some(item) = item else { return };
    let kind = if buttons & 1 != 0 {
        'E'
    } else {
        st.alternate = !st.alternate;
        if st.alternate {
            'A'
        } else {
            'B'
        }
    };
    let Some(addr) = entry_addr(inv, 0) else {
        return;
    };
    let swing = Swing {
        kind,
        start: now,
        seen: None,
        id: r32(addr),
        item,
        hit: false,
        confirmed: false,
        redrawn: false,
        step: None,
    };
    if swing.send('S') {
        log(&format!("wheel: dagger action {kind}"));
        st.swing = Some(swing);
    }
}

const AIM: &str = "SABSE/wheel_aim.req";
#[derive(Default)]
pub(super) struct Focus {
    active: bool,
    next: u64,
    impact: Option<u64>,
}
extern "C" {
    fn paint_focus(dev: Handle, w: u32, h: u32, aimed: i32, age: i32);
}
impl Focus {
    fn update(&mut self, held: bool, now: u64) {
        if self.active != held {
            self.active = held;
            self.next = 0;
            log(if held {
                "wheel: dagger focus on"
            } else {
                "wheel: dagger focus off"
            });
            if !held {
                let _ = std::fs::remove_file(game_file(AIM));
            }
        }
        if !held || now < self.next {
            return;
        }
        self.next = now + 40;
        // Active WSGameCamera position, as in BodyDrag v9. Lua turns the actor.
        if let Some(cam) =
            rd_u32(0x1321b74).filter(|p| *p != 0 && rd_u32(0x1321b78).unwrap_or(0) > 0)
        {
            let coord = |off: usize| {
                rd_u32(cam as usize + off)
                    .map(f32::from_bits)
                    .filter(|x| x.abs() < 100000.)
            };
            if let (Some(x), Some(z)) = (coord(0xa0), coord(0xa8)) {
                let _ = std::fs::write(game_file(AIM), format!("{now} {x:.4} {z:.4}"));
            }
        }
    }
    pub(super) unsafe fn draw(&self, dev: Handle, now: u64) {
        let age = self
            .impact
            .map(|t| now.saturating_sub(t))
            .unwrap_or(9999)
            .min(9999);
        if !self.active && age >= 420 {
            return;
        }
        let Some((w, h)) = hud::d3d9::backbuffer_size(dev) else {
            return;
        };
        let mut gfx = hud::d3d9::D3d9::new(dev, w, h);
        if gfx.test_coop() != Coop::Ok || gfx.begin().is_err() {
            return;
        }
        paint_focus(dev, w, h, self.active as i32, age as i32);
        gfx.end();
    }
}

// Directory layout from SAVEANDLOAD_ZSABOTEUR/native/src/foes.rs.
// The player AI does not populate Sensory's AI-only perception lists.
// Query on demand from the SABSE game-thread callback, never in Present.
fn nearby_handles(
    root: u32,
    base: u32,
    stride: u32,
    player: u32,
    read: impl Fn(usize) -> Option<u32>,
) -> Option<Vec<u32>> {
    if player == 0 || base == 0 || stride != 20 || root == 0 {
        return None;
    }
    let origin = player.checked_add(0xd78)? as usize;
    let pos = |v: usize| -> Option<[f32; 3]> {
        let f = |off: usize| {
            read(v + off)
                .map(f32::from_bits)
                .filter(|n| n.abs() < 100000.)
        };
        Some([f(24)?, f(28)?, f(32)?])
    };
    if read(origin) != Some(0xfb0924) {
        return None;
    }
    let [x, y, z] = pos(origin)?;
    let mut stack = vec![root];
    let mut seen = std::collections::HashSet::new();
    let mut candidates = Vec::new();
    while let Some(node) = stack.pop() {
        if !seen.insert(node) || seen.len() > 8192 || node.checked_sub(base)? % stride != 0 {
            return None;
        }
        let a = node as usize;
        let children = read(a.checked_add(8)?)?;
        for idx in [children & 65535, children >> 16] {
            if idx != 65535 {
                stack.push(base.checked_add(idx * stride)?);
            }
        }
        let Some(v) = read(a + 4).filter(|&v| (0x10000..0xfffe0000).contains(&v)) else {
            continue;
        };
        let v = v as usize;
        // Live 0.9.3 probe: player fb0924, NPCs f9f57c (49 entries).
        if v == origin || read(v) != Some(0xf9f57c) {
            continue;
        }
        let Some([px, py, pz]) = pos(v) else {
            continue;
        };
        let d = (px - x).powi(2) + (py - y).powi(2) + (pz - z).powi(2);
        // Include witnesses. Lua still checks a separate 2.05 reach at contact.
        if d > 14.0 * 14.0 {
            continue;
        }
        let id = read(a)?;
        if id == 0 || id == u32::MAX || read(v + 4) != Some(id) {
            continue;
        }
        candidates.push((d, id));
    }
    candidates.sort_by(|a, b| a.0.total_cmp(&b.0));
    Some(candidates.into_iter().take(12).map(|(_, id)| id).collect())
}

// Lua 5.1 package.loadlib resolves this export on the existing MoreSlots
// module. Return at most 12 lightuserdata handles (LUA_MINSTACK = 20).
#[no_mangle]
pub unsafe extern "C" fn wheel_nearby(l: Handle) -> i32 {
    if l.is_null() || !RESTORE.load(SeqCst) || !enabled() {
        return 0;
    }
    let scan = || {
        let map = rd_u32(0x1321e38)? as usize;
        let root = rd_u32(map.checked_add(24)?)?;
        nearby_handles(
            root,
            rd_u32(0x150283c)?,
            rd_u32(0x150282c)?,
            rd_u32(PLAYER_GLOBAL)?,
            rd_u32,
        )
    };
    let Some(ids) = scan() else {
        log("wheel: actor directory unavailable");
        return 0;
    };
    let push: unsafe extern "C" fn(Handle, Handle) = core::mem::transmute(0x004019d0usize);
    for id in &ids {
        push(l, *id as usize as Handle);
    }
    ids.len() as i32
}

#[test]
fn directory_filters_self_distant_stale_and_cyclic_entries() {
    let mut mem = std::collections::HashMap::new();
    for i in 0..5usize {
        let node = 0x20000 + i * 20;
        let obj = 0x30000 + i * 0x4000;
        mem.insert(node, 10 + i as u32);
        mem.insert(node + 4, obj as u32);
        mem.insert(
            node + 8,
            if i == 4 {
                u32::MAX
            } else {
                0xffff0001 + i as u32
            },
        );
        mem.insert(obj, if i == 0 { 0xfb0924 } else { 0xf9f57c });
        mem.insert(obj + 4, if i == 2 { 99 } else { 10 + i as u32 });
        mem.insert(obj + 24, [0f32, 2., 1., 19., 0.7][i].to_bits());
        mem.insert(obj + 28, 0);
        mem.insert(obj + 32, 0);
    }
    let check = |m: &std::collections::HashMap<usize, u32>| {
        nearby_handles(0x20000, 0x20000, 20, 0x30000 - 0xd78, |a| {
            m.get(&a).copied()
        })
    };
    assert_eq!(check(&mem), Some(vec![14, 11]));
    mem.insert(0x20008, 0xffff0000);
    assert_eq!(check(&mem), None);
}

// Replace only Animate's idle velocity for a verified Sean swing. Normal
// physics integrates the step. No warp, vertical movement or root-motion flag.
static STEP_CM: AtomicU32 = AtomicU32::new(30);
pub(super) fn configure_step(ini: &str) {
    STEP_CM.store(ini_int(ini, "WheelStepCm", 30).clamp(0, 40) as u32, SeqCst);
}
struct Step {
    request: usize,
    dir: [f32; 2],
    origin: [f32; 2],
    start: u64,
    duration: u64,
    distance: f32,
}
fn step_distance(cm: u32, forward: bool, back: bool) -> f32 {
    if back {
        0.
    } else {
        cm.min(40) as f32 * if forward { 0.02 } else { 0.01 }
    }
}
fn step_speed(distance: f32, ms: u64, duration: u64) -> f32 {
    if ms >= duration {
        return 0.;
    }
    let t = ms as f32 / duration as f32;
    distance * 6000. * t * (1. - t) / duration as f32
}
fn step_pos(h: usize) -> Option<[f32; 2]> {
    let obj = h + 0xd78;
    if rd_u32(obj) != Some(0xfb0924) {
        return None;
    }
    Some([
        f32::from_bits(rd_u32(obj + 24)?),
        f32::from_bits(rd_u32(obj + 32)?),
    ])
}
impl Step {
    unsafe fn start(h: usize, request: usize, kind: char, start: u64) -> Option<Self> {
        let duration = match kind {
            'A' => 230,
            'B' => 315,
            _ => return None,
        };
        let origin = step_pos(h)?;
        let model = rd_u32(h + 0x10cc).filter(|v| *v != 0)? as usize;
        let yaw = f32::from_bits(rd_u32(model + 0x494)?);
        if !yaw.is_finite() {
            return None;
        }
        let distance = step_distance(
            STEP_CM.load(SeqCst),
            GetAsyncKeyState(87) < 0,
            GetAsyncKeyState(83) < 0,
        );
        Some(Self {
            request,
            origin,
            dir: [yaw.sin(), yaw.cos()],
            start,
            duration,
            distance,
        })
    }
}
unsafe fn step_for(motion: usize) -> Option<[f32; 4]> {
    let h = r32(PLAYER_GLOBAL) as usize;
    if h == 0 || h + 0x950 != motion || SUSPENDED.load(SeqCst) {
        return None;
    }
    let st = STATE.try_lock().ok()?;
    if st.inv != h + HUMAN_INV || st.generation != GENERATION.load(SeqCst) {
        return None;
    }
    let step = st.swing.as_ref()?.step.as_ref()?;
    let speed = step_speed(
        step.distance,
        hud::now_ms().saturating_sub(step.start),
        step.duration,
    );
    if speed <= 0. || r32(h + 0x123c) != ANIMATE {
        return None;
    }
    let state = rd_u32(h + 0x1238).filter(|v| *v != 0)? as usize;
    if rd_u32(state + 0x18)? as usize != step.request {
        return None;
    }
    let [x, z] = step_pos(h)?;
    if (x - step.origin[0]).hypot(z - step.origin[1]) >= step.distance {
        return None;
    }
    Some([step.dir[0] * speed, 0., step.dir[1] * speed, 0.])
}
pub(crate) unsafe extern "thiscall" fn step_velocity(
    motion: usize,
    v: *const f32,
    scale: u32,
    force: u32,
) {
    let set: unsafe extern "thiscall" fn(usize, *const f32, u32, u32) =
        core::mem::transmute(0x582990usize);
    if let Some(vel) = step_for(motion) {
        set(motion, vel.as_ptr(), 0, 0);
    } else {
        set(motion, v, scale, force);
    }
}
#[test]
fn short_weight_shift_stops_and_preserves_backpedal() {
    assert_eq!(step_distance(30, true, true), 0.);
    assert_eq!(step_distance(0, true, false), 0.);
    for duration in [230, 315] {
        for (forward, want) in [(false, 0.30f32), (true, 0.60)] {
            let d = step_distance(30, forward, false);
            let integral = (0..duration)
                .map(|ms| step_speed(d, ms, duration))
                .sum::<f32>()
                / 1000.;
            assert!((integral - want).abs() < 0.001);
            assert_eq!(step_speed(d, 0, duration), 0.);
            assert_eq!(step_speed(d, duration + 1, duration), 0.);
        }
    }
}
