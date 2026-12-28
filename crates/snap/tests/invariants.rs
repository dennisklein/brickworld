//! A random build. Each brick that the engine accepts obeys the rules, which a slow
//! and simple test of all pairs of bricks examines.

mod common;

use brick_core::glam::{DVec3, IVec3};
use brick_core::math::Aabb;
use brick_core::pack::{BrickDef, ConnectorKind};
use brick_core::rot::Axis;
use brick_core::snap::{SnapMode, SnapRequest, SnapStatus};
use brick_core::terrain::Terrain;
use brick_core::units::{HALF_STUD, STUD_HEIGHT};
use brick_core::world::{Brick, Frame};
use common::*;

/// Numbers that look random and are the same in each run.
struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, limit: u64) -> u64 {
        (self.next() >> 11) % limit
    }

    fn between(&mut self, min: f64, max: f64) -> f64 {
        min + (max - min) * (self.below(1_000_000) as f64 / 1e6)
    }
}

const NAMES: [&str; 11] = [
    "brick-1x1",
    "brick-1x2",
    "brick-2x2",
    "brick-2x4",
    "plate-1x2",
    "plate-2x2",
    "plate-2x4",
    "tile-1x2",
    "jumper-1x2",
    "round-1x1",
    "side-stud-1x1",
];

/// Kind, position and direction of a connector in the world.
type Placed = (ConnectorKind, IVec3, Axis);

fn boxes(def: &BrickDef, brick: &Brick) -> Vec<Aabb> {
    let turn = |b: &Aabb| {
        let (p, q) = (brick.rot.apply_f64(b.min), brick.rot.apply_f64(b.max));
        Aabb::new(p.min(q), p.max(q)).translated(brick.pos.as_dvec3())
    };
    def.collision.iter().map(turn).collect()
}

fn connectors(def: &BrickDef, brick: &Brick) -> Vec<Placed> {
    let place = |c: &brick_core::pack::Connector| {
        (c.kind, brick.pos + brick.rot.apply(c.pos), brick.rot.apply_axis(c.dir))
    };
    def.connectors.iter().map(place).collect()
}

fn shrink(b: &Aabb, by: f64) -> Aabb {
    Aabb::new(b.min + by, b.max - by)
}

#[test]
fn snp_01_prt_03_no_accepted_brick_goes_into_a_brick_or_into_terrain() {
    let mut bench = Bench::new();
    let mut random = Random(0x9E37_79B9_7F4A_7C15);
    // Some bricks in the air in other directions, so that tilted bricks find studs.
    let seeds = [(-60, 160, -60, 16), (60, 170, 60, 9), (-60, 180, 60, 21), (60, 190, -60, 4)];
    let mut placed: Vec<Brick> = seeds
        .iter()
        .map(|&(x, y, z, turn)| {
            bench.put("brick-2x4", v(x, GROUND + y, z), rot(turn), Frame::World)
        })
        .collect();
    let (mut asked, mut blocked) = (0, 0);
    while placed.len() < 250 && asked < 5000 {
        asked += 1;
        let name = NAMES[random.below(NAMES.len() as u64) as usize];
        // Mostly upright, sometimes one of the other directions.
        let directions = if random.below(2) == 0 { 24 } else { 4 };
        let rot = rot(random.below(directions) as u8);
        // A point in a small area, so the bricks pile up. The ray comes from a side
        // or from above, and sometimes from below.
        let target = DVec3::new(
            random.between(-90.0, 90.0),
            GROUND as f64 + random.between(0.0, 230.0),
            random.between(-90.0, 90.0),
        );
        let from = target
            + DVec3::new(
                random.between(-200.0, 200.0),
                random.between(-40.0, 300.0),
                random.between(-200.0, 200.0),
            );
        let mode = if random.below(3) == 0 {
            SnapMode::Manual { distance_studs: from.distance(target) / 20.0 }
        } else {
            SnapMode::Auto
        };
        let request = SnapRequest { mode, ..bench.request(name, rot, ray(from, target)) };
        let result = bench.solve(&request);
        assert_eq!(result, bench.solve(&request), "the same question has the same answer");
        assert_eq!(result.pose.rot, rot, "SNP-01: the engine does not turn the brick");
        match result.status {
            SnapStatus::Ok => {
                assert!(result.contacts >= 1, "PRT-04");
                placed.push(bench.place(name, &result));
            }
            SnapStatus::Blocked => blocked += 1,
            _ => assert_eq!(result.contacts, 0),
        }
        // Sometimes the player deletes a brick (C-02: the others stay).
        if placed.len() > 20 && random.below(12) == 0 {
            let index = seeds.len() + random.below((placed.len() - seeds.len()) as u64) as usize;
            let brick = placed.swap_remove(index);
            bench.world.remove_brick(brick.id).unwrap();
        }
    }
    assert_eq!(placed.len(), 250, "{asked} questions");
    assert!(blocked > 0, "the test must also see blocked poses");
    assert!(placed.iter().all(|brick| brick.frame == Frame::World));
    let tilted = placed.iter().filter(|brick| brick.rot.index() >= 4).count();
    assert!(tilted > 5, "{tilted} bricks are not upright");

    // The slow test.
    let shapes: Vec<(Vec<Aabb>, Vec<Placed>)> = placed
        .iter()
        .map(|brick| {
            let def = bench.pack.brick(brick.part);
            (boxes(def, brick), connectors(def, brick))
        })
        .collect();
    for (i, (body, _)) in shapes.iter().enumerate() {
        for part in body {
            let inner = shrink(part, 0.5);
            assert!(!bench.terrain.box_hits_terrain(&inner), "{:?} is in terrain", placed[i]);
            for (k, (other, _)) in shapes.iter().enumerate() {
                let overlap = other.iter().any(|b| b.overlaps(&inner));
                assert!(i == k || !overlap, "{:?} is in {:?}", placed[i], placed[k]);
            }
        }
    }
    // A stud in the body of a different brick has a socket there, or it is next to
    // a tube (SNP-05). The test point is in the middle of the stud.
    for (i, (_, conns)) in shapes.iter().enumerate() {
        for (_, base, dir) in conns.iter().filter(|c| c.0 == ConnectorKind::Stud) {
            let middle = base.as_dvec3() + dir.vector().as_dvec3() * f64::from(STUD_HEIGHT) / 2.0;
            for (k, (body, others)) in shapes.iter().enumerate() {
                if i == k || !body.iter().any(|b| shrink(b, 0.5).contains(middle)) {
                    continue;
                }
                let has_place = others.iter().any(|(kind, pos, facing)| {
                    let across = (*pos - *base).abs();
                    *facing == dir.opposite()
                        && match kind {
                            ConnectorKind::Socket => pos == base,
                            ConnectorKind::Tube => {
                                across.dot(dir.vector()) == 0
                                    && across.element_sum() == 2 * HALF_STUD
                                    && across.max_element() == HALF_STUD
                            }
                            ConnectorKind::Stud => false,
                        }
                });
                assert!(has_place, "a stud of {:?} is in {:?}", placed[i], placed[k]);
            }
        }
    }
}
