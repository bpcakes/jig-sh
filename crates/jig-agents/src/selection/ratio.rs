// Keep balances and reset intervals separate until after applying the plan
// and launch factors. A balance is 100 - used_percent in [0, 100]. Scaling
// by 2^48 exactly represents even the smallest difference near exhaustion.
#[derive(Clone, Copy, Debug)]
pub(super) struct Ratio {
    balance: u128,
    seconds: u128,
}

impl Ratio {
    const SCALE: f64 = (1_u64 << 48) as f64;

    pub(super) fn new(remaining: f64, seconds: i64) -> Self {
        Self {
            balance: (remaining * Self::SCALE) as u128,
            seconds: seconds as u128,
        }
    }

    pub(super) fn adjusted(self, weight: u32, recent: usize) -> Self {
        Self {
            balance: self.balance * u128::from(weight),
            seconds: self.seconds * (1 + recent as u128),
        }
    }

    pub(super) fn hourly(self) -> f64 {
        (self.balance * 3600) as f64 / self.seconds as f64 / Self::SCALE
    }

    pub(super) fn cmp(self, other: Self) -> std::cmp::Ordering {
        // Compare exact cross-products, including the high word for large
        // configured weights and reservation counts.
        let product = |a: u128, b| {
            let (low, high) = a.carrying_mul(b, 0);
            (high, low)
        };
        product(self.balance, other.seconds).cmp(&product(other.balance, self.seconds))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn large_weights_and_launch_counts_do_not_overflow() {
        let a = Ratio::new(100.0, 604800).adjusted(u32::MAX, usize::MAX);
        let b = Ratio::new(50.0, 302400).adjusted(u32::MAX, usize::MAX);
        assert!(a.cmp(b).is_eq());
        assert!(
            a.cmp(Ratio::new(49.0, 302400).adjusted(u32::MAX, usize::MAX))
                .is_gt()
        );
    }
}
