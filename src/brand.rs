//! The product tagline shown beside the title in the Settings window.

use rand::RngExt;

/// Shown in English only, never translated.
const TAGLINES: &[&str] = &[
    "Where we're going, we don't need reminders.",
    "Great Scott! You're late.",
    "Great Scott! You've got a meeting.",
    "Back to the meeting.",
    "Time travel is hard. Being on time isn't.",
    "Save the clock tower. And your schedule.",
    "Think, McFly! You've got a meeting.",
    "You don't need a DeLorean to be on time.",
    "Don't make your past self regret it.",
    "The future is now. Literally.",
    "1.21 gigawatts of punctuality.",
    "Never be late in any timeline.",
    "Your future self says thanks.",
    "Great Scott! Look at the time!",
    "This is heavy. Your meeting starts now.",
    "Nobody calls me late.",
    "Your future hasn't been written yet. But your calendar has.",
    "If my calculations are correct, you're about to be late.",
    "When this baby hits 88 mph, you'll still have to join that meeting.",
    "The clock tower can wait. Your meeting can't.",
];

/// A random tagline different from `current`.
pub fn pick(current: &str) -> &'static str {
    let mut rng = rand::rng();
    loop {
        let t = TAGLINES[rng.random_range(0..TAGLINES.len())];
        if t != current {
            return t;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pick_never_repeats_the_current_line() {
        let mut cur = pick("");
        for _ in 0..200 {
            let next = pick(cur);
            assert_ne!(next, cur);
            cur = next;
        }
    }
}
