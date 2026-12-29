//! Fórmulas do Rainmeter: `(#W# / 2 + Round(MeasureCPU))`.

#[derive(Clone, Debug, PartialEq)]
pub enum Expr {
    Number(f64),
    /// Nome de uma measure.
    Name(String),
    Negate(Box<Expr>),
    Binary(Op, Box<Expr>, Box<Expr>),
    If(Box<Expr>, Box<Expr>, Box<Expr>),
    Call(String, Vec<Expr>),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Op {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Pow,
    Lt,
    Gt,
    Le,
    Ge,
    Eq,
    Ne,
}

/// Limite de aninhamento, para uma skin malformada não estourar a pilha.
const MAX_DEPTH: usize = 64;

pub fn parse(text: &str) -> Option<Expr> {
    let mut parser = Parser {
        rest: text,
        depth: 0,
    };
    let expr = parser.ternary()?;
    parser.skip_spaces();
    parser.rest.is_empty().then_some(expr)
}

impl Expr {
    pub fn eval(&self, lookup: &dyn Fn(&str) -> f64) -> f64 {
        match self {
            Self::Number(n) => *n,
            Self::Name(name) => lookup(name),
            Self::Negate(e) => -e.eval(lookup),
            Self::If(c, a, b) => (if c.eval(lookup) != 0.0 { a } else { b }).eval(lookup),
            Self::Binary(op, a, b) => {
                let (a, b) = (a.eval(lookup), b.eval(lookup));
                let truth = |t: bool| if t { 1.0 } else { 0.0 };
                match op {
                    Op::Add => a + b,
                    Op::Sub => a - b,
                    Op::Mul => a * b,
                    // Como no Rainmeter, divisão por zero não pode virar infinito na tela.
                    Op::Div => {
                        if b == 0.0 {
                            0.0
                        } else {
                            a / b
                        }
                    }
                    Op::Rem => {
                        if b == 0.0 {
                            0.0
                        } else {
                            a % b
                        }
                    }
                    Op::Pow => a.powf(b),
                    Op::Lt => truth(a < b),
                    Op::Gt => truth(a > b),
                    Op::Le => truth(a <= b),
                    Op::Ge => truth(a >= b),
                    Op::Eq => truth(a == b),
                    Op::Ne => truth(a != b),
                }
            }
            Self::Call(name, args) => {
                let arg = |i: usize| args.get(i).map_or(0.0, |e| e.eval(lookup));
                match name.as_str() {
                    "abs" => arg(0).abs(),
                    "ceil" => arg(0).ceil(),
                    "floor" => arg(0).floor(),
                    "trunc" | "int" => arg(0).trunc(),
                    "frac" => arg(0).fract(),
                    "round" => {
                        let scale = 10f64.powi(arg(1) as i32);
                        (arg(0) * scale).round() / scale
                    }
                    "min" => arg(0).min(arg(1)),
                    "max" => arg(0).max(arg(1)),
                    "clamp" => arg(0).min(arg(2)).max(arg(1)),
                    "sqrt" => arg(0).max(0.0).sqrt(),
                    "sin" => arg(0).sin(),
                    "cos" => arg(0).cos(),
                    "tan" => arg(0).tan(),
                    "rad" => arg(0).to_radians(),
                    "deg" => arg(0).to_degrees(),
                    _ => 0.0,
                }
            }
        }
    }
}

struct Parser<'a> {
    rest: &'a str,
    depth: usize,
}

impl Parser<'_> {
    fn skip_spaces(&mut self) {
        self.rest = self.rest.trim_start();
    }

    fn take(&mut self, token: &str) -> bool {
        self.skip_spaces();
        match self.rest.strip_prefix(token) {
            Some(rest) => {
                self.rest = rest;
                true
            }
            None => false,
        }
    }

    fn ternary(&mut self) -> Option<Expr> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return None;
        }
        let condition = self.binary(0)?;
        let expr = if self.take("?") {
            let yes = self.ternary()?;
            if !self.take(":") {
                return None;
            }
            Expr::If(condition.into(), yes.into(), self.ternary()?.into())
        } else {
            condition
        };
        self.depth -= 1;
        Some(expr)
    }

    fn binary(&mut self, level: usize) -> Option<Expr> {
        // Da menor para a maior precedência; tokens maiores antes dos seus prefixos.
        const LEVELS: [&[(&str, Op)]; 3] = [
            &[
                ("<=", Op::Le),
                (">=", Op::Ge),
                ("<>", Op::Ne),
                ("<", Op::Lt),
                (">", Op::Gt),
                ("=", Op::Eq),
            ],
            &[("+", Op::Add), ("-", Op::Sub)],
            &[("*", Op::Mul), ("/", Op::Div), ("%", Op::Rem)],
        ];
        let Some(operators) = LEVELS.get(level) else {
            return self.power();
        };
        let mut left = self.binary(level + 1)?;
        while let Some(&(_, op)) = operators.iter().find(|(token, _)| self.take(token)) {
            left = Expr::Binary(op, left.into(), self.binary(level + 1)?.into());
        }
        Some(left)
    }

    fn power(&mut self) -> Option<Expr> {
        let base = self.atom()?;
        if self.take("**") {
            return Some(Expr::Binary(Op::Pow, base.into(), self.power()?.into()));
        }
        Some(base)
    }

    fn atom(&mut self) -> Option<Expr> {
        if self.take("(") {
            let inner = self.ternary()?;
            return self.take(")").then_some(inner);
        }
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return None;
        }
        let sign = if self.take("-") {
            Some(Expr::Negate(self.atom()?.into()))
        } else if self.take("+") {
            Some(self.atom()?)
        } else {
            None
        };
        self.depth -= 1;
        if sign.is_some() {
            return sign;
        }

        let split = |s: &str, f: fn(char) -> bool| s.find(|c| !f(c)).unwrap_or(s.len());
        let digits = split(self.rest, |c| c.is_ascii_digit() || c == '.');
        if digits > 0 {
            let (number, rest) = self.rest.split_at(digits);
            self.rest = rest;
            return number.parse().ok().map(Expr::Number);
        }
        let length = split(self.rest, |c| c.is_alphanumeric() || c == '_');
        if length == 0 {
            return None;
        }
        let (name, rest) = self.rest.split_at(length);
        self.rest = rest;
        let name = name.to_lowercase();
        if self.take("(") {
            let mut args = vec![self.ternary()?];
            while self.take(",") {
                args.push(self.ternary()?);
            }
            return self.take(")").then_some(Expr::Call(name, args));
        }
        Some(if name == "pi" {
            Expr::Number(std::f64::consts::PI)
        } else {
            Expr::Name(name)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn eval(text: &str) -> Option<f64> {
        parse(text).map(|e| e.eval(&|name| if name == "cpu" { 40.0 } else { 0.0 }))
    }

    #[test]
    fn precedence_and_parentheses() {
        assert_eq!(eval("1 + 2 * 3"), Some(7.0));
        assert_eq!(eval("((1 + 2) * 3) - -1"), Some(10.0));
        assert_eq!(eval("10 - 2 - 3"), Some(5.0));
        assert_eq!(eval("2 * 3 ** 2"), Some(18.0));
    }

    #[test]
    fn names_functions_and_conditions() {
        assert_eq!(eval("Round(CPU / 3, 1)"), Some(13.3));
        assert_eq!(eval("Clamp(CPU, 0, 25)"), Some(25.0));
        assert_eq!(eval("CPU >= 40 ? 1 : 2"), Some(1.0));
        assert_eq!(eval("CPU <> 40 ? 1 : 2"), Some(2.0));
    }

    #[test]
    fn bad_input_is_rejected_without_panicking() {
        for text in ["", "1 +", "(1", "1 2", "a(", "?", "#", "1.2.3"] {
            assert_eq!(eval(text), None, "{text}");
        }
        assert_eq!(eval(&"(".repeat(100_000)), None);
        assert_eq!(eval(&"-".repeat(100_000)), None);
        assert_eq!(eval("1 / 0"), Some(0.0));
    }
}
