//! COM callbacks shared with DevMenu and external overlays. Only the worker
//! installs hooks. A published trampoline always forwards to the same address,
//! even if another overlay retained it while replacing the vtable entry.
use super::{rd_u32, AtomicUsize, SeqCst, VirtualProtect};

pub const N: usize = 12;
macro_rules! callbacks {
    ($f:ident) => {
        [
            $f::<0>, $f::<1>, $f::<2>, $f::<3>, $f::<4>, $f::<5>, $f::<6>, $f::<7>, $f::<8>,
            $f::<9>, $f::<10>, $f::<11>,
        ]
    };
}
pub(crate) use callbacks;

pub struct Chain {
    next: [AtomicUsize; N],
    hits: [AtomicUsize; N],
}
impl Chain {
    pub const fn new() -> Self {
        Self {
            next: [const { AtomicUsize::new(0) }; N],
            hits: [const { AtomicUsize::new(0) }; N],
        }
    }
    pub fn forward(&self, i: usize) -> usize {
        self.hits[i].fetch_add(1, SeqCst);
        self.next[i].load(SeqCst)
    }
}

// Observe a new owner over two full watchdog periods. A forwarding overlay
// can sit above us indefinitely. Never install over a working chain.
#[derive(Default)]
pub struct Watch {
    link: Option<usize>,
    hits: usize,
    candidate: usize,
    quiet: u8,
}
impl Watch {
    pub fn linked(&self) -> bool {
        self.link.is_some()
    }

    pub fn refresh(
        &mut self,
        table: usize,
        slot: usize,
        chain: &Chain,
        hooks: [usize; N],
        live: bool,
    ) -> Result<bool, &'static str> {
        let addr = table.checked_add(slot * 4).ok_or("invalid table")?;
        if table == 0 || addr % 4 != 0 {
            return Err("invalid vtable");
        }
        let cur = rd_u32(addr).filter(|v| *v != 0).ok_or("unavailable slot")? as usize;
        if let Some(i) = hooks.iter().position(|&h| h == cur) {
            self.link = Some(i);
            self.hits = chain.hits[i].load(SeqCst);
            self.quiet = 0;
            return Ok(false);
        }
        if let Some(i) = self.link {
            let hits = chain.hits[i].load(SeqCst);
            if !live || hits != self.hits || self.candidate != cur {
                self.hits = hits;
                self.candidate = cur;
                self.quiet = 0;
                return Ok(false);
            }
            self.quiet = self.quiet.saturating_add(1);
            if self.quiet < 2 {
                return Ok(false);
            }
        }
        let i = chain
            .next
            .iter()
            .position(|p| p.load(SeqCst) == cur)
            .or_else(|| chain.next.iter().position(|p| p.load(SeqCst) == 0))
            .ok_or("too many distinct overlay callbacks")?;
        let ptr = addr as *mut AtomicUsize;
        unsafe {
            let mut protection = 0;
            if VirtualProtect(ptr.cast(), 4, 4, &mut protection) == 0 {
                return Err("vtable temporarily inaccessible");
            }
            chain.next[i].store(cur, SeqCst);
            let installed = (*ptr)
                .compare_exchange(cur, hooks[i], SeqCst, SeqCst)
                .is_ok();
            let mut tmp = 0;
            VirtualProtect(ptr.cast(), 4, protection, &mut tmp);
            if !installed {
                return Ok(false);
            }
        }
        self.link = Some(i);
        self.hits = chain.hits[i].load(SeqCst);
        self.quiet = 0;
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restore_same_table_and_leave_forwarding_overlays_in_place() {
        let chain = Chain::new();
        let mut watch = Watch::default();
        let hooks = std::array::from_fn(|i| 0x10000 + i);
        let slot = AtomicUsize::new(0x1234);
        let vt = &slot as *const _ as usize;
        let poll = |w: &mut Watch, live| w.refresh(vt, 0, &chain, hooks, live).unwrap();
        assert!(poll(&mut watch, true));
        for _ in 0..100 {
            assert_eq!(slot.load(SeqCst), hooks[0]);
            slot.store(0x5678, SeqCst);
            for _ in 0..4 {
                assert_eq!(chain.forward(0), 0x1234);
                assert!(!poll(&mut watch, true));
            }
            for _ in 0..4 {
                assert!(!poll(&mut watch, false));
            }
            assert!(!poll(&mut watch, true));
            assert!(poll(&mut watch, true));
            assert_eq!(slot.load(SeqCst), hooks[1]);
            assert_eq!(chain.forward(1), 0x5678);
            assert_eq!(chain.forward(0), 0x1234);
            slot.store(0x1234, SeqCst);
            for _ in 0..3 {
                poll(&mut watch, true);
            }
        }
        assert_eq!(slot.load(SeqCst), hooks[0]);
    }
}
