//! String building for the conversion hot path.

/// Bytes reserved up front for a string of words: enough for most outputs
/// ("seven thousand three hundred forty-two" is 38), so a builder rarely has
/// to grow, while a longer one grows by doubling from there.
const WORDS_CAPACITY: usize = 64;

/// An empty string ready to accumulate words without reallocating.
#[inline]
pub(crate) fn words() -> String {
    String::with_capacity(WORDS_CAPACITY)
}
