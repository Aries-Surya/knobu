//! Command Bar safe math evaluator & unit converter (Milestone 4).

/// Safely evaluate an arithmetic expression (`+`, `-`, `*`, `/`, `%`, `^`, parentheses).
pub fn eval_math(expr: &str) -> Result<f64, String> {
    let mut p = Parser::new(expr);
    let val = p.parse_expr()?;
    p.skip_ws();
    if p.pos < p.chars.len() {
        return Err(format!("unexpected character '{}'", p.chars[p.pos]));
    }
    if !val.is_finite() {
        return Err("result is not finite".into());
    }
    Ok(val)
}

struct Parser {
    chars: Vec<char>,
    pos: usize,
}

impl Parser {
    fn new(input: &str) -> Self {
        Self {
            chars: input.chars().collect(),
            pos: 0,
        }
    }

    fn skip_ws(&mut self) {
        while self.pos < self.chars.len() && self.chars[self.pos].is_whitespace() {
            self.pos += 1;
        }
    }

    fn peek(&mut self) -> Option<char> {
        self.skip_ws();
        self.chars.get(self.pos).copied()
    }

    fn parse_expr(&mut self) -> Result<f64, String> {
        let mut left = self.parse_term()?;
        while let Some(op) = self.peek() {
            if op == '+' || op == '-' {
                self.pos += 1;
                let right = self.parse_term()?;
                left = if op == '+' { left + right } else { left - right };
            } else {
                break;
            }
        }
        Ok(left)
    }

    fn parse_term(&mut self) -> Result<f64, String> {
        let mut left = self.parse_pow()?;
        while let Some(op) = self.peek() {
            if op == '*' || op == '/' || op == '%' {
                self.pos += 1;
                let right = self.parse_pow()?;
                if (op == '/' || op == '%') && right == 0.0 {
                    return Err("division by zero".into());
                }
                left = match op {
                    '*' => left * right,
                    '/' => left / right,
                    _ => left % right,
                };
            } else {
                break;
            }
        }
        Ok(left)
    }

    fn parse_pow(&mut self) -> Result<f64, String> {
        let base = self.parse_unary()?;
        if self.peek() == Some('^') {
            self.pos += 1;
            let exp = self.parse_pow()?;
            return Ok(base.powf(exp));
        }
        Ok(base)
    }

    fn parse_unary(&mut self) -> Result<f64, String> {
        match self.peek() {
            Some('+') => {
                self.pos += 1;
                self.parse_unary()
            }
            Some('-') => {
                self.pos += 1;
                Ok(-self.parse_unary()?)
            }
            _ => self.parse_primary(),
        }
    }

    fn parse_primary(&mut self) -> Result<f64, String> {
        match self.peek() {
            Some('(') => {
                self.pos += 1;
                let v = self.parse_expr()?;
                if self.peek() != Some(')') {
                    return Err("missing closing ')'".into());
                }
                self.pos += 1;
                Ok(v)
            }
            Some(c) if c.is_ascii_digit() || c == '.' => self.parse_number(),
            Some(c) if c.is_ascii_alphabetic() => self.parse_ident(),
            Some(c) => Err(format!("unexpected character '{c}'")),
            None => Err("unexpected end of expression".into()),
        }
    }

    fn parse_number(&mut self) -> Result<f64, String> {
        let start = self.pos;
        while self.pos < self.chars.len()
            && (self.chars[self.pos].is_ascii_digit() || self.chars[self.pos] == '.')
        {
            self.pos += 1;
        }
        let s: String = self.chars[start..self.pos].iter().collect();
        s.parse::<f64>().map_err(|_| format!("invalid number '{s}'"))
    }

    fn parse_ident(&mut self) -> Result<f64, String> {
        let start = self.pos;
        while self.pos < self.chars.len() && self.chars[self.pos].is_ascii_alphabetic() {
            self.pos += 1;
        }
        let name: String = self.chars[start..self.pos].iter().collect();
        let lower = name.to_lowercase();
        match lower.as_str() {
            "pi" => return Ok(std::f64::consts::PI),
            "e" => return Ok(std::f64::consts::E),
            _ => {}
        }
        if self.peek() != Some('(') {
            return Err(format!("unknown identifier '{name}'"));
        }
        self.pos += 1;
        let arg = self.parse_expr()?;
        if self.peek() != Some(')') {
            return Err("missing closing ')'".into());
        }
        self.pos += 1;
        match lower.as_str() {
            "sqrt" => Ok(arg.sqrt()),
            "abs" => Ok(arg.abs()),
            "sin" => Ok(arg.sin()),
            "cos" => Ok(arg.cos()),
            "tan" => Ok(arg.tan()),
            "log" => Ok(arg.log10()),
            "ln" => Ok(arg.ln()),
            _ => Err(format!("unknown function '{name}'")),
        }
    }
}

/// Convert common units (`"50 miles in km"`, `"100 C in F"`, `"16 GB in MB"`).
pub fn convert_units(query: &str) -> Option<String> {
    let lower = query.trim().to_lowercase();
    let (lhs, rhs) = lower
        .split_once(" in ")
        .or_else(|| lower.split_once(" to "))?;
    let mut parts = lhs.split_whitespace();
    let val: f64 = parts.next()?.parse().ok()?;
    let from = parts.next()?;
    let to = rhs.trim();

    let result = match (from, to) {
        ("c", "f") => val * 9.0 / 5.0 + 32.0,
        ("f", "c") => (val - 32.0) * 5.0 / 9.0,
        ("c", "k") => val + 273.15,
        ("k", "c") => val - 273.15,
        ("miles" | "mi", "km") => val * 1.609344,
        ("km", "miles" | "mi") => val / 1.609344,
        ("m", "ft") => val * 3.28084,
        ("ft", "m") => val / 3.28084,
        ("kg", "lb" | "lbs") => val * 2.20462,
        ("lb" | "lbs", "kg") => val / 2.20462,
        ("gb", "mb") => val * 1024.0,
        ("mb", "gb") => val / 1024.0,
        ("tb", "gb") => val * 1024.0,
        ("gb", "tb") => val / 1024.0,
        _ => return None,
    };
    Some(format!("{result:.2} {to}"))
}

/// Search built-in emoji entries by keyword (prefix `:`).
pub fn search_emoji(query: &str) -> Vec<(&'static str, &'static str)> {
    const EMOJIS: &[(&str, &str)] = &[
        ("fire", "🔥"),
        ("rocket", "🚀"),
        ("check", "✅"),
        ("warning", "⚠️"),
        ("bug", "🐛"),
        ("crab", "🦀"),
        ("heart", "❤️"),
        ("thumbsup", "👍"),
        ("sparkles", "✨"),
        ("lock", "🔒"),
        ("key", "🔑"),
        ("gear", "⚙️"),
        ("cloud", "☁️"),
        ("folder", "📁"),
        ("terminal", "💻"),
        ("home", "🏡"),
    ];
    let q = query.trim().trim_start_matches(':').to_lowercase();
    EMOJIS
        .iter()
        .copied()
        .filter(|(name, _)| q.is_empty() || name.contains(&q))
        .collect()
}

/// Simple case-insensitive substring/subsequence score for Command Bar ranking.
pub fn fuzzy_score(query: &str, candidate: &str) -> Option<u32> {
    let q = query.trim().to_lowercase();
    let c = candidate.to_lowercase();
    if q.is_empty() {
        return Some(0);
    }
    if c == q {
        return Some(100);
    }
    if c.starts_with(&q) {
        return Some(80);
    }
    if c.contains(&q) {
        return Some(60);
    }
    let mut chars = c.chars();
    for ch in q.chars() {
        if !chars.any(|x| x == ch) {
            return None;
        }
    }
    Some(30)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn evaluates_math_safely() {
        assert_eq!(eval_math("2 + 3 * 4").unwrap(), 14.0);
        assert_eq!(eval_math("(2 + 3) ^ 2").unwrap(), 25.0);
        assert_eq!(eval_math("sqrt(16)").unwrap(), 4.0);
        assert!(eval_math("1 / 0").is_err());
        assert!(eval_math("evil()").is_err());
    }

    #[test]
    fn converts_common_units() {
        assert_eq!(convert_units("100 C in F").unwrap(), "212.00 f");
        assert_eq!(convert_units("16 GB in MB").unwrap(), "16384.00 mb");
        assert_eq!(convert_units("10 miles in km").unwrap(), "16.09 km");
        assert!(convert_units("not a conversion").is_none());
    }

    #[test]
    fn searches_emojis() {
        let hits = search_emoji(":crab");
        assert_eq!(hits, vec![("crab", "🦀")]);
        assert!(!search_emoji("").is_empty());
    }

    #[test]
    fn scores_fuzzy_matches() {
        assert_eq!(fuzzy_score("fire", "fire"), Some(100));
        assert_eq!(fuzzy_score("fi", "firefox"), Some(80));
        assert_eq!(fuzzy_score("fox", "firefox"), Some(60));
        assert_eq!(fuzzy_score("ffx", "firefox"), Some(30));
        assert_eq!(fuzzy_score("zzz", "firefox"), None);
    }
}
