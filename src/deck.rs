use std::{
    fs,
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};
pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
pub struct Deck {
    pub cards: Vec<(&'static str, &'static str)>,
    pub stats: Vec<(usize, u64)>,
    pub interval: u32,
    pub index: usize,
    pub picks: [usize; 3],
    pub answer: Option<usize>,
    seed: u64,
    path: PathBuf,
}
impl Deck {
    pub fn load(path: PathBuf) -> Self {
        let cards: Vec<_> = include_str!("phrases.txt")
            .lines()
            .filter_map(|s| s.split_once('|'))
            .collect();
        let data = fs::read_to_string(&path).unwrap_or_default();
        let mut lines = data.lines();
        let interval = lines
            .next()
            .and_then(|s| s.parse().ok())
            .filter(|n| [0, 15, 30, 60, 120].contains(n))
            .unwrap_or(30);
        let mut stats = vec![(0, 0); cards.len()];
        for (slot, line) in stats.iter_mut().zip(lines) {
            if let Some((Ok(a), Ok(b))) = line
                .split_once(' ')
                .map(|(a, b)| (a.parse::<usize>(), b.parse::<u64>()))
            {
                *slot = (a.min(6), b)
            }
        }
        Self {
            cards,
            stats,
            interval,
            index: usize::MAX,
            picks: [0; 3],
            answer: None,
            seed: now(),
            path,
        }
    }
    pub fn save(&self) -> std::io::Result<()> {
        let mut data = format!("{}\n", self.interval);
        for (a, b) in &self.stats {
            data += &format!("{a} {b}\n")
        }
        fs::create_dir_all(self.path.parent().unwrap())?;
        let tmp = self.path.with_extension("tmp");
        fs::write(&tmp, data)?;
        fs::rename(tmp, &self.path)
    }
    fn rand(&mut self, n: usize) -> usize {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 7;
        self.seed ^= self.seed << 17;
        self.seed as usize % n
    }
    pub fn next(&mut self, t: u64) {
        let start = self.rand(self.cards.len());
        let i = (0..self.cards.len())
            .map(|x| (x + start) % self.cards.len())
            .filter(|&x| x != self.index)
            .min_by_key(|&x| {
                let d = self.stats[x].1;
                if d == 0 {
                    (1, 0)
                } else if d <= t {
                    (0, d)
                } else {
                    (2, d)
                }
            })
            .unwrap();
        let mut group = [i, i ^ 1, i ^ 2, i ^ 3];
        group.swap(3, 1 + self.rand(3));
        group.swap(0, self.rand(3));
        self.picks.copy_from_slice(&group[..3]);
        self.index = i;
        self.answer = None;
    }
    pub fn grade(&mut self, n: usize, t: u64) {
        if self.answer.is_some() {
            return;
        }
        self.answer = Some(n);
        let (level, due) = &mut self.stats[self.index];
        *level = if self.picks[n] == self.index {
            (*level + 1).min(6)
        } else {
            0
        };
        *due = t + [300, 86400, 259200, 604800, 1209600, 2592000, 5184000][*level]
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn quiz() {
        let mut d = Deck::load(PathBuf::new());
        assert_eq!(d.cards.len(), 100);
        for _ in 0..500 {
            d.next(1000);
            let [a, b, c] = d.picks;
            assert!(a != b && a != c && b != c);
            let n = d.picks.iter().position(|&i| i == d.index).unwrap();
            d.grade(n, 1000);
            assert!(d.stats[d.index].0 > 0);
        }
        d.next(1000);
        let i = d.index;
        d.grade(d.picks.iter().position(|&x| x != i).unwrap(), 1000);
        assert_eq!(d.stats[i], (0, 1300));
        d.next(1050);
        assert_ne!(d.index, i);
        d.next(1300);
        assert_eq!(d.index, i);
    }
    #[test]
    fn persistence() {
        let p = std::env::temp_dir().join(format!("lingotray-test-{}.txt", std::process::id()));
        let mut d = Deck::load(p.clone());
        d.interval = 0;
        d.stats[8] = (3, 123);
        d.save().unwrap();
        let r = Deck::load(p.clone());
        assert_eq!(r.interval, 0);
        assert_eq!(r.stats, d.stats);
        fs::remove_file(p).unwrap();
    }
}
