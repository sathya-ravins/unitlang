//! Dimensions: the unit part of a quantity, kept as an exponent per base unit.
//!
//! `9.81[m/s^2]` has the dimension `{m: 1, s: -2}`. Multiplying quantities adds
//! exponents, dividing subtracts them, and addition needs both sides to match. The
//! interpreter checks this at run time; the unit checker will check it before.

use std::collections::BTreeMap;
use std::fmt;

/// Base units every program can use without declaring them: the seven SI base units.
pub const SI_BASE_UNITS: [&str; 7] = ["m", "s", "kg", "A", "K", "mol", "cd"];

/// A product of base units raised to non-zero integer powers.
///
/// Zero exponents are never stored, so two equal dimensions always compare equal
/// with `==`, and an empty map is the dimensionless case.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Dimension {
    exponents: BTreeMap<String, i32>,
}

impl Dimension {
    #[must_use]
    pub fn dimensionless() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn base(name: &str) -> Self {
        Self {
            exponents: BTreeMap::from([(name.to_owned(), 1)]),
        }
    }

    #[must_use]
    pub fn is_dimensionless(&self) -> bool {
        self.exponents.is_empty()
    }

    /// The dimension of `a * b`, or `None` if an exponent leaves the `i32` range.
    #[must_use]
    pub fn mul(&self, other: &Self) -> Option<Self> {
        self.combine(other, 1)
    }

    /// The dimension of `a / b`, or `None` if an exponent leaves the `i32` range.
    #[must_use]
    pub fn div(&self, other: &Self) -> Option<Self> {
        self.combine(other, -1)
    }

    /// The dimension of `a ^ power`, or `None` if an exponent leaves the `i32` range.
    #[must_use]
    pub fn pow(&self, power: i32) -> Option<Self> {
        let mut exponents = BTreeMap::new();
        if power != 0 {
            for (name, exponent) in &self.exponents {
                exponents.insert(name.clone(), exponent.checked_mul(power)?);
            }
        }
        Some(Self { exponents })
    }

    fn combine(&self, other: &Self, sign: i32) -> Option<Self> {
        let mut exponents = self.exponents.clone();
        for (name, exponent) in &other.exponents {
            let entry = exponents.entry(name.clone()).or_insert(0);
            *entry = entry.checked_add(exponent.checked_mul(sign)?)?;
            if *entry == 0 {
                exponents.remove(name);
            }
        }
        Some(Self { exponents })
    }
}

/// Writes the dimension in source syntax without brackets: `kg*m/s^2`, `1/s`,
/// `m/(kg*s)`. Dimensionless prints as an empty string, so `[{dim}]` gives `[]`.
impl fmt::Display for Dimension {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let term = |(name, exponent): (&String, i32)| {
            if exponent == 1 {
                name.clone()
            } else {
                format!("{name}^{exponent}")
            }
        };
        let numerator: Vec<String> = self
            .exponents
            .iter()
            .filter(|&(_, &e)| e > 0)
            .map(|(name, &e)| term((name, e)))
            .collect();
        let denominator: Vec<String> = self
            .exponents
            .iter()
            .filter(|&(_, &e)| e < 0)
            .map(|(name, &e)| term((name, -e)))
            .collect();

        match (numerator.is_empty(), denominator.len()) {
            (true, 0) => Ok(()),
            (_, 0) => write!(f, "{}", numerator.join("*")),
            _ => {
                let top = if numerator.is_empty() {
                    "1".to_owned()
                } else {
                    numerator.join("*")
                };
                if denominator.len() == 1 {
                    write!(f, "{top}/{}", denominator[0])
                } else {
                    write!(f, "{top}/({})", denominator.join("*"))
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dim(pairs: &[(&str, i32)]) -> Dimension {
        let mut result = Dimension::dimensionless();
        for &(name, power) in pairs {
            result = result
                .mul(&Dimension::base(name).pow(power).unwrap())
                .unwrap();
        }
        result
    }

    #[test]
    fn multiplying_by_the_inverse_cancels_to_dimensionless() {
        let speed = dim(&[("m", 1), ("s", -1)]);
        let time = dim(&[("s", 1)]);
        assert_eq!(speed.mul(&time).unwrap(), dim(&[("m", 1)]));
        assert!(speed.div(&speed).unwrap().is_dimensionless());
    }

    #[test]
    fn displays_in_source_syntax() {
        assert_eq!(dim(&[("m", 1), ("s", -2)]).to_string(), "m/s^2");
        assert_eq!(
            dim(&[("kg", 1), ("m", 1), ("s", -2)]).to_string(),
            "kg*m/s^2"
        );
        assert_eq!(dim(&[("s", -1)]).to_string(), "1/s");
        assert_eq!(
            dim(&[("m", 1), ("kg", -1), ("s", -1)]).to_string(),
            "m/(kg*s)"
        );
        assert_eq!(Dimension::dimensionless().to_string(), "");
    }

    #[test]
    fn exponent_overflow_is_reported_not_wrapped() {
        let big = Dimension::base("m").pow(i32::MAX).unwrap();
        assert_eq!(big.mul(&Dimension::base("m")), None);
        assert_eq!(big.pow(2), None);
    }

    #[test]
    fn power_of_zero_is_dimensionless() {
        assert!(dim(&[("m", 3)]).pow(0).unwrap().is_dimensionless());
    }
}
