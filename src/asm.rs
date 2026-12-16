//! Tiny x86 emitter for the hook stubs: raw bytes plus rel32 jumps/calls to labels or absolute addresses.
use std::collections::HashMap;

pub enum T {
    L(&'static str),
    A(usize),
}

pub struct Asm {
    pub base: usize,
    pub code: Vec<u8>,
    labels: HashMap<&'static str, usize>,
    fix: Vec<(usize, T)>,
}

impl Asm {
    pub fn new(base: usize) -> Asm {
        Asm { base, code: Vec::new(), labels: HashMap::new(), fix: Vec::new() }
    }
    pub fn raw(&mut self, b: &[u8]) -> &mut Self {
        self.code.extend_from_slice(b);
        self
    }
    pub fn imm(&mut self, v: u32) -> &mut Self {
        self.raw(&v.to_le_bytes())
    }
    pub fn label(&mut self, n: &'static str) -> &mut Self {
        assert!(self.labels.insert(n, self.code.len()).is_none(), "duplicate label {}", n);
        self
    }
    fn rel(&mut self, op: &[u8], t: T) -> &mut Self {
        self.code.extend_from_slice(op);
        self.fix.push((self.code.len(), t));
        self.code.extend_from_slice(&[0; 4]);
        self
    }
    pub fn jmp(&mut self, t: T) -> &mut Self {
        self.rel(&[0xE9], t)
    }
    pub fn call(&mut self, t: T) -> &mut Self {
        self.rel(&[0xE8], t)
    }
    /// cc: 0x84 je, 0x85 jne, 0x8C jl, 0x82 jb, 0x86 jbe, 0x87 ja
    pub fn jcc(&mut self, cc: u8, t: T) -> &mut Self {
        self.rel(&[0x0F, cc], t)
    }
    pub fn finish(mut self) -> Vec<u8> {
        for (p, t) in std::mem::take(&mut self.fix) {
            let target = match t {
                T::L(n) => self.base + *self.labels.get(n).unwrap_or_else(|| panic!("label {}", n)),
                T::A(a) => a,
            };
            let r = (target as i64 - (self.base + p + 4) as i64) as i32;
            self.code[p..p + 4].copy_from_slice(&r.to_le_bytes());
        }
        self.code
    }
}

pub const JE: u8 = 0x84;
pub const JNE: u8 = 0x85;
pub const JL: u8 = 0x8C;
pub const JB: u8 = 0x82;
