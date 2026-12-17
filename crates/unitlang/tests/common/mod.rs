//! A fixed-seed generator of straight-line unitlang programs, shared by the checker
//! and VM tests.

use std::fmt::Write;

pub struct XorShift(u64);

impl XorShift {
    /// The fixed seed every generated test starts from, so failures reproduce.
    #[must_use]
    pub fn seeded() -> Self {
        Self(0x2545_f491_4f6c_dd1d)
    }

    pub fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        usize::try_from(self.0 % n as u64).expect("n fits in usize")
    }

    pub fn pick<'a>(&mut self, items: &[&'a str]) -> &'a str {
        items[self.below(items.len())]
    }
}

const VARIABLES: [&str; 5] = ["a", "b", "c", "d", "p"];

pub fn random_program(rng: &mut XorShift, typed: bool) -> String {
    let mut source =
        String::from("let a = 2[m];\nlet b = 3[s];\nlet c = 4;\nlet d = 0.5[m];\nlet p = true;\n");
    for i in 0..3 {
        let ty = rng.pick(&["m", "s", "", "bool"]);
        let expr = if typed {
            typed_expr(rng, ty, 3)
        } else {
            random_expr(rng, 3)
        };
        let target = match (typed, ty) {
            (false, _) => rng.pick(&VARIABLES),
            (true, "m") => "a",
            (true, "s") => "b",
            (true, "bool") => "p",
            (true, _) => "c",
        };
        if rng.below(4) == 0 {
            writeln!(source, "{target} = {expr};").unwrap();
        } else {
            writeln!(source, "let r{i} = {expr};\nprint(r{i});").unwrap();
        }
    }
    source
}

fn random_expr(rng: &mut XorShift, depth: u32) -> String {
    if depth == 0 || rng.below(3) == 0 {
        return if rng.below(2) == 0 {
            rng.pick(&VARIABLES).to_owned()
        } else {
            rng.pick(&["1[m]", "2[s]", "2", "0", "true", "\"x\"", "1.5[m/s]"])
                .to_owned()
        };
    }
    match rng.below(8) {
        0 => format!("-{}", random_expr(rng, depth - 1)),
        1 => format!("!{}", random_expr(rng, depth - 1)),
        2 => {
            // Literal powers only: a computed power is one place the checker is
            // stricter than the interpreter on purpose.
            let power = rng.pick(&["2", "-1", "0.5", "1[s]"]);
            format!("({} ^ {power})", random_expr(rng, depth - 1))
        }
        _ => {
            let op = rng.pick(&["+", "-", "*", "/", "==", "!=", "<", ">=", "&&", "||"]);
            format!(
                "({} {op} {})",
                random_expr(rng, depth - 1),
                random_expr(rng, depth - 1)
            )
        }
    }
}

/// An expression meant to have type `ty`: `m`, `s`, `bool`, or an empty string for
/// dimensionless. One node in 25 is fully random, so some mistakes still get in.
fn typed_expr(rng: &mut XorShift, ty: &str, depth: u32) -> String {
    if rng.below(25) == 0 {
        return random_expr(rng, depth);
    }
    let leaf = depth == 0 || rng.below(3) == 0;
    let sub = |rng: &mut XorShift, ty| typed_expr(rng, ty, depth.saturating_sub(1));
    match (ty, leaf) {
        ("m", true) => rng.pick(&["a", "d", "1[m]"]).to_owned(),
        ("s", true) => rng.pick(&["b", "2[s]"]).to_owned(),
        ("bool", true) => rng.pick(&["p", "true"]).to_owned(),
        (_, true) => rng.pick(&["c", "2", "0"]).to_owned(),
        ("bool", false) => match rng.below(4) {
            0 => format!("!{}", sub(rng, "bool")),
            1 => format!("({} && {})", sub(rng, "bool"), sub(rng, "bool")),
            2 => format!("({} < {})", sub(rng, "m"), sub(rng, "m")),
            _ => format!("({} == {})", sub(rng, "s"), sub(rng, "s")),
        },
        ("", false) => match rng.below(4) {
            0 => format!("({} / {})", sub(rng, "m"), sub(rng, "m")),
            1 => format!("({} ^ 0.5)", sub(rng, "")),
            2 => format!("({} * {})", sub(rng, ""), sub(rng, "")),
            _ => format!("({} - {})", sub(rng, ""), sub(rng, "")),
        },
        (unit, false) => match rng.below(4) {
            0 => format!("({} + {})", sub(rng, unit), sub(rng, unit)),
            1 => format!("({} * {})", sub(rng, ""), sub(rng, unit)),
            2 => format!("-{}", sub(rng, unit)),
            _ => format!("(({} ^ 2) / {})", sub(rng, unit), sub(rng, unit)),
        },
    }
}
