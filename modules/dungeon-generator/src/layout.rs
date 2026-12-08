//! План подземелья на клетках: комнаты, коридоры, стены и двери.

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

/// Комната: центр и прямоугольники пола (включительно).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Room {
    pub center: (usize, usize),
    pub rects: Vec<[usize; 4]>,
}

impl Room {
    /// Клетки пола комнаты.
    pub fn cells(&self) -> BTreeSet<(usize, usize)> {
        self.rects
            .iter()
            .flat_map(|&[x0, y0, x1, y1]| {
                (y0..=y1).flat_map(move |y| (x0..=x1).map(move |x| (x, y)))
            })
            .collect()
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct Dungeon {
    pub cols: usize,
    pub rows: usize,
    floor: Vec<bool>,
    pub doors: BTreeSet<Edge>,
    pub rooms: Vec<Room>,
    /// Тайные комнаты: тупики за тайными дверями.
    pub secret_rooms: Vec<Room>,
    pub secret_doors: BTreeSet<Edge>,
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
            rooms: Vec::with_capacity(count),
            secret_rooms: Vec::new(),
            secret_doors: BTreeSet::new(),
        };
        let mut rng = fastrand::Rng::with_seed(u64::from(seed));
        let mut centers = Vec::with_capacity(count);
        for i in 0..count {
            let x = i % columns * SLOT + rng.usize(SLOT / 2 - 1..=SLOT / 2 + 1);
            let y = i / columns * SLOT + rng.usize(SLOT / 2 - 1..=SLOT / 2 + 1);
            centers.push((x, y));
            let shapes: &[(usize, usize)] = match rng.u8(0..4) {
                0 => &[(2, 2)],
                1 => &[(4, 2)],
                2 => &[(2, 4)],
                _ => &[(3, 2), (2, 3)],
            };
            let mut rects = Vec::new();
            for &(rx, ry) in shapes {
                dungeon.room(x, y, rx, ry);
                rects.push([x - rx, y - ry, x + rx, y + ry]);
            }
            dungeon.rooms.push(Room {
                center: (x, y),
                rects,
            });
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

    /// Пол соседней клетки виден из `(x, y)`: тайная дверь между ними
    /// на картинке выглядит сплошной стеной.
    pub fn opens_to(&self, (x, y): (usize, usize), (nx, ny): (usize, usize)) -> bool {
        if !self.is_floor(nx, ny) {
            return false;
        }
        let vertical = x != nx;
        let edge = if vertical {
            Edge {
                vertical,
                line: x.max(nx),
                offset: y,
            }
        } else {
            Edge {
                vertical,
                line: y.max(ny),
                offset: x,
            }
        };
        !self.secret_doors.contains(&edge)
    }

    /// До `count` тайных комнат: каморка 3×3 под комнатой, где ниже пусто,
    /// за проходом в клетку и тайной дверью. План при нужде растёт вниз.
    pub fn add_secrets(&mut self, count: usize, seed: u32) {
        let mut rng = fastrand::Rng::with_seed(u64::from(seed) ^ 0x5EC2_E700);
        let mut spots: Vec<(usize, usize)> = self
            .rooms
            .iter()
            .filter_map(|room| {
                let x = room.center.0;
                let bottom = room
                    .cells()
                    .into_iter()
                    .filter(|&(cx, _)| cx == x)
                    .map(|(_, y)| y)
                    .max()?;
                // Ниже до самого края плана ни пола, ни коридоров.
                let free = (bottom + 1..self.rows)
                    .all(|y| (x.saturating_sub(2)..=x + 2).all(|cx| !self.is_floor(cx, y)));
                free.then_some((x, bottom))
            })
            .collect();
        rng.shuffle(&mut spots);
        for (x, bottom) in spots.into_iter().take(count) {
            let need = bottom + 6;
            if need > self.rows {
                self.floor.resize(need * self.cols, false);
                self.rows = need;
            }
            self.floor[(bottom + 1) * self.cols + x] = true;
            let center = (x, bottom + 3);
            self.room(center.0, center.1, 1, 1);
            self.secret_doors.insert(Edge {
                vertical: false,
                line: bottom + 1,
                offset: x,
            });
            self.secret_rooms.push(Room {
                center,
                rects: vec![[x - 1, bottom + 2, x + 1, bottom + 4]],
            });
        }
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
    fn secret_rooms_hang_below_rooms_behind_secret_doors() {
        for seed in 0..24 {
            let plain = Dungeon::generate(6, seed).unwrap();
            let mut d = Dungeon::generate(6, seed).unwrap();
            d.add_secrets(2, seed);
            assert!(!d.secret_rooms.is_empty() && d.secret_rooms.len() <= 2);
            assert_eq!(d.secret_doors.len(), d.secret_rooms.len());
            // Обычные комнаты и двери прежние; тайные двери — не обычные.
            assert_eq!(
                (d.rooms.clone(), d.doors.clone()),
                (plain.rooms, plain.doors)
            );
            assert!(d.secret_doors.is_disjoint(&d.doors));
            for room in &d.secret_rooms {
                assert!(room.cells().iter().all(|&(x, y)| d.is_floor(x, y)));
                let (x, y) = room.center;
                // Проход за дверью на картинке закрыт.
                assert!(!d.opens_to((x, y - 3), (x, y - 2)));
                assert!(d.opens_to((x, y - 2), (x, y - 1)));
            }
        }
    }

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
