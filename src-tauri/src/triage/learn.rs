//! A small logistic model over words in the subject, trained only by your corrections.

use super::Input;
use crate::model::Group;

const SLOTS: usize = 4096;
/// The model can nudge a verdict but not decide it alone.
const REACH: f32 = 3.0;

pub struct Learner {
    weights: Vec<f32>,
}

impl Default for Learner {
    fn default() -> Self {
        Self { weights: vec![0.0; SLOTS] }
    }
}

impl Learner {
    pub fn from_bytes(bytes: &[u8]) -> Self {
        let weights: Vec<f32> = bytes.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect();
        if weights.len() == SLOTS { Self { weights } } else { Self::default() }
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        self.weights.iter().flat_map(|w| w.to_le_bytes()).collect()
    }

    /// Between -1.5 and 1.5. Zero until something relevant has been taught.
    pub fn opinion(&self, m: &Input) -> f32 {
        (self.predict(&features(m)) - 0.5) * REACH
    }

    pub fn teach(&mut self, m: &Input, group: Group) {
        let target = match group {
            Group::Important => 1.0,
            Group::Normal => 0.6,
            Group::Low => 0.25,
            Group::Suggested => 0.0,
        };
        let f = features(m);
        let step = 0.6 * (target - self.predict(&f)) / (f.len() as f32).sqrt();
        for i in f {
            self.weights[i] = (self.weights[i] * 0.999 + step).clamp(-3.0, 3.0);
        }
    }

    fn predict(&self, features: &[usize]) -> f32 {
        let sum: f32 = features.iter().map(|&i| self.weights[i]).sum();
        1.0 / (1.0 + (-sum / (features.len() as f32).sqrt()).exp())
    }
}

fn features(m: &Input) -> Vec<usize> {
    let mut out: Vec<usize> = m
        .subject
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.chars().count() > 2 && !w.chars().all(|c| c.is_ascii_digit()))
        .take(20)
        .map(|w| slot(&w.to_lowercase()))
        .collect();
    if let Some((_, domain)) = m.from.email.rsplit_once('@') {
        out.push(slot(&format!("@{}", domain.to_lowercase())));
    }
    if !m.signals.category.is_empty() {
        out.push(slot(&format!("#{}", m.signals.category)));
    }
    out.sort_unstable();
    out.dedup();
    if out.is_empty() {
        out.push(0);
    }
    out
}

/// FNV-1a, so that saved weights keep their meaning between versions.
fn slot(word: &str) -> usize {
    let mut h: u32 = 0x811c9dc5;
    for b in word.bytes() {
        h = (h ^ b as u32).wrapping_mul(0x01000193);
    }
    h as usize % SLOTS
}
