use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::sync::atomic::{AtomicU64, Ordering};

static STATE: AtomicU64 = AtomicU64::new(0);

fn next_u64() -> u64 {
    let mut current = STATE.load(Ordering::Relaxed);
    if current == 0 {
        let mut hasher = RandomState::new().build_hasher();
        hasher.write_u8(1);
        current = hasher.finish() | 1;
    }
    current ^= current << 13;
    current ^= current >> 7;
    current ^= current << 17;
    STATE.store(current, Ordering::Relaxed);
    current
}

pub(crate) fn random_int(min: i64, max: i64) -> i64 {
    if max <= min {
        return min;
    }

    let span = (max - min).cast_unsigned() + 1;

    min + (next_u64() % span).cast_signed()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stays_within_bounds() {
        for _ in 0..1000 {
            let value = random_int(-5, 5);
            assert!((-5..=5).contains(&value));
        }
        assert_eq!(random_int(3, 3), 3);
    }
}
