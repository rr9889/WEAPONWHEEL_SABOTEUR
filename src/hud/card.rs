//! The weapon card: one parchment card (the game's dialog_paper_AB) in the top-right corner showing the HUD icon of the gun that key 5
//! selects. Appears on a press (150 ms fade), the icon slides/cross-fades to the next selection (180 ms), fades out (300 ms) 2 s after the
//! last press. Pure timing + layout here (unit-tested); textures and drawing live in hud/mod.rs.
use super::overlay::Quad;

pub const FADE_IN_MS: u64 = 150;
pub const SWAP_MS: u64 = 180;
pub const HOLD_MS: u64 = 2000;
pub const FADE_OUT_MS: u64 = 300;

pub const PAPER: &str = "dialog_paper_AB";
pub const INK: &str = "shr_ammo_underscoreink_AB";

/// weapon template hash (blueprint+0x1c = pandemic_hash(template name)) -> the game's HUD icon texture
pub fn icon_for(hash: u32) -> Option<&'static str> {
    Some(match hash {
        0x9ed865ed | 0xe0488686 => "shr_weapon_mp40_AB",                // WP_MG_MP40, _Stock
        0xf6ce6319 => "shr_weapon_mp44_AB",                             // WP_MG_MP44
        0x1d448e56 => "shr_weapon_mp60_AB",                             // WP_MG_TerrorSquad
        0xa4fdf312 | 0x47b6aa4c => "shr_weapon_sten_AB",                // WP_MG_Sten, _Silencer
        0xbf5f6c6a => "shr_weapon_thompson_AB",                         // WP_MG_Thompson
        0x3fa22967 => "shr_weapon_thompson_mag_AB",                     // WP_MG_Thompson_ExtMag
        0x1055fb93 => "shr_weapon_shotgun_AB",                          // WP_SH_12GaugePump
        0x6d2f93c6 | 0x42a3b823 => "shr_weapon_shotgunhunter_AB",       // WP_SH_12GaugeDouble, BirdHuntWeapon
        0x1676aa66 => "shr_weapon_sawed-off_AB",                        // WP_SH_12GaugeDouble_SawedOff
        0x3a72720b => "shr_weapon_shotgun_terrorsquad_AB",              // WP_SH_TerrorSquad
        0x13253c90 | 0x9c8f2739 => "shr_weapon_mauser_AB",              // WP_PS_Mauser, _ExtMag
        0xc6278677 => "shr_weapon_walther_silencer_AB",                 // WP_PS_WaltherPPK_Silencer
        0xf076d653 => "shr_weapon_waltherppk_AB",                       // WP_PS_WaltherPPK
        0xfd9a6de0 => "shr_weapon_luger_AB",                            // WP_PS_Luger
        0x7a29ca6f | 0x92a3a270 => "shr_weapon_dierker_AB",             // WP_PS_DierkerGun, _CIN
        0x4876e5ca => "shr_weapon_magnum_AB",                           // WP_PS_MAS_Revolver
        0x00cefdef => "shr_weapon_hunting_rifle_AB",                    // WP_RF_Hunting
        0xfb775a00 | 0x94e35125 | 0xc2b982f9 | 0xd866d6ea => "shr_weapon_gewher_AB", // WP_RF_Gewehr(+Scope, +Silencer), LeeEnfield_Scope
        0x6d022344 | 0x53733e81 => "shr_weapon_karbine_AB",             // WP_RF_Karbine, _Scope
        0x9da7f4e6 | 0xea06d950 | 0xb4c4d03f => "shr_weapon_flamethrower_AB",
        0xfde51d80 | 0x46ec280c => "shr_weapon_panzershrek_AB",        // WP_RPG_Panzershrek, UBer
        0xde485604 | 0x2f6ebc22 => "shr_weapon_bazooka_AB",            // WP_RPG_Panzerfaust (+A1M4)
        0x5d951305 => "shr_weapon_grenade_AB",                          // WP_GR_StickGrenade
        0x2099d58f => "shr_icon_rdx_explosive_AB",
        0xb6934881 | 0x66140b49 => "shr_icon_rdx_detonator_AB",
        0x18a88794 => "shr_icon_short_fuse_AB",
        0xf0ffe638 => "shr_icon_long_fuse_AB",
        0xdc72cc4f => "shr_weapon_molotov_AB",
        0xd48c7d34 => "shr_weapon_luger_AB",
        0xd0459a41 => "shr_weapon_karbine_AB",
        0xfa8fba6d => "shr_weapon_shotgun_AB",
        0x99e9a3e2 | 0xec6b5f55 => "shr_weapon_mp60_AB",
        0xf1a32e51 => "shr_weapon_bazooka_AB",
        _ => return None,
    })
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Card {
    pub cur: Option<&'static str>,
    pub prev: Option<&'static str>,
    pub appear: u64,
    pub changed: u64,
    pub last: u64,
    pub shown: bool,
}

impl Card {
    pub fn visible_at(&self, now: u64) -> bool {
        self.shown && now < self.last + HOLD_MS + FADE_OUT_MS
    }
    /// key 5 selected a gun whose icon is `icon`
    pub fn press(&mut self, now: u64, icon: Option<&'static str>) {
        if !self.visible_at(now) {
            *self = Card { cur: icon, prev: None, appear: now, changed: now.saturating_sub(SWAP_MS), last: now, shown: true };
            return;
        }
        if icon != self.cur {
            self.prev = self.cur;
            self.cur = icon;
            self.changed = now;
        }
        self.last = now;
    }
    /// (card alpha, swap progress 0..1)
    pub fn state(&self, now: u64) -> (f32, f32) {
        if !self.visible_at(now) {
            return (0.0, 1.0);
        }
        let fin = ((now - self.appear) as f32 / FADE_IN_MS as f32).min(1.0);
        let hold_end = self.last + HOLD_MS;
        let fout = if now <= hold_end { 1.0 } else { 1.0 - (now - hold_end) as f32 / FADE_OUT_MS as f32 };
        let t = ((now.saturating_sub(self.changed)) as f32 / SWAP_MS as f32).min(1.0);
        (ease(fin.min(fout).clamp(0.0, 1.0)), ease(t))
    }
}

fn ease(t: f32) -> f32 {
    t * t * (3.0 - 2.0 * t)
}

fn argb(alpha: f32) -> u32 {
    ((alpha.clamp(0.0, 1.0) * 255.0 + 0.5) as u32) << 24 | 0x00ff_ffff
}

/// texture name + quad, back to front. `size(name)` gives a texture's pixel size (None = not loaded: skipped).
/// Anchor: card's right edge at `right`*w, top at `top`*h; card height = `height`*h, width = 2 * height (the paper is 512x256).
pub fn layout(c: &Card, now: u64, w: f32, h: f32, right: f32, top: f32, height: f32, size: &dyn Fn(&str) -> Option<(f32, f32)>) -> Vec<(&'static str, Quad)> {
    let (a, t) = c.state(now);
    let mut out = Vec::new();
    if a <= 0.0 {
        return out;
    }
    let ch = (height * h).round();
    let cw = 2.0 * ch;
    let x0 = (right * w - cw).round();
    let y0 = (top * h).round();
    if size(PAPER).is_some() {
        out.push((PAPER, Quad { x: x0, y: y0, w: cw, h: ch, argb: argb(a) }));
    }
    // icon box: inner 72% x 46% of the card, a little above centre; the ink stroke sits under it
    let (bx, by, bw, bh) = (x0 + cw * 0.14, y0 + ch * 0.17, cw * 0.72, ch * 0.46);
    if size(INK).is_some() {
        let iw = cw * 0.62;
        out.push((INK, Quad { x: (x0 + (cw - iw) / 2.0).round(), y: (y0 + ch * 0.62).round(), w: iw.round(), h: (iw / 4.0).round(), argb: argb(a * 0.85) }));
    }
    let dx = cw * 0.08;
    let mut icon = |name: Option<&'static str>, alpha: f32, shift: f32| {
        let Some(n) = name else { return };
        let Some((tw, th)) = size(n) else { return };
        if alpha <= 0.0 {
            return;
        }
        let s = (bw / tw).min(bh / th);
        let (iw, ih) = (tw * s, th * s);
        out.push((n, Quad { x: (bx + (bw - iw) / 2.0 + shift).round(), y: (by + (bh - ih) / 2.0).round(), w: iw.round(), h: ih.round(), argb: argb(alpha) }));
    };
    if t < 1.0 {
        icon(c.prev, a * (1.0 - t), -dx * t);
    }
    icon(c.cur, a * t, dx * (1.0 - t));
    out
}
