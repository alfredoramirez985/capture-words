//! Spaced repetition: when to show each phrase again, using SM-2 (the classic Anki scheduler).
//!
//! Everything here is pure: it turns a review state and a grade into the next state. The
//! repository turns `interval_days` into a due date (today + interval, in local time).

use serde::{Deserialize, Serialize};

/// Ease of a phrase never reviewed: each successful review multiplies the interval by it.
pub const START_EASE: f64 = 2.5;
/// Ease never goes below this, so hard phrases still get spaced out a little.
pub const MIN_EASE: f64 = 1.3;
/// Longest wait between two reviews: ten years.
pub const MAX_INTERVAL_DAYS: i64 = 3650;

/// How well the learner remembered the phrase.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grade {
    /// Forgot it: start over, and see it again today.
    Again,
    Hard,
    Good,
    Easy,
}

impl Grade {
    /// In the order of the buttons: 0 Again, 1 Hard, 2 Good, 3 Easy.
    pub const ALL: [Grade; 4] = [Grade::Again, Grade::Hard, Grade::Good, Grade::Easy];

    pub fn from_number(n: u8) -> Result<Grade, String> {
        Grade::ALL
            .get(n as usize)
            .copied()
            .ok_or_else(|| format!("Invalid grade {}: use 0 (Again), 1 (Hard), 2 (Good) or 3 (Easy)", n))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReviewState {
    /// Days until the next review; 0 means it is due again today.
    pub interval_days: i64,
    pub ease: f64,
    /// Successful reviews in a row since it was new or last forgotten.
    pub repetitions: i64,
    /// Times it was forgotten after being learned.
    pub lapses: i64,
}

impl ReviewState {
    /// The state of a phrase that has never been reviewed.
    pub fn new_card() -> ReviewState {
        ReviewState { interval_days: 0, ease: START_EASE, repetitions: 0, lapses: 0 }
    }
}

/// The state after grading a review.
///
/// - Again: back to the start (seen again today), ease −0.20.
/// - First success: Hard and Good wait 1 day, Easy 4 days.
/// - Second success: Good waits 6 days.
/// - After that, Good multiplies the interval by the ease. Hard grows it by 20% (ease −0.15)
///   and Easy by another 30% over Good (ease +0.15).
///
/// A success always waits at least one day more than the last interval, and Hard ≤ Good ≤ Easy.
pub fn next_review(state: ReviewState, grade: Grade) -> ReviewState {
    if grade == Grade::Again {
        return ReviewState {
            interval_days: 0,
            ease: (state.ease - 0.20).max(MIN_EASE),
            repetitions: 0,
            lapses: state.lapses + 1,
        };
    }

    let last = state.interval_days.max(0);
    let interval = if state.repetitions == 0 {
        match grade {
            Grade::Easy => 4,
            _ => 1,
        }
    } else {
        let good = if state.repetitions == 1 { 6 } else { scale(last, state.ease) }.max(last + 1);
        match grade {
            Grade::Hard => scale(last, 1.2).max(last + 1).min(good),
            Grade::Good => good,
            _ => scale(good, 1.3).max(good + 1),
        }
    };
    let ease_change = match grade {
        Grade::Hard => -0.15,
        Grade::Easy => 0.15,
        _ => 0.0,
    };

    ReviewState {
        interval_days: interval.min(MAX_INTERVAL_DAYS),
        ease: (state.ease + ease_change).max(MIN_EASE),
        repetitions: state.repetitions + 1,
        lapses: state.lapses,
    }
}

/// The interval each grade would give, in button order, to show on the buttons.
pub fn preview(state: ReviewState) -> [i64; 4] {
    Grade::ALL.map(|grade| next_review(state, grade).interval_days)
}

fn scale(days: i64, factor: f64) -> i64 {
    (days as f64 * factor).round() as i64
}

#[cfg(test)]
mod tests {
    use super::*;

    fn review(grades: &[Grade]) -> ReviewState {
        grades.iter().fold(ReviewState::new_card(), |state, &g| next_review(state, g))
    }

    #[test]
    fn grades_come_from_button_numbers() {
        assert_eq!(Grade::from_number(0).unwrap(), Grade::Again);
        assert_eq!(Grade::from_number(3).unwrap(), Grade::Easy);
        assert!(Grade::from_number(4).is_err());
    }

    #[test]
    fn good_intervals_grow_1_6_15_then_by_the_ease() {
        use Grade::Good;
        let intervals: Vec<i64> = (1..=5).map(|n| review(&vec![Good; n]).interval_days).collect();
        assert_eq!(intervals, vec![1, 6, 15, 38, 95]);
        assert_eq!(review(&[Good, Good, Good]).ease, START_EASE, "Good keeps the ease");
    }

    #[test]
    fn easy_waits_longer_and_raises_the_ease() {
        let first = review(&[Grade::Easy]);
        assert_eq!(first.interval_days, 4);
        assert!((first.ease - 2.65).abs() < 1e-9);
        assert_eq!(review(&[Grade::Good, Grade::Easy]).interval_days, 8);
    }

    #[test]
    fn hard_grows_slowly_and_lowers_the_ease() {
        let state = review(&[Grade::Good, Grade::Good, Grade::Hard]);
        assert_eq!(state.interval_days, 7, "6 days × 1.2");
        assert!((state.ease - 2.35).abs() < 1e-9);
    }

    #[test]
    fn again_starts_over_today_and_counts_a_lapse() {
        use Grade::*;
        let learned = review(&[Good, Good, Good]);
        let forgot = next_review(learned, Again);
        assert_eq!(forgot.interval_days, 0);
        assert_eq!(forgot.repetitions, 0);
        assert_eq!(forgot.lapses, 1);
        assert!((forgot.ease - 2.3).abs() < 1e-9);
        // Relearning starts again at one day, but with the lower ease from then on.
        assert_eq!(next_review(forgot, Good).interval_days, 1);
    }

    #[test]
    fn ease_never_drops_below_the_minimum() {
        let state = review(&[Grade::Again; 20]);
        assert_eq!(state.ease, MIN_EASE);
        assert_eq!(state.lapses, 20);
        let hard = review(&[Grade::Good, Grade::Good].iter().chain(&[Grade::Hard; 20]).copied().collect::<Vec<_>>());
        assert_eq!(hard.ease, MIN_EASE);
    }

    #[test]
    fn successes_always_wait_longer_than_last_time() {
        // Even at the minimum ease, Hard and Good still move the date forward.
        let mut state = ReviewState { interval_days: 3, ease: MIN_EASE, repetitions: 4, lapses: 2 };
        for grade in [Grade::Hard, Grade::Good, Grade::Hard] {
            let next = next_review(state, grade);
            assert!(next.interval_days > state.interval_days, "{grade:?}: {} → {}", state.interval_days, next.interval_days);
            state = next;
        }
    }

    #[test]
    fn interval_is_capped() {
        let state = ReviewState { interval_days: 3000, ease: 3.0, repetitions: 10, lapses: 0 };
        assert_eq!(next_review(state, Grade::Easy).interval_days, MAX_INTERVAL_DAYS);
    }

    #[test]
    fn preview_lists_each_grade_in_order_and_hard_good_easy_never_decrease() {
        assert_eq!(preview(ReviewState::new_card()), [0, 1, 1, 4]);
        assert_eq!(preview(review(&[Grade::Good])), [0, 2, 6, 8]);
        for state in [review(&[Grade::Good, Grade::Good]), ReviewState { interval_days: 2, ease: MIN_EASE, repetitions: 3, lapses: 1 }] {
            let [_, hard, good, easy] = preview(state);
            assert!(hard <= good && good < easy, "{hard} {good} {easy}");
        }
    }
}
