//! Кубы: разбор формулы и бросок.
//!
//! Поддерживается: `NdM`, `dM` (= `1dM`), `d%` (= d100), сложение и вычитание
//! слагаемых, числа, модификаторы `khN`/`klN`/`dhN`/`dlN` (N по умолчанию 1),
//! `k` = `kh`, `r1` — единицы один раз перебрасываются. Русская «к» работает как `d`: `2к6+3`.

use rustforge_protocol::{DieRoll, RollResult, RollTerm};

pub const MAX_DICE: u32 = 100;
pub const MAX_SIDES: u32 = 1000;
pub const MAX_TERMS: usize = 20;
pub const MAX_FLAT: u32 = 10_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Keep {
    High(u32),
    Low(u32),
    DropHigh(u32),
    DropLow(u32),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Term {
    Dice {
        count: u32,
        sides: u32,
        keep: Option<Keep>,
        /// Один раз перебросить единицы.
        reroll: bool,
    },
    Flat(u32),
}

/// Разобранная формула: слагаемые со знаком (`true` — минус).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Formula {
    pub terms: Vec<(bool, Term)>,
}

impl Formula {
    pub fn parse(src: &str) -> Result<Self, String> {
        Parser::new(src).parse()
    }

    /// Нормализованная запись: `2d20kh1+5`.
    pub fn normalized(&self) -> String {
        let mut out = String::new();
        for (i, (neg, term)) in self.terms.iter().enumerate() {
            if *neg {
                out.push('-');
            } else if i > 0 {
                out.push('+');
            }
            match term {
                Term::Flat(v) => out.push_str(&v.to_string()),
                Term::Dice {
                    count,
                    sides,
                    keep,
                    reroll,
                } => {
                    out.push_str(&format!("{count}d{sides}"));
                    if *reroll {
                        out.push_str("r1");
                    }
                    if let Some(k) = keep {
                        out.push_str(&keep_text(*k));
                    }
                }
            }
        }
        out
    }

    /// Бросить кубы. `rng` подставляется снаружи (в тестах — с зерном).
    /// Наибольший возможный итог (минус-слагаемые — в наименьшем значении).
    pub fn max(&self) -> i32 {
        self.terms
            .iter()
            .map(|(neg, term)| {
                let (hi, lo) = match term {
                    Term::Flat(v) => (*v as i32, *v as i32),
                    Term::Dice {
                        count, sides, keep, ..
                    } => {
                        let kept = match keep {
                            None => *count,
                            Some(Keep::High(n) | Keep::Low(n)) => (*n).min(*count),
                            Some(Keep::DropHigh(n) | Keep::DropLow(n)) => count.saturating_sub(*n),
                        };
                        ((kept * sides) as i32, kept as i32)
                    }
                };
                if *neg { -lo } else { hi }
            })
            .sum()
    }

    pub fn roll(&self, rng: &mut fastrand::Rng) -> RollResult {
        let mut total: i64 = 0;
        let mut terms = Vec::with_capacity(self.terms.len());
        for (neg, term) in &self.terms {
            let sign: i64 = if *neg { -1 } else { 1 };
            match term {
                Term::Flat(v) => {
                    total += sign * i64::from(*v);
                    terms.push(RollTerm::Flat {
                        negative: *neg,
                        value: *v,
                    });
                }
                Term::Dice {
                    count,
                    sides,
                    keep,
                    reroll,
                } => {
                    let mut one = || match rng.u32(1..=*sides) {
                        1 if *reroll => rng.u32(1..=*sides),
                        value => value,
                    };
                    let values: Vec<u32> = (0..*count).map(|_| one()).collect();
                    let kept = kept_mask(&values, *keep);
                    let subtotal: i64 = values
                        .iter()
                        .zip(&kept)
                        .filter(|(_, k)| **k)
                        .map(|(v, _)| i64::from(*v))
                        .sum();
                    total += sign * subtotal;
                    terms.push(RollTerm::Dice {
                        negative: *neg,
                        count: *count,
                        sides: *sides,
                        keep: keep.map(keep_text),
                        dice: values
                            .iter()
                            .zip(&kept)
                            .map(|(v, k)| DieRoll {
                                value: *v,
                                kept: *k,
                            })
                            .collect(),
                        subtotal: clamp_i32(subtotal),
                    });
                }
            }
        }
        RollResult {
            formula: self.normalized(),
            total: clamp_i32(total),
            terms,
        }
    }
}

fn clamp_i32(v: i64) -> i32 {
    v.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32
}

fn keep_text(k: Keep) -> String {
    match k {
        Keep::High(n) => format!("kh{n}"),
        Keep::Low(n) => format!("kl{n}"),
        Keep::DropHigh(n) => format!("dh{n}"),
        Keep::DropLow(n) => format!("dl{n}"),
    }
}

/// Какие кубы идут в сумму.
fn kept_mask(values: &[u32], keep: Option<Keep>) -> Vec<bool> {
    let n = values.len();
    let Some(keep) = keep else {
        return vec![true; n];
    };
    // Индексы по возрастанию значения (при равенстве — по порядку броска).
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by_key(|&i| (values[i], i));
    let mut mask = vec![false; n];
    let take = |mask: &mut Vec<bool>, idx: &[usize]| idx.iter().for_each(|&i| mask[i] = true);
    let k = |c: u32| (c as usize).min(n);
    match keep {
        Keep::High(c) => take(&mut mask, &order[n - k(c)..]),
        Keep::Low(c) => take(&mut mask, &order[..k(c)]),
        Keep::DropHigh(c) => take(&mut mask, &order[..n - k(c)]),
        Keep::DropLow(c) => take(&mut mask, &order[k(c)..]),
    }
    mask
}

struct Parser {
    chars: Vec<char>,
    pos: usize,
}

impl Parser {
    fn new(src: &str) -> Self {
        let chars = src
            .chars()
            .map(|c| if c.is_whitespace() { ' ' } else { c })
            .flat_map(char::to_lowercase)
            .map(|c| match c {
                'к' | 'д' => 'd',
                '−' | '–' => '-',
                c => c,
            })
            .collect();
        Self { chars, pos: 0 }
    }

    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    fn skip_ws(&mut self) {
        while self.peek() == Some(' ') {
            self.pos += 1;
        }
    }

    fn eat(&mut self, c: char) -> bool {
        if self.peek() == Some(c) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn number(&mut self) -> Result<Option<u32>, String> {
        let start = self.pos;
        while self.peek().is_some_and(|c| c.is_ascii_digit()) {
            self.pos += 1;
        }
        if start == self.pos {
            return Ok(None);
        }
        let s: String = self.chars[start..self.pos].iter().collect();
        s.parse()
            .map(Some)
            .map_err(|_| format!("Слишком большое число: {s}"))
    }

    fn parse(mut self) -> Result<Formula, String> {
        self.skip_ws();
        if self.peek().is_none() {
            return Err("Пустая формула.".into());
        }
        let mut terms = Vec::new();
        let mut first = true;
        while self.peek().is_some() {
            let neg = if self.eat('-') {
                true
            } else if self.eat('+') || first {
                false
            } else {
                return Err(self.unexpected());
            };
            first = false;
            self.skip_ws();
            terms.push((neg, self.term()?));
            self.skip_ws();
            if terms.len() > MAX_TERMS {
                return Err(format!("Не больше {MAX_TERMS} слагаемых."));
            }
        }
        Ok(Formula { terms })
    }

    fn term(&mut self) -> Result<Term, String> {
        let count = self.number()?;
        if !self.eat('d') {
            let v = count.ok_or_else(|| self.unexpected())?;
            if v > MAX_FLAT {
                return Err(format!("Число больше {MAX_FLAT}."));
            }
            return Ok(Term::Flat(v));
        }
        let count = count.unwrap_or(1);
        let sides = if self.eat('%') {
            100
        } else {
            self.number()?
                .ok_or_else(|| "После «d» нужно число граней.".to_owned())?
        };
        if count == 0 || count > MAX_DICE {
            return Err(format!("Кубов должно быть от 1 до {MAX_DICE}."));
        }
        if sides == 0 || sides > MAX_SIDES {
            return Err(format!("Граней должно быть от 1 до {MAX_SIDES}."));
        }
        let reroll = self.peek() == Some('r') && self.chars.get(self.pos + 1) == Some(&'1');
        if reroll {
            self.pos += 2;
        }
        let keep = self.keep()?;
        if let Some(Keep::High(n) | Keep::Low(n) | Keep::DropHigh(n) | Keep::DropLow(n)) = keep
            && (n == 0 || n > count)
        {
            return Err(format!(
                "Нельзя оставить или отбросить {n} из {count} кубов."
            ));
        }
        Ok(Term::Dice {
            count,
            sides,
            keep,
            reroll,
        })
    }

    fn keep(&mut self) -> Result<Option<Keep>, String> {
        let make: fn(u32) -> Keep = if self.eat('k') {
            if self.eat('l') {
                Keep::Low
            } else {
                self.eat('h');
                Keep::High
            }
        } else if self.peek() == Some('d')
            && matches!(self.chars.get(self.pos + 1), Some('h' | 'l'))
        {
            self.pos += 1;
            if self.eat('h') {
                Keep::DropHigh
            } else {
                self.eat('l');
                Keep::DropLow
            }
        } else {
            return Ok(None);
        };
        Ok(Some(make(self.number()?.unwrap_or(1))))
    }

    fn unexpected(&self) -> String {
        match self.peek() {
            Some(c) => format!("Непонятный символ «{c}» в формуле."),
            None => "Формула оборвалась.".into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn norm(s: &str) -> String {
        Formula::parse(s).unwrap().normalized()
    }

    #[test]
    fn parses_common_formulas() {
        assert_eq!(norm("d20"), "1d20");
        assert_eq!(norm("2d20kh1 + 5"), "2d20kh1+5");
        assert_eq!(norm("2d20k"), "2d20kh1");
        assert_eq!(norm("4d6dl1"), "4d6dl1");
        assert_eq!(norm("2к6+3"), "2d6+3");
        assert_eq!(norm("d%-2"), "1d100-2");
        assert_eq!(norm("-1+1d4"), "-1+1d4");
        assert_eq!(norm("2d20r1kh1+3"), "2d20r1kh1+3");
        assert_eq!(norm("8d6 + 1d8 - 2"), "8d6+1d8-2");
    }

    #[test]
    fn rejects_bad_formulas() {
        for bad in [
            "", "d", "2d", "1d20+", "abc", "0d6", "101d6", "1d0", "2d20kh3", "1d20 5",
        ] {
            assert!(Formula::parse(bad).is_err(), "{bad} должно быть ошибкой");
        }
    }

    #[test]
    fn keep_and_drop() {
        assert_eq!(
            kept_mask(&[3, 17, 9], Some(Keep::High(1))),
            [false, true, false]
        );
        assert_eq!(
            kept_mask(&[3, 17, 9], Some(Keep::Low(1))),
            [true, false, false]
        );
        assert_eq!(
            kept_mask(&[2, 5, 1, 6], Some(Keep::DropLow(1))),
            [true, true, false, true]
        );
        assert_eq!(
            kept_mask(&[2, 5, 1, 6], Some(Keep::DropHigh(2))),
            [true, false, true, false]
        );
        assert_eq!(kept_mask(&[4, 4], Some(Keep::High(1))), [false, true]);
    }

    #[test]
    fn roll_totals_match_terms() {
        let f = Formula::parse("4d6dl1+2-1d4").unwrap();
        let mut rng = fastrand::Rng::with_seed(7);
        for _ in 0..200 {
            let r = f.roll(&mut rng);
            let mut sum = 0;
            for t in &r.terms {
                match t {
                    RollTerm::Dice {
                        negative,
                        dice,
                        subtotal,
                        ..
                    } => {
                        let s: i32 = dice.iter().filter(|d| d.kept).map(|d| d.value as i32).sum();
                        assert_eq!(s, *subtotal);
                        assert!(dice.iter().all(|d| d.value >= 1));
                        sum += if *negative { -s } else { s };
                    }
                    RollTerm::Flat { negative, value } => {
                        sum += if *negative {
                            -(*value as i32)
                        } else {
                            *value as i32
                        }
                    }
                }
            }
            assert_eq!(sum, r.total);
            assert!((3 + 2 - 4..=18 + 2 - 1).contains(&r.total));
        }
    }
}
