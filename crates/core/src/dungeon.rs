//! План подземелья на клетках. Растр и редактор используют одну геометрию.

use std::collections::BTreeSet;

pub const MIN_ROOMS: u8 = 3;
pub const MAX_ROOMS: u8 = 12;
const SLOT: usize = 12;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Edge {
    pub vertical: bool,
    pub line: usize,
    pub offset: usize,
}

impl Edge {
    pub fn endpoints(self, length: usize) -> [(usize, usize); 2] {
        if self.vertical {
            [(self.line, self.offset), (self.line, self.offset + length)]
        } else {
            [(self.offset, self.line), (self.offset + length, self.line)]
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct Dungeon {
    pub cols: usize,
    pub rows: usize,
    floor: Vec<bool>,
    pub doors: BTreeSet<Edge>,
}

impl Dungeon {
    pub fn generate(rooms: u8, seed: u32) -> Option<Self> {
        if !(MIN_ROOMS..=MAX_ROOMS).contains(&rooms) {
            return None;
        }
        let count = usize::from(rooms);
        let columns = if count <= 4 { 2 } else { 3 };
        let rows = count.div_ceil(columns);
        let mut dungeon = Self {
            cols: columns * SLOT,
            rows: rows * SLOT,
            floor: vec![false; columns * rows * SLOT * SLOT],
            doors: BTreeSet::new(),
        };
        let mut rng = fastrand::Rng::with_seed(u64::from(seed));
        let mut centers = Vec::with_capacity(count);
        for i in 0..count {
            let x = i % columns * SLOT + rng.usize(SLOT / 2 - 1..=SLOT / 2 + 1);
            let y = i / columns * SLOT + rng.usize(SLOT / 2 - 1..=SLOT / 2 + 1);
            centers.push((x, y));
            match rng.u8(0..4) {
                0 => dungeon.room(x, y, 2, 2),
                1 => dungeon.room(x, y, 4, 2),
                2 => dungeon.room(x, y, 2, 4),
                _ => {
                    dungeon.room(x, y, 3, 2);
                    dungeon.room(x, y, 2, 3);
                }
            }
        }

        // Сначала связываем все комнаты, затем добавляем несколько обходных путей.
        let mut neighbours = Vec::new();
        for i in 0..count {
            if i % columns + 1 < columns && i + 1 < count {
                neighbours.push((i, i + 1));
            }
            if i + columns < count {
                neighbours.push((i, i + columns));
            }
        }
        rng.shuffle(&mut neighbours);
        let mut groups: Vec<_> = (0..count).collect();
        let mut corridors = Vec::new();
        for (a, b) in neighbours {
            let from = groups[a];
            let to = groups[b];
            if from != to {
                for group in &mut groups {
                    if *group == to {
                        *group = from;
                    }
                }
                corridors.push((a, b));
            } else if rng.u8(0..4) == 0 {
                corridors.push((a, b));
            }
        }
        for (a, b) in corridors {
            dungeon.corridor(centers[a], centers[b], b == a + 1);
        }
        Some(dungeon)
    }

    pub fn is_floor(&self, x: usize, y: usize) -> bool {
        x < self.cols && y < self.rows && self.floor[y * self.cols + x]
    }

    pub fn walls(&self) -> Vec<(Edge, usize)> {
        let mut walls = Vec::new();
        for (vertical, lines, offsets) in
            [(false, self.rows, self.cols), (true, self.cols, self.rows)]
        {
            for line in 1..lines {
                let separates = |offset| {
                    if vertical {
                        self.is_floor(line - 1, offset) != self.is_floor(line, offset)
                    } else {
                        self.is_floor(offset, line - 1) != self.is_floor(offset, line)
                    }
                };
                let mut offset = 0;
                while offset < offsets {
                    if !separates(offset) {
                        offset += 1;
                        continue;
                    }
                    let start = offset;
                    while offset < offsets && separates(offset) {
                        offset += 1;
                    }
                    walls.push((
                        Edge {
                            vertical,
                            line,
                            offset: start,
                        },
                        offset - start,
                    ));
                }
            }
        }
        walls
    }

    fn room(&mut self, x: usize, y: usize, radius_x: usize, radius_y: usize) {
        for row in y - radius_y..=y + radius_y {
            for col in x - radius_x..=x + radius_x {
                self.floor[row * self.cols + col] = true;
            }
        }
    }

    fn corridor(
        &mut self,
        (x, y): (usize, usize),
        (end_x, end_y): (usize, usize),
        horizontal: bool,
    ) {
        // Поворот лежит между отсеками, где гарантированно нет пола комнаты.
        let turns = if horizontal {
            let boundary = end_x / SLOT * SLOT;
            [(boundary, y), (boundary, end_y), (end_x, end_y)]
        } else {
            let boundary = end_y / SLOT * SLOT;
            [(x, boundary), (end_x, boundary), (end_x, end_y)]
        };
        let mut path = vec![(x, y)];
        let (mut col, mut row) = (x, y);
        for (to_col, to_row) in turns {
            while (col, row) != (to_col, to_row) {
                col = step_toward(col, to_col);
                row = step_toward(row, to_row);
                path.push((col, row));
            }
        }
        for pair in path.windows(2) {
            let [(a, b), (c, d)] = [pair[0], pair[1]];
            if self.is_floor(a, b) != self.is_floor(c, d) {
                let vertical = a != c;
                let (line, offset) = if vertical {
                    (a.max(c), b)
                } else {
                    (b.max(d), a)
                };
                self.doors.insert(Edge {
                    vertical,
                    line,
                    offset,
                });
            }
        }
        for (col, row) in path {
            self.floor[row * self.cols + col] = true;
        }
    }
}

fn step_toward(from: usize, to: usize) -> usize {
    if from < to {
        from + 1
    } else if from > to {
        from - 1
    } else {
        from
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rooms_are_connected_and_doorways_remain_walkable() {
        assert!(Dungeon::generate(MIN_ROOMS - 1, 0).is_none());
        assert!(Dungeon::generate(MAX_ROOMS + 1, 0).is_none());
        assert_ne!(Dungeon::generate(8, 1), Dungeon::generate(8, 2));
        for rooms in MIN_ROOMS..=MAX_ROOMS {
            for seed in 0..24 {
                let dungeon = Dungeon::generate(rooms, seed).unwrap();
                assert_eq!(Some(&dungeon), Dungeon::generate(rooms, seed).as_ref());
                let entry = (SLOT / 2, SLOT / 2);
                let mut reached = BTreeSet::from([entry]);
                let mut frontier = vec![entry];
                while let Some((x, y)) = frontier.pop() {
                    for (a, b) in [(x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)] {
                        if dungeon.is_floor(a, b) && reached.insert((a, b)) {
                            frontier.push((a, b));
                        }
                    }
                }
                assert_eq!(
                    reached.len(),
                    dungeon.floor.iter().filter(|&&floor| floor).count()
                );
                assert!(dungeon.doors.len() >= 2 * (usize::from(rooms) - 1));
                for door in &dungeon.doors {
                    let (x, y) = if door.vertical {
                        (door.line, door.offset)
                    } else {
                        (door.offset, door.line)
                    };
                    assert!(dungeon.is_floor(x, y));
                    assert!(dungeon.is_floor(
                        x - usize::from(door.vertical),
                        y - usize::from(!door.vertical)
                    ));
                }
            }
        }
    }
}
