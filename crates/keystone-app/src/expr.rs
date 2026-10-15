//! A small arithmetic expression evaluator for numeric input fields.
//!
//! Accepts numbers (`2`, `0.5`, `1e-3`), the operators `+ - * / ^` (also the
//! typographic `− × ÷ ·` and `**` for powers), parentheses, the functions
//! `sqrt abs sin cos tan asin acos atan` (angles in degrees), the constant `pi`
//! and named parameters (`span/2 + 0.3`). Unary minus binds looser than `^`, so
//! `-2^2` is `-4`; `^` is right-associative.

use std::collections::BTreeMap;

/// Names that cannot be used as parameters.
pub const RESERVED: &[&str] = &["pi", "sqrt", "abs", "sin", "cos", "tan", "asin", "acos", "atan"];

/// Deepest nesting of parentheses / unary operators accepted.
const MAX_DEPTH: usize = 64;

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Num(f64),
    Name(String),
    Op(char),
    Open,
    Close,
}

fn tokenize(text: &str) -> Result<Vec<Tok>, String> {
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        match c {
            c if c.is_whitespace() => i += 1,
            '0'..='9' | '.' => {
                let start = i;
                while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '.') {
                    i += 1;
                }
                // Exponent: e/E followed by an optional sign and digits.
                if i < chars.len() && (chars[i] == 'e' || chars[i] == 'E') {
                    let mut j = i + 1;
                    if j < chars.len() && (chars[j] == '+' || chars[j] == '-') {
                        j += 1;
                    }
                    if j < chars.len() && chars[j].is_ascii_digit() {
                        while j < chars.len() && chars[j].is_ascii_digit() {
                            j += 1;
                        }
                        i = j;
                    }
                }
                let s: String = chars[start..i].iter().collect();
                let v: f64 = s.parse().map_err(|_| format!("'{s}' is not a number"))?;
                out.push(Tok::Num(v));
            }
            c if c.is_alphabetic() || c == '_' => {
                let start = i;
                while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '_') {
                    i += 1;
                }
                out.push(Tok::Name(chars[start..i].iter().collect()));
            }
            '+' => {
                out.push(Tok::Op('+'));
                i += 1;
            }
            '-' | '\u{2212}' => {
                out.push(Tok::Op('-'));
                i += 1;
            }
            '*' if chars.get(i + 1) == Some(&'*') => {
                out.push(Tok::Op('^'));
                i += 2;
            }
            '*' | '\u{d7}' | '\u{b7}' => {
                out.push(Tok::Op('*'));
                i += 1;
            }
            '/' | '\u{f7}' => {
                out.push(Tok::Op('/'));
                i += 1;
            }
            '^' => {
                out.push(Tok::Op('^'));
                i += 1;
            }
            '(' => {
                out.push(Tok::Open);
                i += 1;
            }
            ')' => {
                out.push(Tok::Close);
                i += 1;
            }
            other => return Err(format!("Unexpected character '{other}'")),
        }
    }
    Ok(out)
}

struct Parser<'a> {
    toks: Vec<Tok>,
    pos: usize,
    depth: usize,
    params: &'a BTreeMap<String, f64>,
}

impl Parser<'_> {
    fn peek(&self) -> Option<&Tok> {
        self.toks.get(self.pos)
    }

    fn next(&mut self) -> Option<Tok> {
        let t = self.toks.get(self.pos).cloned();
        self.pos += 1;
        t
    }

    fn enter(&mut self) -> Result<(), String> {
        self.depth += 1;
        if self.depth > MAX_DEPTH { Err("Expression is nested too deeply".into()) } else { Ok(()) }
    }

    fn expr(&mut self) -> Result<f64, String> {
        let mut v = self.term()?;
        while let Some(Tok::Op(op @ ('+' | '-'))) = self.peek().cloned() {
            self.pos += 1;
            let r = self.term()?;
            v = if op == '+' { v + r } else { v - r };
        }
        Ok(v)
    }

    fn term(&mut self) -> Result<f64, String> {
        let mut v = self.unary()?;
        while let Some(Tok::Op(op @ ('*' | '/'))) = self.peek().cloned() {
            self.pos += 1;
            let r = self.unary()?;
            if op == '*' {
                v *= r;
            } else {
                if r == 0.0 {
                    return Err("Division by zero".into());
                }
                v /= r;
            }
        }
        Ok(v)
    }

    fn unary(&mut self) -> Result<f64, String> {
        match self.peek() {
            Some(Tok::Op('-')) => {
                self.pos += 1;
                self.enter()?;
                let v = -self.unary()?;
                self.depth -= 1;
                Ok(v)
            }
            Some(Tok::Op('+')) => {
                self.pos += 1;
                self.enter()?;
                let v = self.unary()?;
                self.depth -= 1;
                Ok(v)
            }
            _ => self.power(),
        }
    }

    fn power(&mut self) -> Result<f64, String> {
        let base = self.atom()?;
        if let Some(Tok::Op('^')) = self.peek() {
            self.pos += 1;
            self.enter()?;
            let e = self.unary()?;
            self.depth -= 1;
            return Ok(base.powf(e));
        }
        Ok(base)
    }

    fn group(&mut self) -> Result<f64, String> {
        self.enter()?;
        let v = self.expr()?;
        self.depth -= 1;
        match self.next() {
            Some(Tok::Close) => Ok(v),
            _ => Err("Missing ')'".into()),
        }
    }

    fn atom(&mut self) -> Result<f64, String> {
        match self.next() {
            Some(Tok::Num(v)) => Ok(v),
            Some(Tok::Open) => self.group(),
            Some(Tok::Name(name)) => {
                if self.peek() == Some(&Tok::Open) {
                    self.pos += 1;
                    let x = self.group()?;
                    let rad = x.to_radians();
                    return match name.as_str() {
                        "sqrt" if x < 0.0 => Err("Square root of a negative number".into()),
                        "sqrt" => Ok(x.sqrt()),
                        "abs" => Ok(x.abs()),
                        "sin" => Ok(rad.sin()),
                        "cos" => Ok(rad.cos()),
                        "tan" => Ok(rad.tan()),
                        "asin" | "acos" if !(-1.0..=1.0).contains(&x) => Err(format!("{name} needs a value between -1 and 1")),
                        "asin" => Ok(x.asin().to_degrees()),
                        "acos" => Ok(x.acos().to_degrees()),
                        "atan" => Ok(x.atan().to_degrees()),
                        _ => Err(format!("Unknown function '{name}'")),
                    };
                }
                match name.as_str() {
                    "pi" | "PI" => Ok(std::f64::consts::PI),
                    _ => self.params.get(&name).copied().ok_or_else(|| format!("Unknown name '{name}'")),
                }
            }
            Some(Tok::Op(c)) => Err(format!("Unexpected '{c}'")),
            Some(Tok::Close) => Err("Unexpected ')'".into()),
            None => Err("Incomplete expression".into()),
        }
    }
}

/// Evaluates `text` with the given named parameters.
pub fn eval(text: &str, params: &BTreeMap<String, f64>) -> Result<f64, String> {
    let toks = tokenize(text)?;
    if toks.is_empty() {
        return Err("Empty expression".into());
    }
    let mut p = Parser { toks, pos: 0, depth: 0, params };
    let v = p.expr()?;
    if let Some(t) = p.peek() {
        return Err(match t {
            Tok::Close => "Unexpected ')'".into(),
            Tok::Num(_) | Tok::Name(_) | Tok::Open => "Missing operator".into(),
            Tok::Op(c) => format!("Unexpected '{c}'"),
        });
    }
    if !v.is_finite() {
        return Err("The result is not a finite number".into());
    }
    Ok(v)
}

/// True for text that is just a number (no operators or names), e.g. `-2.5e3`.
pub fn is_plain_number(text: &str) -> bool {
    text.trim().parse::<f64>().is_ok()
}

/// Checks a parameter name: a letter or `_` followed by letters, digits or `_`,
/// not a function or constant name.
pub fn check_name(name: &str) -> Result<(), String> {
    let mut chars = name.chars();
    match chars.next() {
        None => return Err("Enter a name".into()),
        Some(c) if !(c.is_ascii_alphabetic() || c == '_') => return Err("Names start with a letter or '_'".into()),
        _ => {}
    }
    if !chars.all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return Err("Names use letters, digits and '_' only".into());
    }
    if RESERVED.contains(&name) || name == "PI" {
        return Err(format!("'{name}' is a built-in name"));
    }
    Ok(())
}

/// Evaluates a comma-separated list of expressions (`3, span/2, 0`).
pub fn eval_list(text: &str, params: &BTreeMap<String, f64>) -> Result<Vec<f64>, String> {
    text.split(',').map(|part| eval(part, params)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn none() -> BTreeMap<String, f64> {
        BTreeMap::new()
    }

    fn ev(s: &str) -> f64 {
        eval(s, &none()).unwrap_or_else(|e| panic!("{s}: {e}"))
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-12 * (1.0 + b.abs())
    }

    #[test]
    fn numbers() {
        assert_eq!(ev("2"), 2.0);
        assert_eq!(ev(" 2.5 "), 2.5);
        assert_eq!(ev(".5"), 0.5);
        assert_eq!(ev("1e3"), 1000.0);
        assert_eq!(ev("2.5E-2"), 0.025);
        assert_eq!(ev("-3"), -3.0);
        assert!(is_plain_number("-2.5e3"));
        assert!(!is_plain_number("2+1"));
    }

    #[test]
    fn precedence_and_associativity() {
        assert_eq!(ev("1 + 2 * 3"), 7.0);
        assert_eq!(ev("(1 + 2) * 3"), 9.0);
        assert_eq!(ev("10 - 4 - 3"), 3.0);
        assert_eq!(ev("16 / 4 / 2"), 2.0);
        assert_eq!(ev("2 ^ 3 ^ 2"), 512.0);
        assert_eq!(ev("-2 ^ 2"), -4.0);
        assert_eq!(ev("2 ^ -1"), 0.5);
        assert_eq!(ev("2 ** 3"), 8.0);
        assert_eq!(ev("3 * -2"), -6.0);
        assert_eq!(ev("--2"), 2.0);
        assert_eq!(ev("6 \u{d7} 2 \u{f7} 4 \u{2212} 1"), 2.0);
        assert_eq!(ev("2\u{b7}3"), 6.0);
        assert_eq!(ev("((2))"), 2.0);
    }

    #[test]
    fn functions_in_degrees() {
        assert!(close(ev("sin(30)"), 0.5));
        assert!(close(ev("cos(60)"), 0.5));
        assert!(close(ev("tan(45)"), 1.0));
        assert!(close(ev("sqrt(2)^2"), 2.0));
        assert!(close(ev("atan(1)"), 45.0));
        assert!(close(ev("acos(0)"), 90.0));
        assert!(close(ev("abs(-3)"), 3.0));
        assert!(close(ev("2*pi"), std::f64::consts::TAU));
        assert!(close(ev("sqrt(3^2 + 4^2)"), 5.0));
    }

    #[test]
    fn parameters() {
        let mut p = BTreeMap::new();
        p.insert("span".to_string(), 6.0);
        p.insert("h_1".to_string(), 3.5);
        assert!(close(eval("span/2 + 0.3", &p).unwrap(), 3.3));
        assert!(close(eval("span * h_1", &p).unwrap(), 21.0));
        assert!(close(eval("-span", &p).unwrap(), -6.0));
        assert_eq!(eval("spam", &p), Err("Unknown name 'spam'".into()));
        assert_eq!(eval_list("1, span/3, -h_1", &p).unwrap(), vec![1.0, 2.0, -3.5]);
    }

    #[test]
    fn errors() {
        let e = |s: &str| eval(s, &none()).unwrap_err();
        assert_eq!(e(""), "Empty expression");
        assert_eq!(e("   "), "Empty expression");
        assert_eq!(e("1 +"), "Incomplete expression");
        assert_eq!(e("(1 + 2"), "Missing ')'");
        assert_eq!(e("1 + 2)"), "Unexpected ')'");
        assert_eq!(e("1 / 0"), "Division by zero");
        assert_eq!(e("2 3"), "Missing operator");
        assert_eq!(e("2 $ 3"), "Unexpected character '$'");
        assert_eq!(e("* 2"), "Unexpected '*'");
        assert_eq!(e("foo(2)"), "Unknown function 'foo'");
        assert_eq!(e("sqrt(-1)"), "Square root of a negative number");
        assert_eq!(e("asin(2)"), "asin needs a value between -1 and 1");
        assert_eq!(e("10^400"), "The result is not a finite number");
        assert_eq!(e("1..2"), "'1..2' is not a number");
        // Deep nesting is an error, not a stack overflow.
        let deep = format!("{}1{}", "(".repeat(10_000), ")".repeat(10_000));
        assert_eq!(e(&deep), "Expression is nested too deeply");
        let minus = format!("{}1", "-".repeat(10_000));
        assert_eq!(e(&minus), "Expression is nested too deeply");
    }

    #[test]
    fn names() {
        assert!(check_name("span").is_ok());
        assert!(check_name("_a1").is_ok());
        assert!(check_name("").is_err());
        assert!(check_name("1a").is_err());
        assert!(check_name("a-b").is_err());
        assert!(check_name("pi").is_err());
        assert!(check_name("sin").is_err());
    }
}
