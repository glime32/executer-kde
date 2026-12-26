// A line that is a sum: « 3h25 en min », « 2^16 », « 12 km/h en m/s », « 150 + 20% ».
// Anything else gives nothing, and the bar treats the line as before.
use std::f64::consts::{E, PI};

// powers of metre, second, kilogram, byte
type Dim = [i32; 4];
const NONE: Dim = [0; 4];
const LENGTH: Dim = [1, 0, 0, 0];
const TIME: Dim = [0, 1, 0, 0];
const MASS: Dim = [0, 0, 1, 0];
const DATA: Dim = [0, 0, 0, 1];
const AREA: Dim = [2, 0, 0, 0];
const VOLUME: Dim = [3, 0, 0, 0];
const SPEED: Dim = [1, -1, 0, 0];
const ENERGY: Dim = [2, -2, 1, 0];
const POWER: Dim = [2, -3, 1, 0];
const PRESSURE: Dim = [-1, -2, 1, 0];

const KIB: f64 = 1024.0;

const UNITS: &[(&str, f64, Dim)] = &[
    ("m", 1.0, LENGTH),
    ("km", 1e3, LENGTH),
    ("dm", 0.1, LENGTH),
    ("cm", 0.01, LENGTH),
    ("mm", 1e-3, LENGTH),
    ("µm", 1e-6, LENGTH),
    ("um", 1e-6, LENGTH),
    ("nm", 1e-9, LENGTH),
    ("pouce", 0.0254, LENGTH),
    ("pouces", 0.0254, LENGTH),
    ("pied", 0.3048, LENGTH),
    ("pieds", 0.3048, LENGTH),
    ("ft", 0.3048, LENGTH),
    ("mile", 1609.344, LENGTH),
    ("miles", 1609.344, LENGTH),
    ("s", 1.0, TIME),
    ("sec", 1.0, TIME),
    ("secondes", 1.0, TIME),
    ("ms", 1e-3, TIME),
    ("µs", 1e-6, TIME),
    ("us", 1e-6, TIME),
    ("ns", 1e-9, TIME),
    ("min", 60.0, TIME),
    ("mn", 60.0, TIME),
    ("minutes", 60.0, TIME),
    ("h", 3600.0, TIME),
    ("heure", 3600.0, TIME),
    ("heures", 3600.0, TIME),
    ("j", 86400.0, TIME),
    ("jour", 86400.0, TIME),
    ("jours", 86400.0, TIME),
    ("semaine", 604800.0, TIME),
    ("semaines", 604800.0, TIME),
    ("an", 31536000.0, TIME),
    ("ans", 31536000.0, TIME),
    ("kg", 1.0, MASS),
    ("g", 1e-3, MASS),
    ("mg", 1e-6, MASS),
    ("t", 1e3, MASS),
    ("tonnes", 1e3, MASS),
    ("lb", 0.45359237, MASS),
    ("oz", 0.028349523125, MASS),
    ("ha", 1e4, AREA),
    ("l", 1e-3, VOLUME),
    ("dl", 1e-4, VOLUME),
    ("cl", 1e-5, VOLUME),
    ("ml", 1e-6, VOLUME),
    ("kmh", 1.0 / 3.6, SPEED),
    ("mph", 0.44704, SPEED),
    ("nœuds", 1852.0 / 3600.0, SPEED),
    ("noeuds", 1852.0 / 3600.0, SPEED),
    ("o", 1.0, DATA),
    ("octets", 1.0, DATA),
    ("ko", 1e3, DATA),
    ("mo", 1e6, DATA),
    ("go", 1e9, DATA),
    ("to", 1e12, DATA),
    ("kio", KIB, DATA),
    ("mio", KIB * KIB, DATA),
    ("gio", KIB * KIB * KIB, DATA),
    ("tio", KIB * KIB * KIB * KIB, DATA),
    ("B", 1.0, DATA),
    ("kB", 1e3, DATA),
    ("MB", 1e6, DATA),
    ("GB", 1e9, DATA),
    ("TB", 1e12, DATA),
    ("bit", 0.125, DATA),
    ("bits", 0.125, DATA),
    ("kbit", 125.0, DATA),
    ("mbit", 125e3, DATA),
    ("gbit", 125e6, DATA),
    ("kb", 125.0, DATA),
    ("Mb", 125e3, DATA),
    ("Gb", 125e6, DATA),
    ("J", 1.0, ENERGY),
    ("kJ", 1e3, ENERGY),
    ("cal", 4.184, ENERGY),
    ("kcal", 4184.0, ENERGY),
    ("Wh", 3600.0, ENERGY),
    ("kWh", 3.6e6, ENERGY),
    ("W", 1.0, POWER),
    ("kW", 1e3, POWER),
    ("Pa", 1.0, PRESSURE),
    ("hPa", 100.0, PRESSURE),
    ("bar", 1e5, PRESSURE),
    ("rad", 1.0, NONE),
    ("deg", PI / 180.0, NONE),
    ("°", PI / 180.0, NONE),
];

fn unit(name: &str) -> Option<(f64, Dim)> {
    let find = |n: &str| UNITS.iter().find(|u| u.0 == n).map(|u| (u.1, u.2));
    // « Km », « Go », « MIN » are fine, but Mg is not mg
    find(name).or_else(|| find(&name.to_lowercase()).filter(|u| u.1 == DATA || !name.starts_with('M')))
}

#[derive(Clone)]
struct Num {
    v: f64,
    // kept while the sum stays among whole numbers, so 2^64 is exact
    int: Option<i128>,
    dim: Dim,
    // the first unit written, to answer in it
    unit: Option<(String, f64)>,
    percent: bool,
}

impl Num {
    fn plain(v: f64) -> Num {
        Num { v, int: None, dim: NONE, unit: None, percent: false }
    }

    fn whole(i: i128) -> Num {
        Num { int: Some(i), ..Num::plain(i as f64) }
    }

    fn both(&self, o: &Num, f: impl Fn(i128, i128) -> Option<i128>) -> Option<i128> {
        f(self.int?, o.int?)
    }

    fn add(self, o: Num, sign: i128) -> Option<Num> {
        if o.percent && !self.percent {
            return Some(Num { v: self.v * (1.0 + sign as f64 * o.v), int: None, ..self });
        }
        if self.dim != o.dim {
            return None;
        }
        let int = self.both(&o, |a, b| a.checked_add(b.checked_mul(sign)?));
        let mut v = self.v + sign as f64 * o.v;
        if v.abs() < 1e-14 * self.v.abs() {
            v = 0.0;
        }
        Some(Num { v, int, percent: false, ..self })
    }

    fn mul(self, o: Num) -> Num {
        let int = self.both(&o, i128::checked_mul);
        let unit = if o.dim == NONE { self.unit } else if self.dim == NONE { o.unit } else { None };
        Num { v: self.v * o.v, int, dim: std::array::from_fn(|i| self.dim[i] + o.dim[i]), unit, percent: false }
    }

    fn div(self, o: Num) -> Num {
        let int = self.both(&o, |a, b| if a.checked_rem(b)? == 0 { a.checked_div(b) } else { None });
        let unit = if o.dim == NONE { self.unit } else { None };
        Num { v: self.v / o.v, int, dim: std::array::from_fn(|i| self.dim[i] - o.dim[i]), unit, percent: false }
    }

    fn modulo(self, o: Num) -> Option<Num> {
        self.both(&o, i128::checked_rem_euclid).map(Num::whole)
    }

    fn pow(self, o: Num) -> Option<Num> {
        if o.dim != NONE {
            return None;
        }
        let int = self.both(&o, |a, b| a.checked_pow(b.try_into().ok()?));
        let mut dim = NONE;
        if self.dim != NONE {
            let n = i32::try_from(o.int?).ok().filter(|n| n.abs() <= 9)?;
            dim = self.dim.map(|d| d * n);
        }
        Some(Num { v: self.v.powf(o.v), int, dim, unit: None, percent: false })
    }

    fn call(self, name: &str) -> Option<Num> {
        if name == "sqrt" || name == "racine" {
            if self.dim.iter().any(|d| d % 2 != 0) {
                return None;
            }
            let v = self.v.sqrt();
            let int = Some(v as i128).filter(|r| self.int.is_some() && r.checked_mul(*r) == self.int);
            return Some(Num { int, dim: self.dim.map(|d| d / 2), ..Num::plain(v) });
        }
        if self.dim != NONE {
            return None;
        }
        // sin(pi) is 0, not 1e-16, and tan(pi/2) is nothing
        let clean = |v: f64| if v.abs() < 1e-15 { 0.0 } else if v.abs() > 1e15 { f64::NAN } else { v };
        Some(Num::plain(match name {
            "cos" => clean(self.v.cos()),
            "sin" => clean(self.v.sin()),
            "tan" => clean(self.v.tan()),
            "ln" => self.v.ln(),
            "log" | "log10" => self.v.log10(),
            "log2" => self.v.log2(),
            "exp" => self.v.exp(),
            _ => return None,
        }))
    }
}

struct Parser {
    c: Vec<char>,
    i: usize,
    // a lone number is not a sum
    worked: bool,
}

impl Parser {
    fn new(s: &str) -> Parser {
        Parser { c: s.chars().collect(), i: 0, worked: false }
    }

    fn at(&self, ahead: usize) -> char {
        self.c.get(self.i + ahead).copied().unwrap_or('\0')
    }

    fn peek(&mut self) -> char {
        while self.at(0) == ' ' {
            self.i += 1;
        }
        self.at(0)
    }

    fn eat(&mut self, c: char) -> bool {
        let found = self.peek() == c;
        self.i += found as usize;
        found
    }

    fn done(&mut self) -> bool {
        self.peek() == '\0'
    }

    // the letters ahead, not taken yet
    fn name(&mut self) -> String {
        self.peek();
        self.c[self.i.min(self.c.len())..].iter().take_while(|c| c.is_alphabetic() || **c == '°').collect()
    }

    fn skip(&mut self, name: &str) {
        self.i += name.chars().count();
    }

    fn eat_word(&mut self, word: &str) -> bool {
        let found = self.name() == word;
        if found {
            self.skip(word);
        }
        found
    }

    fn digits(&mut self, out: &mut String) {
        while self.at(0).is_ascii_digit() {
            out.push(self.at(0));
            self.i += 1;
        }
    }

    fn number(&mut self) -> Option<Num> {
        self.peek();
        let mut s = String::new();
        self.digits(&mut s);
        // « 12 000 »
        let short = (1..=3).contains(&s.len());
        loop {
            let group = short && self.at(0) == ' ' && (1..4).all(|k| self.at(k).is_ascii_digit()) && !self.at(4).is_ascii_digit();
            if !group {
                break;
            }
            self.i += 1;
            self.digits(&mut s);
        }
        let mut whole = true;
        if matches!(self.at(0), ',' | '.') && self.at(1).is_ascii_digit() {
            whole = false;
            s.push('.');
            self.i += 1;
            self.digits(&mut s);
        }
        let signed = matches!(self.at(1), '-' | '+') && self.at(2).is_ascii_digit();
        if !s.is_empty() && matches!(self.at(0), 'e' | 'E') && (signed || self.at(1).is_ascii_digit()) {
            whole = false;
            s.push('e');
            s.push(self.at(1));
            self.i += 2;
            self.digits(&mut s);
        }
        let v = s.parse().ok()?;
        Some(Num { int: if whole { s.parse().ok() } else { None }, ..Num::plain(v) })
    }

    // one unit and its power: « km », « m^2 », « m2 »
    fn unit_atom(&mut self) -> Option<(f64, Dim)> {
        let name = self.name();
        let (factor, dim) = unit(&name)?;
        self.skip(&name);
        let hat = self.at(0) == '^';
        let n = self.at(hat as usize).to_digit(10).filter(|n| (1..=3).contains(n) && !self.at(1 + hat as usize).is_ascii_digit());
        match n {
            Some(n) if hat || dim == LENGTH => {
                self.i += 1 + hat as usize;
                Some((factor.powi(n as i32), dim.map(|d| d * n as i32)))
            }
            _ => Some((factor, dim)),
        }
    }

    fn unit(&mut self) -> Option<(String, f64, Dim)> {
        self.peek();
        let from = self.i;
        let (mut factor, mut dim) = self.unit_atom()?;
        loop {
            let end = self.i;
            let sign = match self.peek() {
                '/' => -1,
                '*' => 1,
                _ => 0,
            };
            self.i += 1;
            let next = if sign == 0 { None } else { self.unit_atom() };
            let Some((f, d)) = next else {
                self.i = end;
                return Some((self.c[from..end].iter().collect(), factor, dim));
            };
            factor *= f.powi(sign);
            dim = std::array::from_fn(|i| dim[i] + sign * d[i]);
        }
    }

    // a number, its unit, and what follows it in « 3h25 », « 2 min 30 s »
    fn quantity(&mut self) -> Option<Num> {
        let n = self.number()?;
        let Some((name, factor, dim)) = self.unit() else { return Some(n) };
        let mut v = n.v * factor;
        let mut last = factor;
        while dim == TIME && self.peek().is_ascii_digit() {
            let part = self.number()?.v;
            let smaller = match last as u32 {
                86400 => 3600.0,
                3600 => 60.0,
                60 => 1.0,
                _ => return None,
            };
            last = if last == 3600.0 && self.eat_word("m") {
                60.0
            } else {
                match self.unit() {
                    Some((_, f, TIME)) if f < last => f,
                    None => smaller,
                    _ => return None,
                }
            };
            v += part * last;
        }
        Some(Num { dim, unit: Some((name, factor)), ..Num::plain(v) })
    }

    fn atom(&mut self) -> Option<Num> {
        if self.eat('(') {
            let n = self.sum()?;
            // the last bracket may still have to be typed
            return (self.eat(')') || self.done()).then_some(Num { percent: false, ..n });
        }
        if self.peek().is_ascii_digit() || matches!(self.at(0), ',' | '.') {
            return self.quantity();
        }
        let mut name = self.name();
        self.skip(&name);
        match name.as_str() {
            "pi" => return Some(Num::plain(PI)),
            "e" => return Some(Num::plain(E)),
            "log" => self.digits(&mut name),
            _ => {}
        }
        let bare = name == "sqrt" || name == "racine";
        if name.is_empty() || !(bare || self.peek() == '(') {
            return None;
        }
        self.worked = true;
        self.atom()?.call(&name)
    }

    fn power(&mut self) -> Option<Num> {
        let base = self.atom()?;
        if self.eat('^') {
            self.worked = true;
            return base.pow(self.signed()?);
        }
        if self.peek() == '%' && base.dim == NONE {
            let from = self.i;
            self.i += 1;
            let c = self.peek();
            if !(c.is_ascii_digit() || c == '(') {
                return Some(Num { percent: true, ..Num::plain(base.v / 100.0) });
            }
            self.i = from;
        }
        Some(base)
    }

    fn signed(&mut self) -> Option<Num> {
        if self.eat('-') {
            let n = self.signed()?;
            return Some(Num { v: -n.v, int: n.int.and_then(i128::checked_neg), ..n });
        }
        self.power()
    }

    fn product(&mut self) -> Option<Num> {
        let mut left = self.signed()?;
        loop {
            let c = self.peek();
            let name = self.name();
            let times = name == "x" || name == "de" || name == "fois";
            left = if c == '*' || times {
                self.i += if times { name.chars().count() } else { 1 };
                left.mul(self.signed()?)
            } else if self.eat('/') {
                left.div(self.signed()?)
            } else if self.eat('%') || self.eat_word("mod") {
                left.modulo(self.signed()?)?
            } else if c == '(' || ["pi", "sqrt", "racine", "cos", "sin", "tan", "ln", "log", "exp"].contains(&name.as_str()) {
                left.mul(self.power()?)
            } else {
                return Some(left);
            };
            self.worked = true;
        }
    }

    fn sum(&mut self) -> Option<Num> {
        let mut left = self.product()?;
        loop {
            let sign = match self.peek() {
                '+' => 1,
                '-' => -1,
                _ => return Some(left),
            };
            self.i += 1;
            self.worked = true;
            let right = self.product()?;
            left = left.add(right, sign)?;
        }
    }
}

// Typed on his keyboard, « 2^16 » is « 2¹6 »: the dead key turns the first digit alone.
fn plain_signs(line: &str) -> String {
    let mut out = String::with_capacity(line.len() + 8);
    let mut raised = false;
    for c in line.chars() {
        let low = "⁰¹²³⁴⁵⁶⁷⁸⁹⁺⁻⁽⁾".chars().position(|s| s == c).and_then(|i| "0123456789+-()".chars().nth(i));
        if let Some(low) = low {
            if !raised {
                out.push('^');
            }
            out.push(low);
        } else {
            match c {
                '×' | '·' => out.push('*'),
                '÷' => out.push('/'),
                '−' => out.push('-'),
                '√' => out.push_str("sqrt "),
                'π' => out.push_str("pi"),
                '\u{b5}' | '\u{3bc}' => out.push('µ'),
                c if c.is_whitespace() => out.push(' '),
                c => out.push(c),
            }
        }
        raised = low.is_some();
    }
    out.replace("**", "^")
}

// ten figures are enough to read, and hide the last bits of 0.1 + 0.2
fn write(v: f64, comma: char) -> Option<String> {
    if !v.is_finite() {
        return None;
    }
    let v: f64 = format!("{v:.9e}").parse().ok()?;
    let size = v.abs();
    let s = if v == 0.0 {
        "0".to_string()
    } else if (1e-6..1e15).contains(&size) {
        v.to_string()
    } else {
        format!("{v:e}")
    };
    Some(s.replace('.', &comma.to_string()))
}

fn hours(seconds: f64, comma: char) -> Option<String> {
    let ms = (seconds.abs() * 1000.0).round();
    if ms > 1e14 || (ms < 1.0 && seconds != 0.0) {
        return Some(format!("{} s", write(seconds, comma)?));
    }
    let (h, m, s) = ((ms / 3.6e6).floor(), (ms % 3.6e6 / 6e4).floor(), ms % 6e4 / 1000.0);
    let mut parts = Vec::new();
    if h > 0.0 {
        parts.push(format!("{h} h"));
    }
    if m > 0.0 {
        parts.push(format!("{m} min"));
    }
    if s > 0.0 || parts.is_empty() {
        parts.push(format!("{} s", write(s, comma)?));
    }
    Some(format!("{}{}", if seconds < 0.0 { "-" } else { "" }, parts.join(" ")))
}

// zero and size of a degree, in kelvins
fn degree(name: &str) -> Option<(f64, f64)> {
    match name.trim().trim_start_matches('°').to_lowercase().as_str() {
        "c" => Some((273.15, 1.0)),
        "f" => Some((459.67 * 5.0 / 9.0, 5.0 / 9.0)),
        "k" => Some((0.0, 1.0)),
        _ => None,
    }
}

fn temperature(from: &str, to: &str) -> Option<f64> {
    let cut = from.rfind(|c: char| c.is_ascii_digit())? + 1;
    let v: f64 = from[..cut].trim().replace(',', ".").parse().ok()?;
    let ((zero, size), (zero_to, size_to)) = (degree(&from[cut..])?, degree(to)?);
    // the thousandths keep 20 °C from being 68.00000000001 °F
    Some((((v * size + zero) - zero_to) / size_to * 1e6).round() / 1e6)
}

/// What the line is worth, with its unit, or nothing when it is not a sum.
pub fn answer(line: &str) -> Option<String> {
    let line = line.trim().trim_end_matches('=').trim_end();
    if line.len() > 200 {
        return None;
    }
    let comma = if line.contains('.') { '.' } else { ',' };
    let (sum, target) = match line.rsplit_once(" en ") {
        Some((a, b)) => (a, Some(b.trim())),
        None => (line, None),
    };
    if let Some(v) = target.and_then(|to| temperature(sum, to)) {
        return Some(format!("{} {}", write(v, comma)?, target?));
    }
    let mut p = Parser::new(&plain_signs(sum));
    let n = p.sum()?;
    if !p.done() {
        return None;
    }
    if let Some(to) = target {
        if n.dim == TIME && ["h min", "h min s", "hms"].contains(&to) {
            return hours(n.v, comma);
        }
        let mut p = Parser::new(&plain_signs(to));
        let (_, factor, dim) = p.unit()?;
        return (p.done() && dim == n.dim).then(|| write(n.v / factor, comma)).flatten().map(|v| format!("{v} {to}"));
    }
    if !p.worked {
        return None;
    }
    match (n.dim, n.int, n.unit) {
        (NONE, Some(i), _) => Some(i.to_string()),
        (NONE, None, _) => write(n.v, comma),
        (TIME, ..) => hours(n.v, comma),
        (_, _, Some((name, factor))) => Some(format!("{} {name}", write(n.v / factor, comma)?)),
        (SPEED, ..) => Some(format!("{} km/h", write(n.v * 3.6, comma)?)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::answer;

    fn check(list: &[(&str, &str)]) {
        for (line, want) in list {
            assert_eq!(answer(line).as_deref(), Some(*want), "{line}");
        }
    }

    #[test]
    fn sums() {
        check(&[
            ("2^16", "65536"),
            ("2¹6", "65536"),
            ("2**10", "1024"),
            ("2^64", "18446744073709551616"),
            ("5²", "25"),
            ("2⁻1", "0,5"),
            ("2⁽1+2)", "8"),
            ("-2^2", "-4"),
            ("2^3^2", "512"),
            ("1+2*3", "7"),
            ("(1+2)*3", "9"),
            ("(1+2)*(3+1", "12"),
            ("7/2", "3,5"),
            ("7.0/2", "3.5"),
            ("6/2", "3"),
            ("10/3", "3,333333333"),
            ("0,1+0,2", "0,3"),
            ("0,1+0,2-0,3", "0"),
            ("3x4", "12"),
            ("3 × 4", "12"),
            ("12 000 * 2", "24000"),
            ("1 234 567 + 1", "1234568"),
            ("17 % 5", "2"),
            ("-7 mod 3", "2"),
            ("20% de 150", "30"),
            ("150 + 20%", "180"),
            ("150 - 20%", "120"),
            ("√16", "4"),
            ("sqrt(2)", "1,414213562"),
            ("2pi", "6,283185307"),
            ("sin(pi)", "0"),
            ("cos(60°)", "0,5"),
            ("log2(1024)", "10"),
            ("1e3*2", "2000"),
            ("2+2=", "4"),
        ]);
    }

    #[test]
    fn units() {
        check(&[
            ("3h25 en min", "205 min"),
            ("3 h 25 min en s", "12300 s"),
            ("205 min en h min", "3 h 25 min"),
            ("90 min en h", "1,5 h"),
            ("3h25 + 45min", "4 h 10 min"),
            ("1h - 1h30", "-30 min"),
            ("2min30 * 3", "7 min 30 s"),
            ("12 km/h en m/s", "3,333333333 m/s"),
            ("10 m/s en km/h", "36 km/h"),
            ("100 km / 2h", "50 km/h"),
            ("90 km/h * 20 min en km", "30 km"),
            ("2 km + 300 m", "2,3 km"),
            ("3 * 5 kg", "15 kg"),
            ("1 m² en cm²", "10000 cm²"),
            ("1 m3 en l", "1000 l"),
            ("5 Go en Mo", "5000 Mo"),
            ("1 Gio en Mio", "1024 Mio"),
            ("100 Mb/s en Mo/s", "12,5 Mo/s"),
            ("4 Go / 20 Mo/s", "3 min 20 s"),
            ("1 kWh en kJ", "3600 kJ"),
            ("180° en rad", "3,141592654 rad"),
            ("20 °C en °F", "68 °F"),
            ("-40 F en C", "-40 C"),
            ("0 C en K", "273,15 K"),
        ]);
    }

    #[test]
    fn other_lines_are_left_alone() {
        for line in [
            "", "7", "-5", "3h25", "12 km", "20%", "7z x a.zip", "2 km + 3 s", "3h25 en km", "3h25 en", "1/0", "5 % 0", "tan(pi/2)",
            "~/a+b", "/usr/2", "e", "echo 2", "ecran noir 7h30", "https://a.fr/1+1", "claude", "w", "2 +", "(", "sqrt(-1)", "2^", "3h25h", "«2»",
        ] {
            assert_eq!(answer(line), None, "{line}");
        }
        assert_eq!(answer(&"(".repeat(60_000)), None);
        assert_eq!(answer(&"-".repeat(199)), None);
        assert_eq!(answer("9^99^99"), None);
    }
}
