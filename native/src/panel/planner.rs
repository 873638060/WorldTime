use crate::model;

/// The picker edits local civil time, never the UTC instant driving the overlay.
pub(super) struct Planner {
    pub fields: [i32; 5],
    pub active: usize,
    pub later: bool,
    digits: String,
}

impl Planner {
    pub fn new(utc: i64) -> Self {
        let t = model::local(utc);
        let mut p = Self {
            fields: [t.year, t.month, t.day, t.hour, t.minute],
            active: 2,
            later: false,
            digits: String::new(),
        };
        let (first, last) = p.options();
        p.later = first != last && last.is_some_and(|v| v <= utc);
        p
    }

    pub fn options(&self) -> (Option<i64>, Option<i64>) {
        let [y, m, d, h, min] = self.fields;
        (
            model::resolve(y, m, d, h, min, false),
            model::resolve(y, m, d, h, min, true),
        )
    }

    pub fn minutes(&self) -> i32 {
        self.fields[3] * 60 + self.fields[4]
    }

    pub fn slide(&mut self, minutes: i32) {
        let m = minutes.clamp(0, 1439);
        self.fields[3] = m / 60;
        self.fields[4] = m % 60;
        self.select(4);
    }

    pub fn select(&mut self, part: usize) {
        self.active = part;
        self.digits.clear();
    }

    fn days(&self) -> i32 {
        let [y, m, ..] = self.fields;
        match m {
            2 if y % 400 == 0 || (y % 4 == 0 && y % 100 != 0) => 29,
            2 => 28,
            4 | 6 | 9 | 11 => 30,
            _ => 31,
        }
    }

    fn limits(&self) -> (i32, i32) {
        [(1601, 9998), (1, 12), (1, self.days()), (0, 23), (0, 59)][self.active]
    }

    fn replace(&mut self, number: i32) {
        self.fields[self.active] = number;
        self.fields[2] = self.fields[2].min(self.days());
    }

    pub fn step(&mut self, delta: i32) {
        self.digits.clear();
        let (min, max) = self.limits();
        self.replace(min + (self.fields[self.active] - min + delta).rem_euclid(max - min + 1));
    }

    pub fn type_digit(&mut self, c: char) {
        self.digits.push(c);
        let (min, max) = self.limits();
        let value = self.digits.parse::<i32>().unwrap_or(0);
        if (min..=max).contains(&value) {
            self.replace(value);
        }
        if self.digits.len() == if self.active == 0 { 4 } else { 2 } {
            self.select((self.active + 1) % 5);
        }
    }

    pub fn label(&self, part: usize) -> String {
        if part == self.active && !self.digits.is_empty() {
            self.digits.clone()
        } else {
            format!("{:02}", self.fields[part])
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leap_day_and_clock_limits() {
        let mut p = Planner {
            fields: [2024, 2, 29, 1, 0],
            active: 0,
            later: false,
            digits: String::new(),
        };
        for ch in "2025".chars() {
            p.type_digit(ch);
        }
        assert_eq!(p.fields, [2025, 2, 28, 1, 0]);
        assert_eq!(p.active, 1);
        p.step(1);
        assert_eq!(p.fields[1], 3);
        p.slide(1500);
        assert_eq!(p.minutes(), 1439);
        p.slide(-1);
        assert_eq!(p.minutes(), 0);
    }
}
