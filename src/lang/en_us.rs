//! American English (`en-US`).
//!
//! - No "and" after hundreds by default: "one hundred twenty-three"
//! - No "and" before the final segment: "one million one"
//! - Hyphenated tens-ones: "twenty-one", "forty-two"
//! - Short scale (billion = 10^9) up to vigintillion (10^63)
//! - Optional hundred-pairing: 1500 → "fifteen hundred" (colloquial)
//! - Optional "and" insertion: 101 → "one hundred and one" (informal)
//!
//! ```
//! use n2words::en_us::{to_cardinal, to_currency, to_ordinal};
//!
//! assert_eq!(to_cardinal(42)?, "forty-two");
//! assert_eq!(to_ordinal(42)?, "forty-second");
//! assert_eq!(to_currency(42.5)?, "forty-two dollars and fifty cents");
//! # Ok::<(), n2words::Error>(())
//! ```

use crate::Result;
use crate::currency::vocab::EN as CURRENCY_VOCAB;
use crate::currency::{Currency, assert_minor_unit};
use crate::language::{Kind, Language, form};
use crate::max::Max;
use crate::number::{
    Number, digits_to_biguint, parse_cardinal, parse_currency, parse_ordinal, split_groups,
};
use crate::options::options;
use num_bigint::BigUint;
use num_traits::{One, ToPrimitive, Zero};

// ============================================================================
// Vocabulary
// ============================================================================

const ONES: [&str; 10] = [
    "", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine",
];
const TEENS: [&str; 10] = [
    "ten",
    "eleven",
    "twelve",
    "thirteen",
    "fourteen",
    "fifteen",
    "sixteen",
    "seventeen",
    "eighteen",
    "nineteen",
];
const TENS: [&str; 10] = [
    "", "", "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety",
];
const SCALES: &[&str] = &[
    "thousand",
    "million",
    "billion",
    "trillion",
    "quadrillion",
    "quintillion",
    "sextillion",
    "septillion",
    "octillion",
    "nonillion",
    "decillion",
    "undecillion",
    "duodecillion",
    "tredecillion",
    "quattuordecillion",
    "quindecillion",
    "sexdecillion",
    "septendecillion",
    "octodecillion",
    "novemdecillion",
    "vigintillion",
];

/// The cardinal ceiling, derived from the scale table: `10^66`.
pub const CARDINAL_MAX: Max = Max::western(SCALES.len() as u32);
/// The ordinal ceiling: `10^66`.
pub const ORDINAL_MAX: Max = Max::western(SCALES.len() as u32);
/// The currency ceiling: `10^66`.
pub const CURRENCY_MAX: Max = Max::western(SCALES.len() as u32);

const HUNDRED: &str = "hundred";
const ZERO: &str = "zero";
const NEGATIVE: &str = "minus";
const DECIMAL_SEP: &str = "point";

const ORDINAL_ONES: [&str; 10] = [
    "", "first", "second", "third", "fourth", "fifth", "sixth", "seventh", "eighth", "ninth",
];
const ORDINAL_TEENS: [&str; 10] = [
    "tenth",
    "eleventh",
    "twelfth",
    "thirteenth",
    "fourteenth",
    "fifteenth",
    "sixteenth",
    "seventeenth",
    "eighteenth",
    "nineteenth",
];
const ORDINAL_TENS: [&str; 10] = [
    "",
    "",
    "twentieth",
    "thirtieth",
    "fortieth",
    "fiftieth",
    "sixtieth",
    "seventieth",
    "eightieth",
    "ninetieth",
];

// ============================================================================
// Shared helpers
// ============================================================================

/// Appends the words for a 1-999 segment ("twenty-one", "one hundred five");
/// appends nothing for 0.
fn push_segment(out: &mut String, n: u32, use_and: bool) {
    let ones = (n % 10) as usize;
    let tens = ((n / 10) % 10) as usize;
    let hundreds = (n / 100) as usize;
    if hundreds > 0 {
        out.push_str(ONES[hundreds]);
        out.push(' ');
        out.push_str(HUNDRED);
        if tens == 0 && ones == 0 {
            return;
        }
        out.push_str(if use_and { " and " } else { " " });
    }
    push_tens_ones(out, tens, ones, &TEENS, &TENS, &ONES);
}

/// Appends a 0-99 value given as its digits, from the word tables of one
/// form: a compound is always the cardinal tens word, a hyphen, then `units`
/// ("twenty-one", "twenty-first").
fn push_tens_ones(
    out: &mut String,
    tens: usize,
    ones: usize,
    teens: &[&str; 10],
    round_tens: &[&str; 10],
    units: &[&str; 10],
) {
    if tens == 1 {
        out.push_str(teens[ones]);
    } else if tens >= 2 {
        if ones > 0 {
            out.push_str(TENS[tens]);
            out.push('-');
            out.push_str(units[ones]);
        } else {
            out.push_str(round_tens[tens]);
        }
    } else if ones > 0 {
        out.push_str(units[ones]);
    }
}

// ============================================================================
// Cardinal
// ============================================================================

/// Appends the words for a non-negative integer.
fn push_integer(out: &mut String, n: &BigUint, hundred_pairing: bool, use_and: bool) {
    if n.is_zero() {
        out.push_str(ZERO);
        return;
    }

    if let Some(small) = n.to_u64() {
        if small < 1000 {
            push_segment(out, small as u32, use_and);
            return;
        }

        // Hundred-pairing: 1100-9999 → "eleven hundred" ... "ninety-nine hundred ninety-nine".
        if hundred_pairing && (1100..=9999).contains(&small) {
            let high = (small / 100) as u32;
            let low = (small % 100) as u32;
            push_segment(out, high, use_and);
            out.push(' ');
            out.push_str(HUNDRED);
            if low > 0 {
                if use_and {
                    out.push_str(" and");
                }
                out.push(' ');
                push_segment(out, low, use_and);
            }
            return;
        }

        if small < 1_000_000 {
            let thousands = (small / 1000) as u32;
            let remainder = (small % 1000) as u32;
            push_segment(out, thousands, use_and);
            out.push(' ');
            out.push_str(SCALES[0]);
            if remainder > 0 {
                // "and" only before a remainder without a hundreds place.
                if use_and && remainder < 100 {
                    out.push_str(" and");
                }
                out.push(' ');
                push_segment(out, remainder, use_and);
            }
            return;
        }
    }

    push_large_number(out, n, use_and);
}

/// Appends the words for a number of one million or more, by 3-digit scale
/// segments.
fn push_large_number(out: &mut String, n: &BigUint, use_and: bool) {
    let segments = split_groups(n, 1000);
    // The lowest non-zero segment is the one an "and" may precede.
    let first_non_zero = if use_and {
        segments.iter().position(|&s| s != 0)
    } else {
        None
    };

    let start = out.len();
    let mut prev_was_scale = false;
    for (i, &segment) in segments.iter().enumerate().rev() {
        if segment == 0 {
            continue;
        }
        let is_last = first_non_zero == Some(i);
        let has_hundred = segment >= 100;
        if use_and && out.len() > start && is_last && prev_was_scale && !has_hundred {
            out.push_str(" and");
        }
        if out.len() > start {
            out.push(' ');
        }
        push_segment(out, segment, use_and);
        if i > 0 {
            out.push(' ');
            out.push_str(SCALES[i - 1]);
            prev_was_scale = true;
        } else {
            prev_was_scale = false;
        }
    }
}

/// Appends the words for the digits after the decimal point: leading zeros
/// one by one, then the rest as a single number.
fn push_decimal_part(out: &mut String, decimal: &str, use_and: bool) {
    let zeros = decimal.bytes().take_while(|&b| b == b'0').count();
    for i in 0..zeros {
        if i > 0 {
            out.push(' ');
        }
        out.push_str(ZERO);
    }
    let remainder = &decimal[zeros..];
    if !remainder.is_empty() {
        if zeros > 0 {
            out.push(' ');
        }
        push_integer(out, &digits_to_biguint(remainder), false, use_and);
    }
}

options! {
    /// Options for [`to_cardinal_with`].
    pub struct CardinalOptions {
        /// Use hundred-pairing for 1100-9999 (e.g., "fifteen hundred" instead of "one thousand five hundred")
        hundred_pairing: bool = false;
        /// Use "and" after hundreds and before final small numbers (e.g., "one hundred and one" instead of "one hundred one")
        and: bool = false;
    }
}

/// Spells a number in American English words.
///
/// ```
/// # use n2words::en_us::to_cardinal;
/// assert_eq!(to_cardinal(1500)?, "one thousand five hundred");
/// assert_eq!(to_cardinal(-3.14)?, "minus three point fourteen");
/// # Ok::<(), n2words::Error>(())
/// ```
///
/// # Errors
///
/// [`Error::InvalidNumber`](crate::Error::InvalidNumber) for a malformed
/// value, [`Error::OutOfRange`](crate::Error::OutOfRange) at or past
/// [`CARDINAL_MAX`].
pub fn to_cardinal<'a>(value: impl Into<Number<'a>>) -> Result<String> {
    to_cardinal_with(value, &CardinalOptions::default())
}

/// Spells a number in American English words, with options.
///
/// ```
/// # use n2words::en_us::{to_cardinal_with, CardinalOptions};
/// let informal = CardinalOptions { and: true, ..Default::default() };
/// assert_eq!(to_cardinal_with(101, &informal)?, "one hundred and one");
/// # Ok::<(), n2words::Error>(())
/// ```
///
/// # Errors
///
/// As [`to_cardinal`].
pub fn to_cardinal_with<'a>(
    value: impl Into<Number<'a>>,
    options: &CardinalOptions,
) -> Result<String> {
    let number = parse_cardinal(&value.into())?;
    // Both the integer part and the fraction's significant digits are spelled
    // via the scale builder, so both must clear the ceiling.
    CARDINAL_MAX.check(&number.integer, number.fraction.as_deref())?;

    let mut result = crate::text::words();
    if number.negative {
        result.push_str(NEGATIVE);
        result.push(' ');
    }
    push_integer(
        &mut result,
        &number.integer,
        options.hundred_pairing,
        options.and,
    );
    if let Some(fraction) = &number.fraction {
        result.push(' ');
        result.push_str(DECIMAL_SEP);
        result.push(' ');
        push_decimal_part(&mut result, fraction, options.and);
    }
    Ok(result)
}

// ============================================================================
// Ordinal
// ============================================================================

/// Appends the ordinal words for a 1-999 segment: "first", "twenty-third",
/// "one hundred forty-fifth".
fn push_ordinal_segment(out: &mut String, n: u32) {
    let ones = (n % 10) as usize;
    let tens = ((n / 10) % 10) as usize;
    let hundreds = (n / 100) as usize;
    if hundreds > 0 {
        out.push_str(ONES[hundreds]);
        if tens == 0 && ones == 0 {
            out.push_str(" hundredth");
            return;
        }
        out.push(' ');
        out.push_str(HUNDRED);
        out.push(' ');
    }
    push_tens_ones(
        out,
        tens,
        ones,
        &ORDINAL_TEENS,
        &ORDINAL_TENS,
        &ORDINAL_ONES,
    );
}

/// Ordinal words for a positive integer.
fn integer_to_ordinal(n: &BigUint) -> String {
    let mut out = crate::text::words();
    if let Some(small) = n.to_u64() {
        if small < 1000 {
            push_ordinal_segment(&mut out, small as u32);
            return out;
        }
        if small < 1_000_000 {
            let thousands = (small / 1000) as u32;
            let remainder = (small % 1000) as u32;
            push_segment(&mut out, thousands, false);
            out.push(' ');
            out.push_str(SCALES[0]);
            if remainder == 0 {
                out.push_str("th");
            } else {
                out.push(' ');
                push_ordinal_segment(&mut out, remainder);
            }
            return out;
        }
    }
    push_large_ordinal(&mut out, n);
    out
}

/// Appends the ordinal words for one million or more: cardinal segments, then
/// the lowest non-zero segment in ordinal form.
fn push_large_ordinal(out: &mut String, n: &BigUint) {
    let segments = split_groups(n, 1000);
    let lowest_non_zero = segments.iter().position(|&s| s != 0).unwrap_or(0);

    let start = out.len();
    for (i, &segment) in segments.iter().enumerate().rev() {
        if segment == 0 {
            continue;
        }
        if out.len() > start {
            out.push(' ');
        }
        if i == lowest_non_zero && i == 0 {
            push_ordinal_segment(out, segment);
        } else {
            push_segment(out, segment, false);
            if i > 0 {
                out.push(' ');
                out.push_str(SCALES[i - 1]);
                if i == lowest_non_zero {
                    out.push_str("th");
                }
            }
        }
    }
}

/// Spells a positive integer as an American English ordinal.
///
/// ```
/// # use n2words::en_us::to_ordinal;
/// assert_eq!(to_ordinal(21)?, "twenty-first");
/// assert_eq!(to_ordinal(1000)?, "one thousandth");
/// # Ok::<(), n2words::Error>(())
/// ```
///
/// # Errors
///
/// [`Error::InvalidOrdinal`](crate::Error::InvalidOrdinal) for zero, a
/// negative or a fraction; [`Error::OutOfRange`](crate::Error::OutOfRange) at
/// or past [`ORDINAL_MAX`].
pub fn to_ordinal<'a>(value: impl Into<Number<'a>>) -> Result<String> {
    let n = parse_ordinal(&value.into())?;
    ORDINAL_MAX.check(&n, None)?;
    Ok(integer_to_ordinal(&n))
}

// ============================================================================
// Currency
// ============================================================================

options! {
    /// Options for [`to_currency_with`].
    pub struct CurrencyOptions {
        /// Use "and" between dollars and cents (e.g., "one dollar and fifty cents")
        and: bool = true;
        /// ISO 4217 currency code to name the amount in
        currency: Currency = Currency::USD, table = CURRENCY_VOCAB;
    }
}

/// Spells an amount in US dollars.
///
/// ```
/// # use n2words::en_us::to_currency;
/// assert_eq!(to_currency(1)?, "one dollar");
/// assert_eq!(to_currency(0.99)?, "ninety-nine cents");
/// # Ok::<(), n2words::Error>(())
/// ```
///
/// # Errors
///
/// [`Error::InvalidNumber`](crate::Error::InvalidNumber) for a malformed
/// value, [`Error::OutOfRange`](crate::Error::OutOfRange) at or past
/// [`CURRENCY_MAX`].
pub fn to_currency<'a>(value: impl Into<Number<'a>>) -> Result<String> {
    to_currency_with(value, &CurrencyOptions::default())
}

/// Spells an amount in any currency English has words for.
///
/// ```
/// # use n2words::{en_us::{to_currency_with, CurrencyOptions}, Currency};
/// let opts = CurrencyOptions { currency: Currency::GBP, and: false };
/// assert_eq!(to_currency_with(42.5, &opts)?, "forty-two pounds fifty pence");
/// # Ok::<(), n2words::Error>(())
/// ```
///
/// # Errors
///
/// As [`to_currency`], plus
/// [`Error::UnsupportedCurrency`](crate::Error::UnsupportedCurrency) for a
/// currency English has no words for and
/// [`Error::NoMinorUnit`](crate::Error::NoMinorUnit) for a fractional amount
/// in a currency without one.
pub fn to_currency_with<'a>(
    value: impl Into<Number<'a>>,
    options: &CurrencyOptions,
) -> Result<String> {
    // The currency decides how many decimal digits the parser keeps: a
    // 1000-subunit currency (TND, KWD, ...) read at 2 would turn "1.500" into
    // 50 minor units instead of 500.
    let words = CURRENCY_VOCAB.words(options.currency)?;
    let money = parse_currency(&value.into(), options.currency.minor_unit_digits())?;
    CURRENCY_MAX.check(&money.major, None)?;
    assert_minor_unit(money.minor, options.currency)?;

    let mut result = crate::text::words();
    if money.negative {
        result.push_str(NEGATIVE);
        result.push(' ');
    }
    // Invariable nouns (taka, ringgit, naira, rand) have a single form, which
    // `major_at` serves for every count.
    if !money.major.is_zero() || money.minor == 0 {
        push_integer(&mut result, &money.major, false, false);
        result.push(' ');
        result.push_str(words.major_at(if money.major.is_one() { 0 } else { 1 }));
    }
    if money.minor > 0 {
        if !money.major.is_zero() {
            result.push_str(if options.and { " and " } else { " " });
        }
        // Minor units are below 1000 (at most three digits).
        push_segment(&mut result, money.minor, false);
        result.push(' ');
        result.push_str(words.minor_at(if money.minor == 1 { 0 } else { 1 }));
    }
    Ok(result)
}

/// Registry entry for `en-US`.
pub static LANGUAGE: Language = Language {
    code: "en-US",
    name: "American English",
    kind: Kind::Full,
    cardinal: Some(form!(with_options to_cardinal_with, CardinalOptions, CARDINAL_MAX)),
    ordinal: Some(form!(plain to_ordinal, ORDINAL_MAX)),
    currency: Some(form!(with_options to_currency_with, CurrencyOptions, CURRENCY_MAX)),
};
