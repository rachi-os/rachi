//! The plain model behind `Probe`: no Qt in here, so `cargo test` covers it alone.

#[derive(Debug, Default, PartialEq, Eq)]
pub struct ProbeModel {
    pub value: i32,
}

impl ProbeModel {
    /// Adds `step` to the value and returns the new value.
    pub fn bump(&mut self, step: i32) -> i32 {
        self.value = self.value.saturating_add(step);
        self.value
    }
}

#[cfg(test)]
mod tests {
    use super::ProbeModel;

    #[test]
    fn bump_adds_the_step() {
        let mut model = ProbeModel { value: 40 };
        assert_eq!(model.bump(2), 42);
        assert_eq!(model.value, 42);
    }

    #[test]
    fn bump_saturates_instead_of_overflowing() {
        let mut model = ProbeModel { value: i32::MAX };
        assert_eq!(model.bump(1), i32::MAX);
    }
}
